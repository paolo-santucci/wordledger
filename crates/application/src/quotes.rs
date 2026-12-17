//! Quotations and their conversion into work.
//!
//! An item stores the pricing snapshot [`pricing::snapshot`] made. Cloning and
//! converting copy that snapshot unchanged, so an archived price, unit or ratio
//! does not block them; an archived client, contact or service does (OQ-39).

use wl_backend_api::{
    Amount, BackendError, Coded, ContactId, ConversionKind, ConversionTarget, ConversionView,
    FieldError, FieldId, FieldReason, Fields, IdempotencyKey, NewQuote, OpenQuoteStatus,
    OperationId, Page, PageRequest, Patch, PricingView, ProjectId, QuoteDecision, QuoteId,
    QuoteItemId, QuoteItemInput, QuoteItemView, QuotePatch, QuoteQuery, QuoteRow, QuoteView,
    RecordKind, Result, RuleViolation, ServiceId, WorkStatus,
};
use wl_domain::{
    CivilDate, CodeSet, Currency, CurrencyTable, JobStatus, Money, QuoteStatus, RecordId,
};

use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::revision::expose;
use crate::runner::{Audited, Ctx, UseCase};
use crate::work_rules::{
    check_conversion, check_new_work_client, check_same_client, workflow_mode,
};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, CodeSeries, Fingerprinter, PricingTx,
    ProfileLock, QuoteTx, ReferenceTx, SettingsTx, StoredConversion, StoredJob, StoredJobPricing,
    StoredPricing, StoredProject, StoredQuote, StoredQuoteItem, WorkTx, pricing,
};

const MAX_ITEMS: usize = 200;
const LINE_CHARS: usize = 512;
const TEXT_CHARS: usize = 65_536;

pub fn list_quotes<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &QuoteQuery,
    page: &PageRequest,
) -> Result<Page<QuoteRow>> {
    let op = OperationId::QuoteList;
    run.read(op, |tx, _| {
        let limit = page.limit()?;
        let after = page
            .cursor
            .as_ref()
            .map(|cursor| decode_cursor(op, cursor))
            .transpose()?;
        // One row more than the page tells whether another page follows.
        let mut found = tx.list_quotes(query, after.as_ref(), limit + 1)?;
        let more = found.len() > usize::from(limit);
        found.truncate(usize::from(limit));
        let next = match found.last() {
            Some(last) if more => Some(encode_cursor(op, &position(last))?),
            _ => None,
        };
        let epoch = tx.epoch()?;
        let rows = found
            .into_iter()
            .map(|quote| quote_row(quote, epoch))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn quote<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: QuoteId,
) -> Result<QuoteView> {
    run.read(OperationId::QuoteGet, |tx, _| read_view(tx, id))
}

pub fn create_quote<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewQuote,
    key: Option<&IdempotencyKey>,
) -> Result<QuoteView> {
    run.write_keyed(
        OperationId::QuoteCreate,
        &request.fields(),
        key,
        request,
        |tx, ctx| insert_quote(tx, ctx, request),
        |tx, ids| read_view(tx, first_quote(ids)?),
    )
}

/// The header can change until conversion; the items only while the quote is
/// open.
pub fn update_quote<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: QuoteId,
    revision: i64,
    patch: &QuotePatch,
) -> Result<QuoteView> {
    run.write(OperationId::QuoteUpdate, &patch.fields(), |tx, ctx| {
        let mut quote = current_quote(tx, id, revision)?;
        if quote.conversion.is_some() {
            return Err(rule(match patch.status {
                Some(_) => RuleViolation::InvalidTransition,
                None => RuleViolation::QuoteNotEditable,
            }));
        }
        apply_header(tx, &mut quote, patch)?;
        if let Some(status) = patch.status {
            move_to(&mut quote, status)?;
        }
        if let Some(inputs) = &patch.items {
            replace_items(tx, ctx, &mut quote, inputs)?;
        }
        save_quote(tx, quote)
    })
}

/// A quote can be decided, and decided again, until it is converted.
pub fn decide_quote<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: QuoteId,
    revision: i64,
    decision: QuoteDecision,
) -> Result<QuoteView> {
    run.write(
        OperationId::QuoteDecide,
        &[FieldId::QuoteDecision],
        |tx, _| {
            let mut quote = current_quote(tx, id, revision)?;
            if quote.conversion.is_some() {
                return Err(rule(RuleViolation::InvalidTransition));
            }
            known_status(&quote)?;
            let status = match decision {
                QuoteDecision::Accept => QuoteStatus::Accepted,
                QuoteDecision::Reject => QuoteStatus::Rejected,
            };
            status.code().clone_into(&mut quote.status);
            save_quote(tx, quote)
        },
    )
}

pub fn clone_quote<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: QuoteId,
    key: Option<&IdempotencyKey>,
) -> Result<QuoteView> {
    run.write_keyed(
        OperationId::QuoteClone,
        &[],
        key,
        &id,
        |tx, ctx| copy_quote(tx, ctx, id),
        |tx, ids| read_view(tx, first_quote(ids)?),
    )
}

/// Creates the work of an accepted quote, one job per item, or nothing at all.
pub fn convert_quote<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: QuoteId,
    revision: i64,
    to: ConversionTarget,
    key: Option<&IdempotencyKey>,
) -> Result<ConversionView> {
    run.write_keyed(
        OperationId::QuoteConvert,
        &[FieldId::QuoteTarget],
        key,
        &(id, revision, &to),
        |tx, ctx| convert(tx, ctx, id, revision, &to),
        |tx, ids| {
            let quote = stored_quote(tx, first_quote(ids)?)?;
            conversion_view(tx, &quote)?.ok_or(BackendError::DatasetDamaged)
        },
    )
}

impl Audited for QuoteView {
    fn subject(&self) -> AuditSubject {
        subject(self.id)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

impl Audited for ConversionView {
    fn subject(&self) -> AuditSubject {
        subject(self.quote)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.quote.0]
    }
}

fn subject(id: QuoteId) -> AuditSubject {
    AuditSubject {
        kind: RecordKind::Quote.code(),
        id: id.0,
    }
}

fn insert_quote(
    tx: &mut (impl QuoteTx + BusinessTx + PricingTx + ReferenceTx + WorkTx),
    ctx: &Ctx,
    request: &NewQuote,
) -> Result<QuoteView> {
    check_title(&request.title)?;
    check_notes(FieldId::QuoteNotes, request.notes.as_deref())?;
    check_date_order(request.requested_on, request.answered_on)?;
    let party = tx.party(request.client)?.ok_or(BackendError::NotFound)?;
    require_active(!party.archived)?;
    if let Some(contact) = request.contact {
        check_contact(tx, request.client, contact)?;
    }
    let currency = match &request.currency {
        Some(code) => CurrencyTable::builtin().get(code)?,
        None => stored_currency(&party.currency)?,
    };
    let items = built_items(tx, ctx, request.client, currency, &[], &request.items)?;
    let quote = StoredQuote {
        id: QuoteId(ctx.ids.next_id()),
        code: tx.allocate_code(CodeSeries::Quote, ctx.now, ctx.actor)?,
        client: request.client,
        contact: request.contact,
        title: request.title.clone(),
        currency: currency.code().as_str().to_owned(),
        status: QuoteStatus::Unknown.code().to_owned(),
        requested_on: request.requested_on,
        answered_on: request.answered_on,
        notes: request.notes.clone(),
        total_minor: total_of(&items)?,
        conversion: None,
        cloned_from: None,
        created_at: ctx.now,
        revision: 0,
    };
    store_new(tx, quote, &items)
}

/// A new open quote with the header and item snapshots of `id`.
fn copy_quote(
    tx: &mut (impl QuoteTx + BusinessTx + ReferenceTx + WorkTx),
    ctx: &Ctx,
    id: QuoteId,
) -> Result<QuoteView> {
    let source = stored_quote(tx, id)?;
    let party = tx.party(source.client)?.ok_or(BackendError::NotFound)?;
    require_active(!party.archived)?;
    if let Some(contact) = source.contact {
        check_contact(tx, source.client, contact)?;
    }
    stored_currency(&source.currency)?;
    let mut items = tx.items(id)?;
    for item in &mut items {
        check_service(tx, item.service)?;
        item.id = QuoteItemId(ctx.ids.next_id());
    }
    let copy = StoredQuote {
        id: QuoteId(ctx.ids.next_id()),
        code: tx.allocate_code(CodeSeries::Quote, ctx.now, ctx.actor)?,
        status: QuoteStatus::Unknown.code().to_owned(),
        conversion: None,
        cloned_from: Some(id),
        created_at: ctx.now,
        revision: 0,
        ..source
    };
    store_new(tx, copy, &items)
}

fn store_new(
    tx: &mut (impl QuoteTx + BusinessTx + WorkTx),
    quote: StoredQuote,
    items: &[StoredQuoteItem],
) -> Result<QuoteView> {
    tx.insert_quote(&quote)?;
    tx.replace_items(quote.id, items)?;
    quote_view(tx, quote)
}

fn apply_header(
    tx: &mut impl ReferenceTx,
    quote: &mut StoredQuote,
    patch: &QuotePatch,
) -> Result<()> {
    if let Some(title) = &patch.title {
        check_title(title)?;
        quote.title.clone_from(title);
    }
    if let Patch::Set(notes) = &patch.notes {
        check_notes(FieldId::QuoteNotes, Some(notes))?;
    }
    // Only a contact the quote did not already hold is checked.
    if let Patch::Set(contact) = patch.contact
        && quote.contact != Some(contact)
    {
        check_contact(tx, quote.client, contact)?;
    }
    apply(&patch.contact, &mut quote.contact);
    apply(&patch.notes, &mut quote.notes);
    apply(&patch.requested_on, &mut quote.requested_on);
    apply(&patch.answered_on, &mut quote.answered_on);
    if !patch.requested_on.is_keep() || !patch.answered_on.is_keep() {
        check_date_order(quote.requested_on, quote.answered_on)?;
    }
    Ok(())
}

/// An accepted quote can only go back to Received, which reopens its items
/// (OQ-34).
fn move_to(quote: &mut StoredQuote, to: OpenQuoteStatus) -> Result<()> {
    let from = known_status(quote)?;
    if from == QuoteStatus::Accepted && to != OpenQuoteStatus::Received {
        return Err(rule(RuleViolation::InvalidTransition));
    }
    let status = match to {
        OpenQuoteStatus::Unknown => QuoteStatus::Unknown,
        OpenQuoteStatus::Received => QuoteStatus::Received,
        OpenQuoteStatus::Corrected => QuoteStatus::Corrected,
    };
    status.code().clone_into(&mut quote.status);
    Ok(())
}

fn replace_items(
    tx: &mut (impl QuoteTx + PricingTx + ReferenceTx),
    ctx: &Ctx,
    quote: &mut StoredQuote,
    inputs: &[QuoteItemInput],
) -> Result<()> {
    if matches!(
        known_status(quote)?,
        QuoteStatus::Accepted | QuoteStatus::Rejected
    ) {
        return Err(rule(RuleViolation::QuoteNotEditable));
    }
    let currency = stored_currency(&quote.currency)?;
    let held = tx.items(quote.id)?;
    let items = built_items(tx, ctx, quote.client, currency, &held, inputs)?;
    quote.total_minor = total_of(&items)?;
    tx.replace_items(quote.id, &items)
}

/// The stored form of `inputs`, in order. An input naming one of the `held`
/// items keeps its id and, without new pricing, its snapshot.
fn built_items(
    tx: &mut (impl PricingTx + ReferenceTx),
    ctx: &Ctx,
    client: wl_backend_api::ClientId,
    currency: Currency,
    held: &[StoredQuoteItem],
    inputs: &[QuoteItemInput],
) -> Result<Vec<StoredQuoteItem>> {
    if inputs.len() > MAX_ITEMS {
        return Err(invalid(FieldId::QuoteItems, FieldReason::TooLong));
    }
    let mut items: Vec<StoredQuoteItem> = Vec::with_capacity(inputs.len());
    for (position, input) in (1..).zip(inputs) {
        check_item_name(&input.name)?;
        check_notes(FieldId::QuoteItems, input.notes.as_deref())?;
        let prior = input
            .id
            .map(|id| {
                let found = held.iter().find(|item| item.id == id);
                found.ok_or(BackendError::NotFound)
            })
            .transpose()?;
        if items.iter().any(|item| Some(item.id) == input.id) {
            return Err(invalid(FieldId::QuoteItems, FieldReason::Duplicate));
        }
        check_item_references(tx, prior, input)?;
        let pricing = match (&input.pricing, prior) {
            (Some(requested), _) => {
                pricing::snapshot(tx, client, currency.code(), input.service, requested)
                    .map_err(on_quote_items)?
            }
            (None, Some(prior)) => prior.pricing.clone(),
            (None, None) => return Err(invalid(FieldId::QuoteItems, FieldReason::Required)),
        };
        items.push(StoredQuoteItem {
            id: input.id.unwrap_or_else(|| QuoteItemId(ctx.ids.next_id())),
            position,
            name: input.name.clone(),
            service_group: input.service_group,
            service: input.service,
            notes: input.notes.clone(),
            pricing,
        });
    }
    Ok(items)
}

/// Checks only the references the item did not already hold.
fn check_item_references(
    tx: &mut (impl PricingTx + ReferenceTx),
    prior: Option<&StoredQuoteItem>,
    input: &QuoteItemInput,
) -> Result<()> {
    if let Some(group) = input.service_group
        && prior.and_then(|item| item.service_group) != Some(group)
    {
        let found = tx.service_group(group)?.ok_or(BackendError::NotFound)?;
        require_active(found.archived_at.is_none())?;
    }
    if prior.and_then(|item| item.service) != input.service {
        check_service(tx, input.service)?;
    }
    Ok(())
}

/// Item pricing is checked as that of a job; report it on the quote.
fn on_quote_items(error: BackendError) -> BackendError {
    match error {
        BackendError::Validation(FieldError {
            field: FieldId::JobPricing,
            reason,
        }) => invalid(FieldId::QuoteItems, reason),
        other => other,
    }
}

fn convert(
    tx: &mut (impl QuoteTx + BusinessTx + ReferenceTx + WorkTx + SettingsTx),
    ctx: &Ctx,
    id: QuoteId,
    revision: i64,
    to: &ConversionTarget,
) -> Result<ConversionView> {
    let mut quote = stored_quote(tx, id)?;
    // Before the revision, so that the loser of a race learns why.
    if quote.conversion.is_some() {
        return Err(rule(RuleViolation::QuoteAlreadyConverted));
    }
    require_revision(tx, &quote, revision)?;
    let items = convertible_items(tx, &quote, to)?;
    let project = match to {
        ConversionTarget::Project { name } => {
            let name = name.as_deref().unwrap_or(&quote.title);
            Some(create_project(tx, ctx, &quote, name)?)
        }
        ConversionTarget::Independent => None,
    };
    for item in items {
        create_job(tx, ctx, &quote, project, item)?;
    }
    let conversion = StoredConversion {
        converted_at: ctx.now,
        target: target_code(to).to_owned(),
        project,
    };
    if !tx.mark_converted(id, &conversion)? {
        return Err(rule(RuleViolation::QuoteAlreadyConverted));
    }
    quote.conversion = Some(conversion);
    advance(&mut quote)?;
    tx.update_quote(&quote)?;
    conversion_view(tx, &quote)?.ok_or(BackendError::DatasetDamaged)
}

/// The items of a quote that may be turned into the work `to` asks for.
fn convertible_items(
    tx: &mut (impl QuoteTx + ReferenceTx + SettingsTx),
    quote: &StoredQuote,
    to: &ConversionTarget,
) -> Result<Vec<StoredQuoteItem>> {
    if known_status(quote)? != QuoteStatus::Accepted {
        return Err(rule(RuleViolation::QuoteNotAccepted));
    }
    let items = tx.items(quote.id)?;
    if items.is_empty() {
        return Err(rule(RuleViolation::QuoteEmpty));
    }
    let party = tx.party(quote.client)?.ok_or(BackendError::NotFound)?;
    check_new_work_client(&party)?;
    check_conversion(workflow_mode(&tx.business_settings()?)?, to)?;
    if let Some(contact) = quote.contact {
        check_contact(tx, quote.client, contact)?;
    }
    stored_currency(&quote.currency)?;
    Ok(items)
}

fn create_project(
    tx: &mut (impl WorkTx + BusinessTx),
    ctx: &Ctx,
    quote: &StoredQuote,
    name: &str,
) -> Result<ProjectId> {
    check_line(FieldId::QuoteTarget, name)?;
    let id = ProjectId(ctx.ids.next_id());
    let code = tx.allocate_code(CodeSeries::Project, ctx.now, ctx.actor)?;
    tx.insert_project(&StoredProject {
        id,
        code,
        client: quote.client,
        name: name.to_owned(),
        description: None,
        start_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: WorkStatus::Open.code().to_owned(),
        origin_quote: Some(quote.id),
        created_at: ctx.now,
        revision: 0,
    })?;
    Ok(id)
}

/// The job of one item, holding a copy of its snapshot.
fn create_job(
    tx: &mut (impl WorkTx + BusinessTx + ReferenceTx),
    ctx: &Ctx,
    quote: &StoredQuote,
    project: Option<ProjectId>,
    item: StoredQuoteItem,
) -> Result<()> {
    check_service(tx, item.service)?;
    let code = tx.allocate_code(CodeSeries::Job, ctx.now, ctx.actor)?;
    tx.insert_job(&StoredJob {
        id: wl_backend_api::JobId(ctx.ids.next_id()),
        code,
        client: quote.client,
        project,
        contact: quote.contact,
        name: item.name,
        client_reference: None,
        po_number: None,
        service_group: item.service_group,
        service: item.service,
        currency: quote.currency.clone(),
        pricing: StoredJobPricing::Snapshot(Box::new(item.pricing)),
        assigned_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: JobStatus::Open.code().to_owned(),
        work_notes: item.notes,
        instructions: None,
        origin_quote: Some(quote.id),
        origin_quote_item: Some(item.id),
        created_at: ctx.now,
        revision: 0,
    })
}

fn check_contact(
    tx: &mut impl ReferenceTx,
    client: wl_backend_api::ClientId,
    contact: ContactId,
) -> Result<()> {
    let (owner, archived) = tx.contact_owner(contact)?.ok_or(BackendError::NotFound)?;
    check_same_client(client, owner)?;
    require_active(!archived)
}

fn check_service(tx: &mut impl ReferenceTx, id: Option<ServiceId>) -> Result<()> {
    let Some(id) = id else { return Ok(()) };
    let found = tx.service_ref(id)?.ok_or(BackendError::NotFound)?;
    require_active(!found.archived)
}

fn require_active(active: bool) -> Result<()> {
    if active {
        Ok(())
    } else {
        Err(rule(RuleViolation::ArchivedReference))
    }
}

fn check_title(title: &str) -> Result<()> {
    check_line(FieldId::QuoteTitle, title)
}

fn check_item_name(name: &str) -> Result<()> {
    check_line(FieldId::QuoteItems, name)
}

/// A required name of bounded length.
fn check_line(field: FieldId, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(invalid(field, FieldReason::Required));
    }
    check_text(field, LINE_CHARS, text)
}

fn check_notes(field: FieldId, notes: Option<&str>) -> Result<()> {
    notes.map_or(Ok(()), |notes| check_text(field, TEXT_CHARS, notes))
}

/// Text is stored verbatim; only NUL and an oversize value are refused.
fn check_text(field: FieldId, limit: usize, text: &str) -> Result<()> {
    if text.contains('\0') {
        return Err(invalid(field, FieldReason::Malformed));
    }
    if text.chars().count() > limit {
        return Err(invalid(field, FieldReason::TooLong));
    }
    Ok(())
}

/// An answer may not precede the request.
fn check_date_order(requested: Option<CivilDate>, answered: Option<CivilDate>) -> Result<()> {
    match (requested, answered) {
        (Some(requested), Some(answered)) if answered < requested => {
            Err(invalid(FieldId::QuoteAnsweredOn, FieldReason::DateOrder))
        }
        _ => Ok(()),
    }
}

fn apply<T: Clone>(change: &Patch<T>, target: &mut Option<T>) {
    match change {
        Patch::Keep => {}
        Patch::Clear => *target = None,
        Patch::Set(value) => *target = Some(value.clone()),
    }
}

fn total_of(items: &[StoredQuoteItem]) -> Result<i64> {
    items
        .iter()
        .try_fold(0_i64, |sum, item| {
            sum.checked_add(item.pricing.amount_minor)
        })
        .ok_or(BackendError::ArithmeticOverflow)
}

fn stored_currency(code: &str) -> Result<Currency> {
    CurrencyTable::builtin()
        .get(code)
        .map_err(|_| BackendError::NeedsReview)
}

/// The stored status, which a change is about to rely on.
fn known_status(quote: &StoredQuote) -> Result<QuoteStatus> {
    QuoteStatus::parse_code(&quote.status).ok_or(BackendError::NeedsReview)
}

fn stored_quote(tx: &mut impl QuoteTx, id: QuoteId) -> Result<StoredQuote> {
    tx.quote(id)?.ok_or(BackendError::NotFound)
}

fn require_revision(tx: &mut impl BusinessTx, quote: &StoredQuote, expected: i64) -> Result<()> {
    if expose(tx.epoch()?, quote.revision)? == expected {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

/// The quote, if the caller read it at its current revision.
fn current_quote(
    tx: &mut (impl QuoteTx + BusinessTx),
    id: QuoteId,
    revision: i64,
) -> Result<StoredQuote> {
    let quote = stored_quote(tx, id)?;
    require_revision(tx, &quote, revision)?;
    Ok(quote)
}

fn first_quote(ids: &[RecordId]) -> Result<QuoteId> {
    ids.first()
        .map(|id| QuoteId(*id))
        .ok_or(BackendError::DatasetDamaged)
}

fn advance(quote: &mut StoredQuote) -> Result<()> {
    quote.revision =
        wl_domain::checked_increment(quote.revision).ok_or(BackendError::InvalidValue)?;
    Ok(())
}

fn save_quote(
    tx: &mut (impl QuoteTx + BusinessTx + WorkTx),
    mut quote: StoredQuote,
) -> Result<QuoteView> {
    advance(&mut quote)?;
    tx.update_quote(&quote)?;
    quote_view(tx, quote)
}

/// Lists are ordered by creation.
fn position(quote: &StoredQuote) -> Keyset {
    Keyset {
        key: quote.created_at.to_rfc3339(),
        id: quote.id.0,
    }
}

fn read_view(tx: &mut (impl QuoteTx + BusinessTx), id: QuoteId) -> Result<QuoteView> {
    let quote = stored_quote(tx, id)?;
    quote_view(tx, quote)
}

fn quote_view(tx: &mut (impl QuoteTx + BusinessTx), quote: StoredQuote) -> Result<QuoteView> {
    let items = tx
        .items(quote.id)?
        .into_iter()
        .map(|item| item_view(&quote.currency, item))
        .collect::<Result<_>>()?;
    Ok(QuoteView {
        conversion: conversion_view(tx, &quote)?,
        status: coded_status(&quote.status),
        total: amount(&quote.currency, quote.total_minor),
        revision: expose(tx.epoch()?, quote.revision)?,
        items,
        id: quote.id,
        code: quote.code.as_str().to_owned(),
        client: quote.client,
        contact: quote.contact,
        title: quote.title,
        currency: quote.currency,
        requested_on: quote.requested_on,
        answered_on: quote.answered_on,
        notes: quote.notes,
        cloned_from: quote.cloned_from,
        created_at: quote.created_at,
    })
}

fn quote_row(quote: StoredQuote, epoch: u32) -> Result<QuoteRow> {
    Ok(QuoteRow {
        status: coded_status(&quote.status),
        total: amount(&quote.currency, quote.total_minor),
        revision: expose(epoch, quote.revision)?,
        id: quote.id,
        code: quote.code.as_str().to_owned(),
        title: quote.title,
        client: quote.client,
    })
}

fn item_view(currency: &str, item: StoredQuoteItem) -> Result<QuoteItemView> {
    Ok(QuoteItemView {
        pricing: pricing_view(currency, &item.pricing)?,
        id: item.id,
        position: item.position,
        name: item.name,
        service_group: item.service_group,
        service: item.service,
        notes: item.notes,
    })
}

/// A snapshot in a currency this version does not know keeps everything but its
/// amounts, whose scale is unknown.
fn pricing_view(currency: &str, stored: &StoredPricing) -> Result<PricingView> {
    if let Ok(known) = CurrencyTable::builtin().get(currency) {
        return pricing::view(known, stored);
    }
    // Every field but the amounts is independent of the currency.
    let mut view = pricing::view(stored_currency("EUR")?, stored)?;
    currency.clone_into(&mut view.currency);
    view.minimum_fee_applied = stored
        .minimum_fee_minor
        .map(|minor| amount(currency, minor));
    view.total = amount(currency, stored.amount_minor);
    Ok(view)
}

/// The amount is empty for a currency this version does not know: minor units
/// shown at a guessed scale would be a wrong amount.
fn amount(currency: &str, minor: i64) -> Amount {
    let amount = CurrencyTable::builtin()
        .get(currency)
        .map(|known| Money::from_minor(known, minor).to_canonical_string())
        .unwrap_or_default();
    Amount {
        currency: currency.to_owned(),
        amount,
    }
}

fn coded_status(code: &str) -> Coded<QuoteStatus> {
    let value = QuoteStatus::parse_code(code);
    Coded {
        needs_review: value.is_none(),
        value,
        code: code.to_owned(),
    }
}

fn target_code(to: &ConversionTarget) -> &'static str {
    match to {
        ConversionTarget::Project { .. } => "project",
        ConversionTarget::Independent => "independent",
    }
}

fn conversion_view(tx: &mut impl QuoteTx, quote: &StoredQuote) -> Result<Option<ConversionView>> {
    let Some(conversion) = &quote.conversion else {
        return Ok(None);
    };
    let target = match conversion.target.as_str() {
        "project" => Some(ConversionKind::Project),
        "independent" => Some(ConversionKind::Independent),
        _ => None,
    };
    Ok(Some(ConversionView {
        quote: quote.id,
        converted_at: conversion.converted_at,
        target: Coded {
            needs_review: target.is_none(),
            value: target,
            code: conversion.target.clone(),
        },
        project: conversion.project,
        jobs: tx.converted_jobs(quote.id)?,
    }))
}

fn rule(violation: RuleViolation) -> BackendError {
    BackendError::Rule(violation)
}

fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}
