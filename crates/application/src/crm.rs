//! Clients, contacts and marketing history.
//!
//! Each use case is one operation of the runner. Checks run in the order
//! existence, revision, then field rules, so the earlier failure is reported.

use wl_backend_api::{
    Amount, BackendError, ChannelInput, ClientId, ClientPatch, ClientQuery, ClientRow, ClientView,
    Coded, Consequence, ConsequenceCode, ContactId, ContactPatch, ContactQuery, ContactView,
    Execution, FieldError, FieldId, FieldReason, Fields, HistoryEntryId, HistoryEntryView,
    HistoryPatch, HistoryQuery, IdempotencyKey, Locale, MinimumFee, NewClient, NewContact,
    NewHistoryEntry, OperationId, Outcome, Page, PageRequest, Patch, PlannedRecord, RecordKind,
    Result, RuleViolation,
};
use wl_domain::{
    ChannelKind, CivilDate, CodeSet, Currency, CurrencyTable, DomainError, ExactDecimal,
    HistoryKind, InvoicePeriod, MinimumFeeScope, Money, PartyKind, RecordId,
};

use crate::query::{Keyset, decode_row_cursor, encode_row_cursor};
use crate::revision::expose;
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, ChannelOwner, CodeSeries, CrmTx,
    Fingerprinter, ProfileLock, ReferenceTx, SettingsTx, StoredChannel, StoredClient,
    StoredContact, StoredHistoryEntry,
};

const LINE_CHARS: usize = 512;
const BLOCK_CHARS: usize = 65_536;
const SEARCH_CHARS: usize = 100;
const EMAIL_CHARS: usize = 254;
const PHONE_CHARS: usize = 32;
const PHONE_SYMBOLS: &str = "+-()./ ";
const MAX_PAYMENT_TERMS_DAYS: u16 = 365;

pub fn list_clients<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &ClientQuery,
    page: &PageRequest,
) -> Result<Page<ClientRow>> {
    let op = OperationId::ClientList;
    run.read(op, |tx, _| {
        if let Some(search) = &query.search
            && search.chars().count() > SEARCH_CHARS
        {
            return Err(BackendError::InvalidValue);
        }
        let (rows, next) = paged(
            tx,
            op,
            page,
            date_key_only,
            |tx, after, limit| tx.list_clients(query, after, limit),
            |client| Keyset {
                key: client.created_at.to_rfc3339(),
                id: client.id.0,
            },
        )?;
        let epoch = tx.epoch()?;
        let rows = rows
            .into_iter()
            .map(|client| client_row(client, epoch))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn client<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ClientId,
) -> Result<ClientView> {
    run.read(OperationId::ClientGet, |tx, _| {
        let stored = stored_client(tx, id)?;
        client_view(tx, stored)
    })
}

pub fn create_client<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewClient,
    key: Option<&IdempotencyKey>,
) -> Result<ClientView> {
    run.write_keyed(
        OperationId::ClientCreate,
        &request.fields(),
        key,
        request,
        |tx, ctx| insert_client(tx, ctx, request),
        |tx, ids| {
            let stored = stored_client(tx, ClientId(first(ids)?))?;
            client_view(tx, stored)
        },
    )
}

pub fn update_client<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ClientId,
    revision: i64,
    patch: &ClientPatch,
) -> Result<ClientView> {
    run.write(OperationId::ClientUpdate, &patch.fields(), |tx, ctx| {
        let mut client = current_client(tx, id, revision)?;
        apply_details(&mut client, patch)?;
        apply_money(&mut client, patch)?;
        apply_pm_contact(tx, &mut client, &patch.pm_contact)?;
        if let Some(categories) = &patch.categories {
            check_categories(categories)?;
            tx.replace_categories(id, categories)?;
        }
        let owner = ChannelOwner {
            client: id,
            contact: None,
        };
        let lists = [
            (ChannelKind::Email, FieldId::ClientEmails, &patch.emails),
            (ChannelKind::Phone, FieldId::ClientPhones, &patch.phones),
        ];
        for (kind, field, list) in lists {
            if let Some(list) = list {
                replace_channels(tx, ctx, owner, kind, field, list)?;
            }
        }
        save_client(tx, client)
    })
}

pub fn convert_prospect<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ClientId,
    revision: i64,
) -> Result<ClientView> {
    run.write(OperationId::ClientConvertProspect, &[], |tx, ctx| {
        let mut client = current_client(tx, id, revision)?;
        if known::<PartyKind>(&client.kind)? != PartyKind::Prospect {
            return Err(BackendError::Rule(RuleViolation::NotAProspect));
        }
        client.kind = PartyKind::Client.code().to_owned();
        client.converted_at = Some(ctx.now);
        save_client(tx, client)
    })
}

pub fn archive_client<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ClientId,
    revision: i64,
    execution: Execution,
) -> Result<Outcome<ClientView>> {
    run.sensitive(
        OperationId::ClientArchive,
        &[],
        execution,
        &(id, revision),
        |tx, _| {
            let client = current_client(tx, id, revision)?;
            require_transition(client.archived_at.is_none())?;
            Ok(PlanBody {
                affected: vec![PlannedRecord {
                    kind: RecordKind::Client,
                    id: id.0,
                    code: Some(client.code.as_str().to_owned()),
                    revision,
                }],
                consequences: vec![Consequence {
                    code: ConsequenceCode::RecordArchived,
                    count: 1,
                }],
                financial: None,
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let mut client = current_client(tx, id, revision)?;
            client.archived_at = Some(ctx.now);
            save_client(tx, client)
        },
    )
}

pub fn unarchive_client<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ClientId,
    revision: i64,
) -> Result<ClientView> {
    run.write(OperationId::ClientUnarchive, &[], |tx, _| {
        let mut client = current_client(tx, id, revision)?;
        require_transition(client.archived_at.is_some())?;
        client.archived_at = None;
        save_client(tx, client)
    })
}

pub fn list_contacts<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &ContactQuery,
    page: &PageRequest,
) -> Result<Page<ContactView>> {
    let op = OperationId::ContactList;
    run.read(op, |tx, _| {
        let (rows, next) = paged(
            tx,
            op,
            page,
            |tx, id| Ok(tx.contact(ContactId(id))?.map(|contact| contact.name)),
            |tx, after, limit| {
                stored_client(tx, query.client)?;
                tx.list_contacts(query, after, limit)
            },
            |contact| Keyset {
                key: contact.name.clone(),
                id: contact.id.0,
            },
        )?;
        let rows = rows
            .into_iter()
            .map(|contact| contact_view(tx, contact))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn contact<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ContactId,
) -> Result<ContactView> {
    run.read(OperationId::ContactGet, |tx, _| {
        let stored = stored_contact(tx, id)?;
        contact_view(tx, stored)
    })
}

pub fn create_contact<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewContact,
    key: Option<&IdempotencyKey>,
) -> Result<ContactView> {
    run.write_keyed(
        OperationId::ContactCreate,
        &request.fields(),
        key,
        request,
        |tx, ctx| insert_contact(tx, ctx, request),
        |tx, ids| {
            let stored = stored_contact(tx, ContactId(first(ids)?))?;
            contact_view(tx, stored)
        },
    )
}

pub fn update_contact<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ContactId,
    revision: i64,
    patch: &ContactPatch,
) -> Result<ContactView> {
    run.write(OperationId::ContactUpdate, &patch.fields(), |tx, ctx| {
        let mut contact = current_contact(tx, id, revision)?;
        if let Some(name) = &patch.name {
            require_line(FieldId::ContactName, name)?;
            contact.name.clone_from(name);
        }
        let texts = [
            (
                FieldId::ContactSalutation,
                LINE_CHARS,
                &patch.salutation,
                &mut contact.salutation,
            ),
            (
                FieldId::ContactRole,
                LINE_CHARS,
                &patch.role,
                &mut contact.role,
            ),
            (
                FieldId::ContactNotes,
                BLOCK_CHARS,
                &patch.notes,
                &mut contact.notes,
            ),
        ];
        for (field, limit, change, target) in texts {
            apply_text(field, limit, change, target)?;
        }
        let owner = ChannelOwner {
            client: contact.client,
            contact: Some(id),
        };
        let lists = [
            (ChannelKind::Email, FieldId::ContactEmails, &patch.emails),
            (ChannelKind::Phone, FieldId::ContactPhones, &patch.phones),
        ];
        for (kind, field, list) in lists {
            if let Some(list) = list {
                replace_channels(tx, ctx, owner, kind, field, list)?;
            }
        }
        save_contact(tx, contact)
    })
}

pub fn archive_contact<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ContactId,
    revision: i64,
) -> Result<ContactView> {
    run.write(OperationId::ContactArchive, &[], |tx, ctx| {
        let mut contact = current_contact(tx, id, revision)?;
        require_transition(contact.archived_at.is_none())?;
        contact.archived_at = Some(ctx.now);
        save_contact(tx, contact)
    })
}

pub fn unarchive_contact<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ContactId,
    revision: i64,
) -> Result<ContactView> {
    run.write(OperationId::ContactUnarchive, &[], |tx, _| {
        let mut contact = current_contact(tx, id, revision)?;
        require_transition(contact.archived_at.is_some())?;
        contact.archived_at = None;
        save_contact(tx, contact)
    })
}

pub fn list_history<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &HistoryQuery,
    page: &PageRequest,
) -> Result<Page<HistoryEntryView>> {
    let op = OperationId::HistoryList;
    run.read(op, |tx, _| {
        let (rows, next) = paged(
            tx,
            op,
            page,
            date_key_only,
            |tx, after, limit| {
                stored_client(tx, query.client)?;
                tx.list_history(query, after, limit)
            },
            |entry| Keyset {
                key: entry.occurred_on.to_string(),
                id: entry.id.0,
            },
        )?;
        let epoch = tx.epoch()?;
        let rows = rows
            .into_iter()
            .map(|entry| history_view(entry, epoch))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn create_history_entry<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewHistoryEntry,
    key: Option<&IdempotencyKey>,
) -> Result<HistoryEntryView> {
    run.write_keyed(
        OperationId::HistoryCreate,
        &request.fields(),
        key,
        request,
        |tx, ctx| insert_history_entry(tx, ctx, request),
        |tx, ids| {
            let stored = stored_history_entry(tx, HistoryEntryId(first(ids)?))?;
            history_view(stored, tx.epoch()?)
        },
    )
}

pub fn update_history_entry<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: HistoryEntryId,
    revision: i64,
    patch: &HistoryPatch,
) -> Result<HistoryEntryView> {
    run.write(OperationId::HistoryUpdate, &patch.fields(), |tx, ctx| {
        let mut entry = stored_history_entry(tx, id)?;
        require_revision(tx, entry.revision, revision)?;
        if let Some(text) = &patch.text {
            require_text(FieldId::HistoryText, BLOCK_CHARS, text)?;
            entry.text.clone_from(text);
        }
        if let Some(done) = patch.done {
            require_follow_up(&entry.kind, FieldId::HistoryDone)?;
            entry.done_at = done.then(|| entry.done_at.unwrap_or(ctx.now));
        }
        if let Patch::Set(_) = patch.due_on {
            require_follow_up(&entry.kind, FieldId::HistoryDueOn)?;
        }
        let redated = patch.occurred_on.is_some() || !patch.due_on.is_keep();
        entry.occurred_on = patch.occurred_on.unwrap_or(entry.occurred_on);
        apply(&patch.due_on, &mut entry.due_on);
        if redated {
            check_date_order(entry.occurred_on, entry.due_on)?;
        }
        entry.revision = next(entry.revision)?;
        tx.update_history_entry(&entry)?;
        history_view(entry, tx.epoch()?)
    })
}

impl Audited for ClientView {
    fn subject(&self) -> AuditSubject {
        subject(RecordKind::Client, self.id.0)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

impl Audited for ContactView {
    fn subject(&self) -> AuditSubject {
        subject(RecordKind::Contact, self.id.0)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

impl Audited for HistoryEntryView {
    fn subject(&self) -> AuditSubject {
        subject(RecordKind::HistoryEntry, self.id.0)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

fn subject(kind: RecordKind, id: RecordId) -> AuditSubject {
    AuditSubject {
        kind: kind.code(),
        id,
    }
}

fn insert_client(
    tx: &mut (impl CrmTx + BusinessTx + SettingsTx),
    ctx: &Ctx,
    request: &NewClient,
) -> Result<ClientView> {
    require_line(FieldId::ClientName, &request.name)?;
    let currency = match &request.currency {
        Some(currency) => currency.clone(),
        None => tx.business_settings()?.default_currency,
    };
    let mut client = StoredClient {
        id: ClientId(ctx.ids.next_id()),
        code: tx.allocate_code(CodeSeries::Client, ctx.now, ctx.actor)?,
        kind: request.kind.code().to_owned(),
        name: request.name.clone(),
        company: request.company.clone(),
        salutation: request.salutation.clone(),
        address: request.address.clone(),
        country: request.country.clone(),
        website: request.website.clone(),
        application_info: request.application_info.clone(),
        vat_id: request.vat_id.clone(),
        tax_code: request.tax_code.clone(),
        notes: request.notes.clone(),
        locale: request.locale.map(|locale| locale_code(locale).to_owned()),
        currency: CurrencyTable::builtin()
            .get(&currency)?
            .code()
            .as_str()
            .to_owned(),
        minimum_fee_minor: None,
        minimum_fee_scope: None,
        invoice_threshold_minor: None,
        invoice_period: request
            .invoice_period
            .map(|period| period.code().to_owned()),
        payment_terms_days: request.payment_terms_days,
        pm_contact: None,
        converted_at: None,
        archived_at: None,
        created_at: ctx.now,
        revision: 0,
    };
    check_details(&client)?;
    if let Some(fee) = &request.minimum_fee {
        set_minimum_fee(&mut client, fee)?;
    }
    if let Some(amount) = &request.invoice_threshold {
        let field = FieldId::ClientInvoiceThreshold;
        client.invoice_threshold_minor = Some(minor(field, &client.currency, amount)?);
    }
    check_categories(&request.categories)?;
    tx.insert_client(&client)?;
    tx.replace_categories(client.id, &request.categories)?;
    let owner = ChannelOwner {
        client: client.id,
        contact: None,
    };
    let (emails, phones) = (FieldId::ClientEmails, FieldId::ClientPhones);
    replace_channels(tx, ctx, owner, ChannelKind::Email, emails, &request.emails)?;
    replace_channels(tx, ctx, owner, ChannelKind::Phone, phones, &request.phones)?;
    client_view(tx, client)
}

fn insert_contact(
    tx: &mut (impl CrmTx + BusinessTx + ReferenceTx),
    ctx: &Ctx,
    request: &NewContact,
) -> Result<ContactView> {
    tx.party(request.client)?.ok_or(BackendError::NotFound)?;
    require_line(FieldId::ContactName, &request.name)?;
    check_optional(FieldId::ContactSalutation, LINE_CHARS, &request.salutation)?;
    check_optional(FieldId::ContactRole, LINE_CHARS, &request.role)?;
    check_optional(FieldId::ContactNotes, BLOCK_CHARS, &request.notes)?;
    let contact = StoredContact {
        id: ContactId(ctx.ids.next_id()),
        client: request.client,
        salutation: request.salutation.clone(),
        name: request.name.clone(),
        role: request.role.clone(),
        notes: request.notes.clone(),
        archived_at: None,
        created_at: ctx.now,
        revision: 0,
    };
    tx.insert_contact(&contact)?;
    let owner = ChannelOwner {
        client: contact.client,
        contact: Some(contact.id),
    };
    let (emails, phones) = (FieldId::ContactEmails, FieldId::ContactPhones);
    replace_channels(tx, ctx, owner, ChannelKind::Email, emails, &request.emails)?;
    replace_channels(tx, ctx, owner, ChannelKind::Phone, phones, &request.phones)?;
    contact_view(tx, contact)
}

fn insert_history_entry(
    tx: &mut (impl CrmTx + BusinessTx + ReferenceTx),
    ctx: &Ctx,
    request: &NewHistoryEntry,
) -> Result<HistoryEntryView> {
    tx.party(request.client)?.ok_or(BackendError::NotFound)?;
    require_text(FieldId::HistoryText, BLOCK_CHARS, &request.text)?;
    if request.due_on.is_some() {
        require_follow_up(request.kind.code(), FieldId::HistoryDueOn)?;
    }
    check_date_order(request.occurred_on, request.due_on)?;
    let entry = StoredHistoryEntry {
        id: HistoryEntryId(ctx.ids.next_id()),
        client: request.client,
        kind: request.kind.code().to_owned(),
        occurred_on: request.occurred_on,
        text: request.text.clone(),
        due_on: request.due_on,
        done_at: None,
        created_at: ctx.now,
        revision: 0,
    };
    tx.insert_history_entry(&entry)?;
    history_view(entry, tx.epoch()?)
}

fn stored_client(tx: &mut impl CrmTx, id: ClientId) -> Result<StoredClient> {
    tx.client(id)?.ok_or(BackendError::NotFound)
}

fn stored_contact(tx: &mut impl CrmTx, id: ContactId) -> Result<StoredContact> {
    tx.contact(id)?.ok_or(BackendError::NotFound)
}

fn stored_history_entry(tx: &mut impl CrmTx, id: HistoryEntryId) -> Result<StoredHistoryEntry> {
    tx.history_entry(id)?.ok_or(BackendError::NotFound)
}

/// The client, if the caller read it at its current revision.
fn current_client(
    tx: &mut (impl CrmTx + BusinessTx),
    id: ClientId,
    revision: i64,
) -> Result<StoredClient> {
    let client = stored_client(tx, id)?;
    require_revision(tx, client.revision, revision)?;
    Ok(client)
}

fn current_contact(
    tx: &mut (impl CrmTx + BusinessTx),
    id: ContactId,
    revision: i64,
) -> Result<StoredContact> {
    let contact = stored_contact(tx, id)?;
    require_revision(tx, contact.revision, revision)?;
    Ok(contact)
}

fn require_revision(tx: &mut impl BusinessTx, stored: i64, expected: i64) -> Result<()> {
    if expose(tx.epoch()?, stored)? == expected {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

fn next(revision: i64) -> Result<i64> {
    wl_domain::checked_increment(revision).ok_or(BackendError::InvalidValue)
}

fn save_client(tx: &mut (impl CrmTx + BusinessTx), mut client: StoredClient) -> Result<ClientView> {
    client.revision = next(client.revision)?;
    tx.update_client(&client)?;
    client_view(tx, client)
}

fn save_contact(
    tx: &mut (impl CrmTx + BusinessTx),
    mut contact: StoredContact,
) -> Result<ContactView> {
    contact.revision = next(contact.revision)?;
    tx.update_contact(&contact)?;
    contact_view(tx, contact)
}

/// The id a keyed request created.
fn first(ids: &[RecordId]) -> Result<RecordId> {
    ids.first().copied().ok_or(BackendError::Storage)
}

/// The row key of a list ordered by date, which always fits its cursor.
fn date_key_only<X>(_: &mut X, _: RecordId) -> Result<Option<String>> {
    Ok(None)
}

/// One page of `list`, which is asked for one row more to learn whether
/// another page follows.
fn paged<X, T>(
    tx: &mut X,
    op: OperationId,
    page: &PageRequest,
    row_key: impl FnOnce(&mut X, RecordId) -> Result<Option<String>>,
    list: impl FnOnce(&mut X, Option<&Keyset>, u16) -> Result<Vec<T>>,
    keyset: impl Fn(&T) -> Keyset,
) -> Result<(Vec<T>, Option<wl_backend_api::Cursor>)> {
    let limit = page.limit()?;
    let after = page
        .cursor
        .as_ref()
        .map(|cursor| decode_row_cursor(op, cursor, |id| row_key(tx, id)))
        .transpose()?;
    let mut rows = list(tx, after.as_ref(), limit + 1)?;
    let more = rows.len() > usize::from(limit);
    rows.truncate(usize::from(limit));
    let next = rows
        .last()
        .filter(|_| more)
        .map(|last| encode_row_cursor(op, &keyset(last)))
        .transpose()?;
    Ok((rows, next))
}

fn client_view(tx: &mut (impl CrmTx + BusinessTx), client: StoredClient) -> Result<ClientView> {
    let owner = ChannelOwner {
        client: client.id,
        contact: None,
    };
    let fee = client
        .minimum_fee_minor
        .and_then(|minor| amount(&client.currency, minor));
    Ok(ClientView {
        categories: tx.categories(client.id)?,
        emails: channels(tx, owner, ChannelKind::Email)?,
        phones: channels(tx, owner, ChannelKind::Phone)?,
        revision: expose(tx.epoch()?, client.revision)?,
        minimum_fee: fee
            .zip(client.minimum_fee_scope.as_deref())
            .map(|(amount, scope)| MinimumFee {
                amount,
                scope: coded::<MinimumFeeScope>(scope),
            }),
        invoice_threshold: client
            .invoice_threshold_minor
            .and_then(|minor| amount(&client.currency, minor)),
        id: client.id,
        code: client.code.as_str().to_owned(),
        kind: coded(&client.kind),
        name: client.name,
        company: client.company,
        salutation: client.salutation,
        address: client.address,
        country: client.country,
        website: client.website,
        application_info: client.application_info,
        vat_id: client.vat_id,
        tax_code: client.tax_code,
        notes: client.notes,
        locale: client.locale.map(coded_locale),
        currency: client.currency,
        invoice_period: client.invoice_period.as_deref().map(coded::<InvoicePeriod>),
        payment_terms_days: client.payment_terms_days,
        pm_contact: client.pm_contact,
        converted_at: client.converted_at,
        archived_at: client.archived_at,
        created_at: client.created_at,
    })
}

fn client_row(client: StoredClient, epoch: u32) -> Result<ClientRow> {
    Ok(ClientRow {
        id: client.id,
        code: client.code.as_str().to_owned(),
        kind: coded(&client.kind),
        name: client.name,
        company: client.company,
        country: client.country,
        archived: client.archived_at.is_some(),
        revision: expose(epoch, client.revision)?,
    })
}

fn contact_view(tx: &mut (impl CrmTx + BusinessTx), contact: StoredContact) -> Result<ContactView> {
    let owner = ChannelOwner {
        client: contact.client,
        contact: Some(contact.id),
    };
    Ok(ContactView {
        emails: channels(tx, owner, ChannelKind::Email)?,
        phones: channels(tx, owner, ChannelKind::Phone)?,
        revision: expose(tx.epoch()?, contact.revision)?,
        id: contact.id,
        client: contact.client,
        salutation: contact.salutation,
        name: contact.name,
        role: contact.role,
        notes: contact.notes,
        archived_at: contact.archived_at,
    })
}

fn history_view(entry: StoredHistoryEntry, epoch: u32) -> Result<HistoryEntryView> {
    Ok(HistoryEntryView {
        id: entry.id,
        client: entry.client,
        kind: coded(&entry.kind),
        occurred_on: entry.occurred_on,
        text: entry.text,
        due_on: entry.due_on,
        done_at: entry.done_at,
        revision: expose(epoch, entry.revision)?,
    })
}

fn channels(
    tx: &mut impl CrmTx,
    owner: ChannelOwner,
    kind: ChannelKind,
) -> Result<Vec<ChannelInput>> {
    let stored = tx.channels(owner, kind)?;
    Ok(stored
        .into_iter()
        .map(|channel| ChannelInput {
            value: channel.value,
            label: channel.label,
            primary: channel.primary,
        })
        .collect())
}

/// Absent when the currency is unknown: its minor units cannot be written out.
fn amount(currency: &str, minor: i64) -> Option<Amount> {
    let currency = CurrencyTable::builtin().get(currency).ok()?;
    Some(Amount {
        currency: currency.code().as_str().to_owned(),
        amount: Money::from_minor(currency, minor).to_canonical_string(),
    })
}

fn coded<T: CodeSet>(code: &str) -> Coded<T> {
    let value = T::parse_code(code);
    Coded {
        needs_review: value.is_none(),
        value,
        code: code.to_owned(),
    }
}

/// The value of a stored code that is about to be relied on or replaced.
fn known<T: CodeSet>(code: &str) -> Result<T> {
    T::parse_code(code).ok_or(BackendError::NeedsReview)
}

fn locale_code(locale: Locale) -> &'static str {
    match locale {
        Locale::It => "it",
        Locale::En => "en",
    }
}

fn parse_locale(code: &str) -> Option<Locale> {
    [Locale::It, Locale::En]
        .into_iter()
        .find(|locale| locale_code(*locale) == code)
}

fn coded_locale(code: String) -> Coded<Locale> {
    let value = parse_locale(&code);
    Coded {
        needs_review: value.is_none(),
        value,
        code,
    }
}

fn apply<T: Clone>(change: &Patch<T>, target: &mut Option<T>) {
    match change {
        Patch::Keep => {}
        Patch::Clear => *target = None,
        Patch::Set(value) => *target = Some(value.clone()),
    }
}

fn apply_text(
    field: FieldId,
    limit: usize,
    change: &Patch<String>,
    target: &mut Option<String>,
) -> Result<()> {
    if let Patch::Set(text) = change {
        check_text(field, limit, text)?;
    }
    apply(change, target);
    Ok(())
}

/// Everything of a client that is neither money nor another record.
fn apply_details(client: &mut StoredClient, patch: &ClientPatch) -> Result<()> {
    if let Some(name) = &patch.name {
        client.name.clone_from(name);
    }
    apply(&patch.company, &mut client.company);
    apply(&patch.salutation, &mut client.salutation);
    apply(&patch.address, &mut client.address);
    apply(&patch.country, &mut client.country);
    apply(&patch.website, &mut client.website);
    apply(&patch.application_info, &mut client.application_info);
    apply(&patch.vat_id, &mut client.vat_id);
    apply(&patch.tax_code, &mut client.tax_code);
    apply(&patch.notes, &mut client.notes);
    apply(&patch.payment_terms_days, &mut client.payment_terms_days);
    if !patch.locale.is_keep() {
        if let Some(stored) = &client.locale {
            parse_locale(stored).ok_or(BackendError::NeedsReview)?;
        }
        match patch.locale {
            Patch::Set(locale) => client.locale = Some(locale_code(locale).to_owned()),
            _ => client.locale = None,
        }
    }
    check_details(client)
}

fn check_details(client: &StoredClient) -> Result<()> {
    require_line(FieldId::ClientName, &client.name)?;
    let texts = [
        (FieldId::ClientCompany, LINE_CHARS, &client.company),
        (FieldId::ClientSalutation, LINE_CHARS, &client.salutation),
        (FieldId::ClientAddress, BLOCK_CHARS, &client.address),
        (FieldId::ClientWebsite, LINE_CHARS, &client.website),
        (
            FieldId::ClientApplicationInfo,
            BLOCK_CHARS,
            &client.application_info,
        ),
        (FieldId::ClientVatId, LINE_CHARS, &client.vat_id),
        (FieldId::ClientTaxCode, LINE_CHARS, &client.tax_code),
        (FieldId::ClientNotes, BLOCK_CHARS, &client.notes),
    ];
    for (field, limit, text) in texts {
        check_optional(field, limit, text)?;
    }
    let alpha2 = |code: &str| code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase());
    if client.country.as_deref().is_some_and(|code| !alpha2(code)) {
        return Err(invalid(FieldId::ClientCountry, FieldReason::Malformed));
    }
    if client
        .payment_terms_days
        .is_some_and(|days| days > MAX_PAYMENT_TERMS_DAYS)
    {
        return Err(invalid(
            FieldId::ClientPaymentTerms,
            FieldReason::OutOfRange,
        ));
    }
    Ok(())
}

/// A change of currency leaves no amount behind in the old one.
fn apply_money(client: &mut StoredClient, patch: &ClientPatch) -> Result<()> {
    if let Some(currency) = &patch.currency {
        stored_currency(&client.currency)?;
        let currency = CurrencyTable::builtin().get(currency)?;
        let changed = client.currency != currency.code().as_str();
        let left_behind = (client.minimum_fee_minor.is_some() && patch.minimum_fee.is_keep())
            || (client.invoice_threshold_minor.is_some() && patch.invoice_threshold.is_keep());
        if changed && left_behind {
            return Err(BackendError::Rule(
                RuleViolation::FinancialRestatementRequired,
            ));
        }
        client.currency = currency.code().as_str().to_owned();
    }
    if !patch.minimum_fee.is_keep() {
        if let Some(scope) = &client.minimum_fee_scope {
            known::<MinimumFeeScope>(scope)?;
        }
        match &patch.minimum_fee {
            Patch::Set(fee) => set_minimum_fee(client, fee)?,
            _ => (client.minimum_fee_minor, client.minimum_fee_scope) = (None, None),
        }
    }
    match &patch.invoice_threshold {
        Patch::Keep => {}
        Patch::Clear => client.invoice_threshold_minor = None,
        Patch::Set(amount) => {
            let field = FieldId::ClientInvoiceThreshold;
            client.invoice_threshold_minor = Some(minor(field, &client.currency, amount)?);
        }
    }
    if !patch.invoice_period.is_keep() {
        if let Some(period) = &client.invoice_period {
            known::<InvoicePeriod>(period)?;
        }
        client.invoice_period = match patch.invoice_period {
            Patch::Set(period) => Some(period.code().to_owned()),
            _ => None,
        };
    }
    Ok(())
}

fn stored_currency(code: &str) -> Result<Currency> {
    CurrencyTable::builtin()
        .get(code)
        .map_err(|_| BackendError::NeedsReview)
}

fn set_minimum_fee(client: &mut StoredClient, fee: &MinimumFee) -> Result<()> {
    let field = FieldId::ClientMinimumFee;
    client.minimum_fee_minor = Some(minor(field, &client.currency, &fee.amount)?);
    client.minimum_fee_scope = Some(fee.scope.code().to_owned());
    Ok(())
}

/// The minor units of a non-negative amount in the client's `currency`.
fn minor(field: FieldId, currency: &str, amount: &Amount) -> Result<i64> {
    let currency = stored_currency(currency)?;
    if amount.currency != currency.code().as_str() {
        return Err(BackendError::CurrencyMismatch);
    }
    let money = ExactDecimal::normalize(&amount.amount)
        .and_then(|text| Money::parse(currency, &text))
        .map_err(|error| match error {
            DomainError::ExcessScale => invalid(field, FieldReason::ExcessScale),
            DomainError::Overflow => BackendError::ArithmeticOverflow,
            _ => invalid(field, FieldReason::Malformed),
        })?;
    if money.minor() < 0 {
        return Err(invalid(field, FieldReason::OutOfRange));
    }
    Ok(money.minor())
}

fn apply_pm_contact(
    tx: &mut impl ReferenceTx,
    client: &mut StoredClient,
    change: &Patch<ContactId>,
) -> Result<()> {
    if let Patch::Set(contact) = change {
        let (owner, archived) = tx.contact_owner(*contact)?.ok_or(BackendError::NotFound)?;
        if owner != client.id {
            return Err(BackendError::Rule(RuleViolation::ClientMismatch));
        }
        if archived {
            return Err(BackendError::Rule(RuleViolation::ArchivedReference));
        }
    }
    apply(change, &mut client.pm_contact);
    Ok(())
}

fn check_categories(categories: &[String]) -> Result<()> {
    let field = FieldId::ClientCategories;
    for (index, category) in categories.iter().enumerate() {
        require_line(field, category)?;
        if categories[..index].contains(category) {
            return Err(invalid(field, FieldReason::Duplicate));
        }
    }
    Ok(())
}

/// Checks a whole list of one owner and writes it in the order given.
fn replace_channels(
    tx: &mut impl CrmTx,
    ctx: &Ctx,
    owner: ChannelOwner,
    kind: ChannelKind,
    field: FieldId,
    list: &[ChannelInput],
) -> Result<()> {
    for channel in list {
        check_channel(kind, field, &channel.value)?;
        check_optional(field, LINE_CHARS, &channel.label)?;
    }
    let primaries = list.iter().filter(|channel| channel.primary).count();
    if !list.is_empty() && primaries != 1 {
        return Err(BackendError::Rule(RuleViolation::PrimaryChannelRequired));
    }
    let stored: Vec<_> = (0..)
        .zip(list)
        .map(|(position, channel)| StoredChannel {
            id: ctx.ids.next_id(),
            value: channel.value.clone(),
            label: channel.label.clone(),
            primary: channel.primary,
            position,
        })
        .collect();
    tx.replace_channels(owner, kind, &stored)
}

fn check_channel(kind: ChannelKind, field: FieldId, value: &str) -> Result<()> {
    let (limit, well_formed) = match kind {
        ChannelKind::Email => (EMAIL_CHARS, value.matches('@').count() == 1),
        ChannelKind::Phone => (
            PHONE_CHARS,
            value
                .chars()
                .all(|c| c.is_ascii_digit() || PHONE_SYMBOLS.contains(c)),
        ),
    };
    require_text(field, limit, value)?;
    if well_formed {
        Ok(())
    } else {
        Err(invalid(field, FieldReason::Malformed))
    }
}

fn require_follow_up(kind: &str, field: FieldId) -> Result<()> {
    match known::<HistoryKind>(kind)? {
        HistoryKind::FollowUp => Ok(()),
        HistoryKind::Note => Err(invalid(field, FieldReason::Malformed)),
    }
}

fn check_date_order(occurred_on: CivilDate, due_on: Option<CivilDate>) -> Result<()> {
    if due_on.is_some_and(|due| due < occurred_on) {
        return Err(invalid(FieldId::HistoryDueOn, FieldReason::DateOrder));
    }
    Ok(())
}

fn require_transition(allowed: bool) -> Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    }
}

/// Text is stored verbatim; only its length in characters and NUL are checked.
fn check_text(field: FieldId, limit: usize, text: &str) -> Result<()> {
    if text.contains('\0') {
        return Err(invalid(field, FieldReason::Malformed));
    }
    if text.chars().count() > limit {
        return Err(invalid(field, FieldReason::TooLong));
    }
    Ok(())
}

fn check_optional(field: FieldId, limit: usize, text: &Option<String>) -> Result<()> {
    text.as_deref()
        .map_or(Ok(()), |text| check_text(field, limit, text))
}

fn require_text(field: FieldId, limit: usize, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(invalid(field, FieldReason::Required));
    }
    check_text(field, limit, text)
}

fn require_line(field: FieldId, text: &str) -> Result<()> {
    require_text(field, LINE_CHARS, text)
}

fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}
