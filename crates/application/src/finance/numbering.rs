//! Legal numbers (ALG-11): which sequence a document draws on, the number it
//! would get or gets, the owner's numbering settings and the base-currency lock
//! (AD-16).

use wl_backend_api::{
    BackendError, BaseCurrencyView, ClientId, CreditNoteQuery, DocumentKind, DocumentStatus,
    FieldId, InvoiceQuery, NumberCounter, NumberingId, NumberingInput, NumberingState,
    NumberingView, OperationId, RecordKind, ResetPeriod, Result, RuleViolation,
};
use wl_domain::finance::NumberFormat;
use wl_domain::finance::codes::NumberOrigin;
use wl_domain::{CivilDate, CodeSet, CurrencyTable};

use crate::query::Keyset;
use crate::revision::expose;
use crate::runner::{Ctx, UseCase};
use crate::{
    AccessGate, AuditAction, AuditEntry, AuditSubject, BusinessStore, BusinessTx, CashKind, CashTx,
    CreditTx, CrmTx, Fingerprinter, InvoiceTx, LegacyFinanceTx, NumberingTx, ProfileLock,
    ReferenceTx, SettingsTx, StoredDocumentNumber, StoredSequence,
};

use super::views::Changed;

/// The audit subject of the settings row, identified by its dataset.
const SETTINGS_SUBJECT: &str = "business_setting";
const MAX_AFFIX_CHARS: usize = 24;
const DEFAULT_MIN_DIGITS: u8 = 4;
/// The prefixes of the built-in formats, as [`NumberFormat::default_for`] writes
/// them.
const DEFAULT_PREFIXES: [(DocumentKind, &str); 2] = [
    (DocumentKind::Invoice, "{YYYY}-"),
    (DocumentKind::CreditNote, "NC-{YYYY}-"),
];

// Allocation.

/// The sequence a document draws on, or the built-in one not yet stored.
struct Choice {
    stored: Option<StoredSequence>,
    format: NumberFormat,
}

fn choose(tx: &mut impl NumberingTx, kind: DocumentKind, client: ClientId) -> Result<Choice> {
    let stored = match tx.active_sequence(kind, Some(client))? {
        Some(own) => Some(own),
        None => tx.active_sequence(kind, None)?,
    };
    let format = match &stored {
        Some(sequence) => format_of(sequence)?,
        // An archived global sequence is never silently replaced (OQ-45).
        None if had_global(&tx.sequences()?, kind) => {
            return Err(BackendError::Rule(RuleViolation::NumberingNotConfigured));
        }
        None => NumberFormat::default_for(kind),
    };
    Ok(Choice { stored, format })
}

fn had_global(sequences: &[StoredSequence], kind: DocumentKind) -> bool {
    sequences
        .iter()
        .any(|sequence| sequence.kind == kind.code() && sequence.client.is_none())
}

fn format_of(sequence: &StoredSequence) -> Result<NumberFormat> {
    let reset = ResetPeriod::parse_code(&sequence.reset).ok_or(BackendError::NeedsReview)?;
    NumberFormat::new(
        &sequence.prefix,
        &sequence.suffix,
        sequence.min_digits,
        reset,
    )
    .map_err(|_| BackendError::NeedsReview)
}

/// A number must be new both as a legal number and as an internal code.
fn require_free(tx: &mut impl NumberingTx, kind: DocumentKind, number: &str) -> Result<()> {
    if tx.number_taken(kind, number)? || tx.code_exists(number)? {
        return Err(BackendError::Rule(RuleViolation::NumberCollision));
    }
    Ok(())
}

/// The number a document of `client` dated `date` would get. Writes nothing.
pub(crate) fn peek(
    tx: &mut impl NumberingTx,
    kind: DocumentKind,
    client: ClientId,
    date: CivilDate,
) -> Result<String> {
    let choice = choose(tx, kind, client)?;
    let next = match &choice.stored {
        Some(sequence) => tx
            .counter(sequence.id, &choice.format.period_key(date))?
            .map_or(1, |counter| counter.next_value),
        None => 1,
    };
    let number = choice.format.render(date, next);
    require_free(tx, kind, &number)?;
    Ok(number)
}

/// Takes the number of `document` inside the transaction that issues it, with
/// its own audit row.
pub(crate) fn allocate(
    tx: &mut (impl NumberingTx + BusinessTx),
    ctx: &Ctx,
    kind: DocumentKind,
    client: ClientId,
    date: CivilDate,
    document: AuditSubject,
) -> Result<StoredDocumentNumber> {
    let choice = choose(tx, kind, client)?;
    let sequence = match choice.stored {
        Some(sequence) => sequence.id,
        None => {
            let sequence = default_sequence(ctx, kind);
            tx.insert_sequence(&sequence)?;
            let created = super::views::subject(RecordKind::NumberingSequence, sequence.id.0);
            ctx.audit_affected(tx, created)?;
            sequence.id
        }
    };
    let period = choice.format.period_key(date);
    let value = tx.take_number(sequence, &period)?;
    let number = choice.format.render(date, value);
    require_free(tx, kind, &number)?;
    let entry = AuditEntry {
        subject: Some(document),
        ..AuditEntry::succeeded(ctx.now, ctx.actor, AuditAction::NumberAllocate)
    };
    let allocated = StoredDocumentNumber {
        id: ctx.ids.next_id(),
        kind: kind.code().to_owned(),
        number,
        origin: NumberOrigin::Issued.code().to_owned(),
        sequence: Some(sequence),
        period: Some(period),
        value: Some(value),
        allocated_at: ctx.now,
        audit_seq: tx.append_audit(entry)?,
    };
    tx.insert_document_number(&allocated)?;
    Ok(allocated)
}

fn default_prefix(kind: DocumentKind) -> &'static str {
    DEFAULT_PREFIXES
        .iter()
        .find(|(listed, _)| *listed == kind)
        .map_or("", |(_, prefix)| prefix)
}

fn default_sequence(ctx: &Ctx, kind: DocumentKind) -> StoredSequence {
    StoredSequence {
        id: NumberingId(ctx.ids.next_id()),
        kind: kind.code().to_owned(),
        client: None,
        prefix: default_prefix(kind).to_owned(),
        suffix: String::new(),
        min_digits: DEFAULT_MIN_DIGITS,
        reset: ResetPeriod::Yearly.code().to_owned(),
        archived_at: None,
        created_at: ctx.now,
        revision: 0,
    }
}

// Settings.

/// Every stored sequence, archived ones included, and each built-in default not
/// yet created. A counter is shown for the current period.
pub fn list<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
) -> Result<Vec<NumberingView>> {
    run.read(OperationId::NumberingList, |tx, ctx| {
        let sequences = tx.sequences()?;
        let epoch = tx.epoch()?;
        let missing: Vec<_> = DEFAULT_PREFIXES
            .iter()
            .filter(|(kind, _)| !had_global(&sequences, *kind))
            .map(|(kind, _)| default_view(ctx, *kind))
            .collect();
        let mut views = sequences
            .into_iter()
            .map(|sequence| view(tx, ctx.today, epoch, sequence, None))
            .collect::<Result<Vec<_>>>()?;
        views.extend(missing);
        Ok(views)
    })
}

pub fn define<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    input: &NumberingInput,
) -> Result<NumberingView> {
    let changed = run.write(OperationId::NumberingDefine, &[], |tx, ctx| {
        let format = checked_format(input)?;
        if let Some(client) = input.client {
            tx.client(client)?.ok_or(BackendError::NotFound)?;
        }
        let sequence = StoredSequence {
            id: NumberingId(ctx.ids.next_id()),
            kind: input.kind.code().to_owned(),
            client: input.client,
            prefix: input.prefix.clone(),
            suffix: input.suffix.clone(),
            min_digits: input.min_digits,
            reset: input.reset.code().to_owned(),
            archived_at: None,
            created_at: ctx.now,
            revision: 0,
        };
        if tx.active_sequence(input.kind, input.client)?.is_some() {
            return Err(BackendError::Rule(RuleViolation::SequenceOverlap));
        }
        require_distinct(tx, &sequence, &format, ctx.today)?;
        tx.insert_sequence(&sequence)?;
        changed(tx, ctx.today, sequence, None)
    })?;
    Ok(changed.view)
}

/// Changes the format of a sequence; its kind and client never change.
pub fn update<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: NumberingId,
    rev: i64,
    input: &NumberingInput,
) -> Result<NumberingView> {
    let changed = run.write(OperationId::NumberingUpdate, &[], |tx, ctx| {
        let mut sequence = active(tx, id, rev)?;
        if sequence.kind != input.kind.code() || sequence.client != input.client {
            return Err(BackendError::Rule(RuleViolation::InvalidTransition));
        }
        let format = checked_format(input)?;
        sequence.prefix.clone_from(&input.prefix);
        sequence.suffix.clone_from(&input.suffix);
        sequence.min_digits = input.min_digits;
        sequence.reset = input.reset.code().to_owned();
        require_distinct(tx, &sequence, &format, ctx.today)?;
        save(tx, ctx.today, sequence, None)
    })?;
    Ok(changed.view)
}

pub fn archive<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: NumberingId,
    rev: i64,
) -> Result<NumberingView> {
    let changed = run.write(OperationId::NumberingArchive, &[], |tx, ctx| {
        let mut sequence = active(tx, id, rev)?;
        sequence.archived_at = Some(ctx.now);
        save(tx, ctx.today, sequence, None)
    })?;
    Ok(changed.view)
}

/// Sets the next value of one period, above every value used in it.
pub fn set_next<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: NumberingId,
    rev: i64,
    period: &str,
    next_value: u64,
) -> Result<NumberingView> {
    let changed = run.write(OperationId::NumberingSetNext, &[], |tx, ctx| {
        let sequence = active(tx, id, rev)?;
        let format = format_of(&sequence)?;
        let date = period_date(period, ctx.today)
            .filter(|date| format.period_key(*date) == period)
            .ok_or(BackendError::Rule(RuleViolation::SequenceFormat))?;
        if next_value <= tx.max_used(id, period)?.unwrap_or(0) {
            return Err(BackendError::Rule(RuleViolation::NextValueUsed));
        }
        tx.set_counter(id, period, next_value)?;
        save(tx, ctx.today, sequence, Some((period.to_owned(), date)))
    })?;
    Ok(changed.view)
}

/// A date of the period `key`: `-`, `YYYY` or `YYYY-MM`.
fn period_date(key: &str, today: CivilDate) -> Option<CivilDate> {
    let text = match key.len() {
        1 => return Some(today),
        4 => format!("{key}-01-01"),
        7 => format!("{key}-01"),
        _ => return None,
    };
    CivilDate::parse(&text).ok()
}

fn checked_format(input: &NumberingInput) -> Result<NumberFormat> {
    let too_long = |text: &str| text.chars().count() > MAX_AFFIX_CHARS;
    if too_long(&input.prefix) || too_long(&input.suffix) {
        return Err(BackendError::Rule(RuleViolation::SequenceFormat));
    }
    Ok(NumberFormat::new(
        &input.prefix,
        &input.suffix,
        input.min_digits,
        input.reset,
    )?)
}

/// No other active sequence of the kind, nor the built-in default still to be
/// created, may write the same prefix and suffix.
fn require_distinct(
    tx: &mut impl NumberingTx,
    sequence: &StoredSequence,
    format: &NumberFormat,
    today: CivilDate,
) -> Result<()> {
    let overlap = BackendError::Rule(RuleViolation::SequenceOverlap);
    let kind = DocumentKind::parse_code(&sequence.kind).ok_or(BackendError::NeedsReview)?;
    let others = tx.sequences()?;
    let shared = others.iter().any(|other| {
        other.id != sequence.id
            && other.kind == sequence.kind
            && other.archived_at.is_none()
            && other.prefix == sequence.prefix
            && other.suffix == sequence.suffix
    });
    let default_pending = sequence.client.is_some() && !had_global(&others, kind);
    // The same text around the value is the same prefix and suffix.
    let like_default =
        || format.render(today, 1) == NumberFormat::default_for(kind).render(today, 1);
    let default_shared = default_pending
        && ((sequence.prefix == default_prefix(kind) && sequence.suffix.is_empty())
            || like_default());
    if shared || default_shared {
        return Err(overlap);
    }
    Ok(())
}

/// The active sequence the caller read at `rev`.
fn active(
    tx: &mut (impl NumberingTx + BusinessTx),
    id: NumberingId,
    rev: i64,
) -> Result<StoredSequence> {
    let sequence = tx
        .sequences()?
        .into_iter()
        .find(|sequence| sequence.id == id)
        .ok_or(BackendError::NotFound)?;
    if expose(tx.epoch()?, sequence.revision)? != rev {
        return Err(BackendError::Conflict);
    }
    if sequence.archived_at.is_some() {
        return Err(BackendError::Rule(RuleViolation::InvalidTransition));
    }
    Ok(sequence)
}

fn save(
    tx: &mut (impl NumberingTx + BusinessTx),
    today: CivilDate,
    mut sequence: StoredSequence,
    also: Option<(String, CivilDate)>,
) -> Result<Changed<NumberingView>> {
    sequence.revision += 1;
    tx.update_sequence(&sequence)?;
    changed(tx, today, sequence, also)
}

fn changed(
    tx: &mut (impl NumberingTx + BusinessTx),
    today: CivilDate,
    sequence: StoredSequence,
    also: Option<(String, CivilDate)>,
) -> Result<Changed<NumberingView>> {
    let id = sequence.id.0;
    let epoch = tx.epoch()?;
    let view = view(tx, today, epoch, sequence, also)?;
    Ok(Changed::new(view, RecordKind::NumberingSequence, id))
}

fn view(
    tx: &mut impl NumberingTx,
    today: CivilDate,
    epoch: u32,
    sequence: StoredSequence,
    also: Option<(String, CivilDate)>,
) -> Result<NumberingView> {
    let format = format_of(&sequence)?;
    let current = (format.period_key(today), today);
    let mut periods = vec![current];
    periods.extend(also.filter(|(period, _)| *period != periods[0].0));
    let mut counters = Vec::with_capacity(periods.len());
    for (period, date) in periods {
        let next_value = tx
            .counter(sequence.id, &period)?
            .map_or(1, |counter| counter.next_value);
        let last_number = tx
            .max_used(sequence.id, &period)?
            .map(|used| format.render(date, used));
        counters.push(NumberCounter {
            period,
            next_value,
            last_number,
        });
    }
    let next = counters.first().map_or(1, |counter| counter.next_value);
    Ok(NumberingView {
        id: Some(sequence.id),
        state: match sequence.archived_at {
            Some(_) => NumberingState::Archived,
            None => NumberingState::Active,
        },
        kind: DocumentKind::parse_code(&sequence.kind).ok_or(BackendError::NeedsReview)?,
        client: sequence.client,
        example: format.render(today, next),
        reset: ResetPeriod::parse_code(&sequence.reset).ok_or(BackendError::NeedsReview)?,
        prefix: sequence.prefix,
        suffix: sequence.suffix,
        min_digits: sequence.min_digits,
        counters,
        revision: Some(expose(epoch, sequence.revision)?),
    })
}

fn default_view(ctx: &Ctx, kind: DocumentKind) -> NumberingView {
    NumberingView {
        id: None,
        state: NumberingState::DefaultNotCreated,
        kind,
        client: None,
        prefix: default_prefix(kind).to_owned(),
        suffix: String::new(),
        min_digits: DEFAULT_MIN_DIGITS,
        reset: ResetPeriod::Yearly,
        counters: Vec::new(),
        example: NumberFormat::default_for(kind).render(ctx.today, 1),
        revision: None,
    }
}

// Base currency.

/// Whether a posted record, or schema-3 money, already uses the base currency.
fn base_currency_locked(
    tx: &mut (impl InvoiceTx + CreditTx + CashTx + LegacyFinanceTx),
) -> Result<bool> {
    let start: Option<&Keyset> = None;
    for status in [DocumentStatus::Issued, DocumentStatus::Void] {
        let invoices = InvoiceQuery {
            status: Some(status),
            ..InvoiceQuery::default()
        };
        let credits = CreditNoteQuery {
            status: Some(status),
            ..CreditNoteQuery::default()
        };
        if !tx.list_invoices(&invoices, start, 1)?.is_empty()
            || !tx.list_credit_notes(&credits, start, 1)?.is_empty()
        {
            return Ok(true);
        }
    }
    for kind in [CashKind::Payment, CashKind::Refund] {
        if !tx
            .list_cash(kind, &Default::default(), start, 1)?
            .is_empty()
        {
            return Ok(true);
        }
    }
    Ok(!tx.list_legacy_invoices(None, start, 1)?.is_empty()
        || !tx.list_legacy_payments(None, start, 1)?.is_empty())
}

/// The base currency with its lock state and the revision a change must name
/// (FR-39, EC-40).
pub fn base_currency<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
) -> Result<BaseCurrencyView> {
    run.read(OperationId::SettingsGetBaseCurrency, |tx, _| {
        let settings = tx.business_settings()?;
        let revision = expose(tx.epoch()?, settings.revision)?;
        Ok(BaseCurrencyView {
            currency: settings.default_currency,
            locked: base_currency_locked(tx)?,
            revision,
        })
    })
}

/// Changes the base currency while nothing posted depends on it (FR-39).
pub fn set_base_currency<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    currency: &str,
    rev: i64,
) -> Result<BaseCurrencyView> {
    let changed = run.write(
        OperationId::SettingsSetBaseCurrency,
        &[] as &[FieldId],
        |tx, _| {
            let mut settings = tx.business_settings()?;
            let epoch = tx.epoch()?;
            if expose(epoch, settings.revision)? != rev {
                return Err(BackendError::Conflict);
            }
            CurrencyTable::builtin().get(currency)?;
            if base_currency_locked(tx)? {
                return Err(BackendError::Rule(RuleViolation::BaseCurrencyLocked));
            }
            settings.default_currency = currency.to_owned();
            settings.revision += 1;
            tx.update_business_settings(&settings)?;
            let subject = AuditSubject {
                kind: SETTINGS_SUBJECT,
                id: tx.lineage_id()?,
            };
            Ok(Changed {
                view: BaseCurrencyView {
                    currency: settings.default_currency,
                    locked: false,
                    revision: expose(epoch, settings.revision)?,
                },
                subject,
                affected: Vec::new(),
            })
        },
    )?;
    Ok(changed.view)
}
