//! Invoices: drafts, their calculation, issue, void and correction. Every
//! figure comes from `wl_domain::finance`.

use wl_backend_api::snapshot::{Decimal, Fx, Issuer};
use wl_backend_api::{
    BackendError, CalculateInvoice, ClientId, ClientSnapshot, ComponentInput, ComponentValue,
    Consequence, ConsequenceCode, DiscardedDraft, DocumentKind, DocumentStatus, DocumentTarget,
    ExchangeRateId, Execution, FieldId, FieldReason, Fields, FinancialPreview, IdempotencyKey,
    InvoiceDetail, InvoiceDraftPatch, InvoiceId, InvoiceLineId, InvoiceQuery, InvoiceRow,
    InvoiceTotalsView, IssueDocumentOptions, IssueInvoice, IssuePreview, IssueWarning, JobId,
    Language, LegacyInvoiceId, NewInvoiceDraft, OperationId, Outcome, Page, PageRequest, Patch,
    PlannedRecord, ProvisionalNumber, RecordKind, RecordRef, Result, RuleViolation, VoidDocument,
    VoidPreview,
};
use wl_domain::finance::codes::{ComponentKind, RateDirection};
use wl_domain::finance::{FinanceError, Percent, RateSnapshot, base_amount};
use wl_domain::{
    CivilDate, CodeSet, Currency, DomainError, Money, PriceSource, RecordId, UtcTimestamp,
};

use crate::documents::RecordKey;
use crate::documents::facts::{self, InvoiceParts, Printed, SnapshotCodec};
use crate::documents::issuance::{self, Issuable, IssuancePorts, IssueTemplates, WorkingCopies};
use crate::query::{ListAfter, Listed, Listing, list_page};
use crate::revision::expose;
use crate::runner::{Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, CodeSeries, CreditTx, CrmTx,
    Fingerprinter, InvoiceTx, IssueStamp, LedgerTx, LegacyFinanceTx, NumberingTx, ProfileLock,
    RateTx, SettingsTx, StoredClientFacts, StoredComponent, StoredInvoice, StoredInvoiceLine,
    StoredJob, StoredJobBilling, StoredJobPricing, StoredPosting, StoredRateSnapshot, StoredVoid,
    VoidStamp, WorkTx,
};

use super::ListedInvoice;
use super::eligibility::{exclusion, refusal};
use super::legacy;
use super::numbering;
use super::rates;
use super::views::{
    CALC_POLICY, Changed, Priced, base_currency, calculated_totals, check_notes, check_reason,
    created_position, currency, every, invalid, invoice_detail, invoice_ref, invoice_row, legs,
    minor, posted_base, posted_number, price_draft, replayed, snapshot_view, status, subject,
};

const MAX_JOBS: usize = 500;
const MAX_COMPONENTS: usize = 20;
const LABEL_CHARS: usize = 120;
/// The payment terms of a client that has none (FR-06).
pub(crate) const DEFAULT_TERMS_DAYS: u16 = 30;

pub fn list<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &InvoiceQuery,
    page: &PageRequest,
) -> Result<Page<InvoiceRow>> {
    if query
        .date
        .is_some_and(|range| range.from.zip(range.to).is_some_and(|(from, to)| from > to))
    {
        return Err(BackendError::InvalidValue);
    }
    run.read(OperationId::InvoiceList, |tx, ctx| {
        let mut found = list_page(run.fingerprinter(), query, page, |after, limit| {
            listed_rows(tx, ctx, query, after, limit)
        })?;
        // Whether an invoice is overdue is read from its balance after the store
        // has counted, so the count of an overdue-only list is not the store's.
        if query.overdue_only {
            found.total = None;
        }
        Ok(found)
    })
}

/// Up to `limit` rows of the sorted list after `after`, read from the schema
/// each invoice belongs to. An overdue-only list reads on until the page is
/// full or the list ends, because only the row knows whether it is overdue.
fn listed_rows(
    tx: &mut (impl BusinessTx + CrmTx + InvoiceTx + CreditTx + LedgerTx + LegacyFinanceTx + WorkTx),
    ctx: &Ctx,
    query: &InvoiceQuery,
    after: Option<&ListAfter>,
    limit: u16,
) -> Result<Listing<InvoiceRow>> {
    let mut resume = after.cloned();
    let mut rows = Vec::new();
    loop {
        let found = tx.list_invoices_sorted(query, resume.as_ref(), limit)?;
        let exhausted = found.rows.len() < usize::from(limit);
        for listed in found.rows {
            resume = Some(ListAfter {
                id: listed.id,
                position: Some(listed.position.clone()),
            });
            let row = match listed.row {
                ListedInvoice::New(id) => {
                    let invoice = tx.invoice(id)?.ok_or(BackendError::DatasetDamaged)?;
                    invoice_row(tx, ctx, invoice)?
                }
                ListedInvoice::Legacy(id) => {
                    let invoice = tx.legacy_invoice(id)?.ok_or(BackendError::DatasetDamaged)?;
                    legacy::invoice_row(tx, invoice)?
                }
            };
            if !query.overdue_only || row.overdue {
                rows.push(Listed {
                    id: listed.id,
                    row,
                    position: listed.position,
                });
            }
            if rows.len() == usize::from(limit) {
                return Ok(Listing {
                    rows,
                    total: found.total,
                });
            }
        }
        if exhausted || !query.overdue_only {
            return Ok(Listing {
                rows,
                total: found.total,
            });
        }
    }
}

/// What the draft of `request` would total, without storing it.
pub(crate) fn proposed_totals(
    tx: &mut (impl CrmTx + InvoiceTx + LegacyFinanceTx + WorkTx),
    ctx: &Ctx,
    request: &NewInvoiceDraft,
) -> Result<InvoiceTotalsView> {
    let draft = new_draft(tx, ctx, request)?;
    let priced = price_draft(tx, &draft.invoice, &draft.lines, &draft.components)?;
    calculated_totals(draft.currency, &priced)
}

/// Creates the draft of `request` inside the caller's transaction.
pub(crate) fn create_in(
    tx: &mut (impl BusinessTx + CrmTx + InvoiceTx + LegacyFinanceTx + WorkTx),
    ctx: &Ctx,
    request: &NewInvoiceDraft,
) -> Result<InvoiceId> {
    let mut draft = new_draft(tx, ctx, request)?;
    price_draft(tx, &draft.invoice, &draft.lines, &draft.components)?;
    store_draft(tx, ctx, &mut draft)?;
    Ok(draft.invoice.id)
}

pub fn get<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: InvoiceId,
) -> Result<InvoiceDetail> {
    run.read(OperationId::InvoiceGet, |tx, ctx| {
        let invoice = tx.invoice(id)?.ok_or(BackendError::NotFound)?;
        invoice_detail(tx, ctx, invoice)
    })
}

/// The totals of a draft or of a proposal, or those an invoice was issued with.
/// Writes nothing.
pub fn calculate<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &CalculateInvoice,
) -> Result<InvoiceTotalsView> {
    run.read(OperationId::InvoiceCalculate, |tx, ctx| match request {
        CalculateInvoice::Draft(id) => {
            let invoice = tx.invoice(*id)?.ok_or(BackendError::NotFound)?;
            // Unlike a plain read, a calculation refuses what cannot be saved.
            if status(&invoice.status)? == DocumentStatus::Draft {
                let lines = tx.invoice_lines(invoice.id)?;
                let entered = tx.components(DocumentTarget::Invoice(invoice.id))?;
                price_draft(tx, &invoice, &lines, &entered)?;
            }
            Ok(invoice_detail(tx, ctx, invoice)?.totals)
        }
        CalculateInvoice::Proposed {
            client,
            currency,
            jobs,
            components,
        } => {
            let proposal = NewInvoiceDraft {
                client: *client,
                currency: currency.clone(),
                jobs: jobs.clone(),
                components: components.clone(),
                notes: None,
                due_on: None,
            };
            proposed_totals(tx, ctx, &proposal)
        }
    })
}

/// Reserves the jobs for a new draft. No number is taken.
pub fn create_draft<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewInvoiceDraft,
    key: Option<&IdempotencyKey>,
) -> Result<InvoiceDetail> {
    let changed = run.write_keyed(
        OperationId::InvoiceCreateDraft,
        &request.fields(),
        key,
        request,
        |tx, ctx| {
            let mut draft = new_draft(tx, ctx, request)?;
            // Refuses what the draft view could not show.
            price_draft(tx, &draft.invoice, &draft.lines, &draft.components)?;
            store_draft(tx, ctx, &mut draft)?;
            let mut changed = changed_detail(tx, ctx, draft.invoice.id)?;
            changed.affected = job_subjects(&request.jobs);
            Ok(changed)
        },
        |_, ids| replayed(RecordKind::Invoice, ids),
    )?;
    view_or_read(run, changed)
}

pub fn update_draft<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: InvoiceId,
    rev: i64,
    patch: &InvoiceDraftPatch,
) -> Result<InvoiceDetail> {
    let changed = run.write(
        OperationId::InvoiceUpdateDraft,
        &patch.fields(),
        |tx, ctx| {
            let mut invoice = draft_at(tx, id, rev)?;
            let currency = currency(&invoice.currency)?;
            let mut lines = tx.invoice_lines(id)?;
            for job in &patch.remove_jobs {
                let at = lines
                    .iter()
                    .position(|line| line.job == *job)
                    .ok_or(BackendError::NotFound)?;
                lines.remove(at);
            }
            check_job_count(lines.len() + patch.add_jobs.len())?;
            let mut added = Vec::with_capacity(patch.add_jobs.len());
            for job in &patch.add_jobs {
                if lines.iter().any(|line| line.job == *job) {
                    return Err(invalid(FieldId::InvoiceJobs, FieldReason::Duplicate));
                }
                let job = billable(tx, *job, invoice.client, &invoice.currency)?;
                let line = draft_line(ctx, currency, id, &job)?;
                added.push((job.id, line.id));
                lines.push(line);
            }
            for (position, line) in (1..).zip(&mut lines) {
                line.position = position;
            }
            let owner = DocumentTarget::Invoice(id);
            let components = match &patch.components {
                Some(entered) => entered_components(ctx, owner, currency, entered)?,
                None => tx.components(owner)?,
            };
            apply(&mut invoice.notes, &patch.notes);
            apply(&mut invoice.due_on, &patch.due_on);
            check_notes(FieldId::InvoiceNotes, invoice.notes.as_deref())?;
            price_draft(tx, &invoice, &lines, &components)?;
            tx.replace_draft_lines(id, &lines)?;
            tx.replace_components(owner, &components)?;
            reserve(tx, ctx, id, &added)?;
            tx.update_draft_header(&invoice)?;
            bump(tx, &invoice)?;
            let mut changed = changed_detail(tx, ctx, id)?;
            changed.affected = job_subjects(patch.add_jobs.iter().chain(&patch.remove_jobs));
            Ok(changed)
        },
    )?;
    view_or_read(run, changed)
}

/// Removes a draft and releases its jobs. No number was taken.
pub fn discard_draft<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: InvoiceId,
    rev: i64,
) -> Result<DiscardedDraft> {
    let changed = run.write(OperationId::InvoiceDiscardDraft, &[], |tx, _| {
        let invoice = draft_at(tx, id, rev)?;
        let lines = tx.invoice_lines(id)?;
        tx.delete_draft(id)?;
        let view = DiscardedDraft {
            id: invoice_ref(&invoice),
            released_jobs: lines.iter().map(|line| line.job).collect(),
        };
        let affected = job_subjects(&view.released_jobs);
        let mut changed = Changed::new(view, RecordKind::Invoice, id.0);
        changed.affected = affected;
        Ok(changed)
    })?;
    Ok(changed.view)
}

/// A new draft, linked to a void invoice, with those of its jobs that can still
/// be billed, priced as they are stored now.
pub fn correct<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: InvoiceId,
    rev: i64,
    key: Option<&IdempotencyKey>,
) -> Result<InvoiceDetail> {
    let changed = run.write_keyed(
        OperationId::InvoiceCorrect,
        &[],
        key,
        &(id, rev),
        |tx, ctx| {
            let original = current(tx, id, rev)?;
            if status(&original.status)? != DocumentStatus::Void {
                return Err(BackendError::Rule(RuleViolation::NotVoided));
            }
            let mut draft = correction(tx, ctx, &original)?;
            price_draft(tx, &draft.invoice, &draft.lines, &draft.components)?;
            store_draft(tx, ctx, &mut draft)?;
            let mut changed = changed_detail(tx, ctx, draft.invoice.id)?;
            changed.affected = job_subjects(draft.lines.iter().map(|line| &line.job));
            Ok(changed)
        },
        |_, ids| replayed(RecordKind::Invoice, ids),
    )?;
    view_or_read(run, changed)
}

/// Gives a draft its legal number and freezes it. The dry run shows the number
/// as provisional and writes nothing.
pub fn issue<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: InvoiceId,
    rev: i64,
    request: &IssueInvoice,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<InvoiceDetail>> {
    let outcome = run.sensitive_keyed(
        OperationId::InvoiceIssue,
        &request.fields(),
        key,
        execution,
        &(id, rev, request),
        |tx, ctx| {
            let issue = Issue::prepare(tx, id, rev, request)?;
            issue.plan(tx, ctx.now)
        },
        |tx, ctx| {
            Issue::prepare(tx, id, rev, request)?.commit(tx, ctx)?;
            changed_detail(tx, ctx, id)
        },
        |_, ids| replayed(RecordKind::Invoice, ids),
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(view_or_read(run, changed)?),
    })
}

/// Issues with the original PDF: the plan also binds the document options, and
/// the document renders with nothing held before number, facts and original
/// are committed together (AD-12).
pub fn issue_documented<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &IssuancePorts<'_, impl SnapshotCodec, impl IssueTemplates, impl WorkingCopies>,
    id: InvoiceId,
    rev: i64,
    request: &IssueInvoice,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<InvoiceDetail>> {
    let outcome = issuance::issue(
        run,
        ports,
        OperationId::InvoiceIssue,
        Documented { id, rev, request },
        &request.fields(),
        key,
        execution,
        &(id, rev, request),
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied((changed, original)) => Outcome::Applied(InvoiceDetail {
            original,
            ..view_or_read(run, changed)?
        }),
    })
}

/// The invoice side of a documented issue.
struct Documented<'a> {
    id: InvoiceId,
    rev: i64,
    request: &'a IssueInvoice,
}

impl<S: BusinessStore> Issuable<S> for Documented<'_> {
    type Done = Changed<Option<InvoiceDetail>>;

    fn record(&self) -> RecordKey {
        RecordKey {
            kind: RecordKind::Invoice,
            id: self.id.0,
        }
    }

    fn options(&self) -> &IssueDocumentOptions {
        &self.request.document
    }

    fn client(&self, tx: &mut S::Tx<'_>) -> Result<ClientId> {
        let invoice = tx.invoice(self.id)?.ok_or(BackendError::NotFound)?;
        Ok(invoice.client)
    }

    fn plan(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<PlanBody> {
        Issue::prepare(tx, self.id, self.rev, self.request)?.plan(tx, ctx.now)
    }

    fn printed(&self, tx: &mut S::Tx<'_>, language: Language, issuer: Issuer) -> Result<Printed> {
        Issue::prepare(tx, self.id, self.rev, self.request)?.printed(language, issuer)
    }

    fn commit(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<Self::Done> {
        Issue::prepare(tx, self.id, self.rev, self.request)?.commit(tx, ctx)?;
        changed_detail(tx, ctx, self.id)
    }

    fn number(&self, tx: &mut S::Tx<'_>) -> Result<String> {
        tx.invoice(self.id)?
            .and_then(|invoice| invoice.posting)
            .map(|posting| posting.number.text)
            .ok_or(BackendError::DatasetDamaged)
    }

    fn replay(&self, _: &mut S::Tx<'_>, ids: &[RecordId]) -> Result<Self::Done> {
        replayed(RecordKind::Invoice, ids)
    }
}

/// Voids an issued invoice that nothing settles, keeping it and its number and
/// releasing its jobs.
pub fn void<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: InvoiceId,
    rev: i64,
    request: &VoidDocument,
    execution: Execution,
) -> Result<Outcome<InvoiceDetail>> {
    let outcome = run.sensitive(
        OperationId::InvoiceVoid,
        &request.fields(),
        execution,
        &(id, rev, request),
        |tx, _| {
            let (invoice, posting) = voidable(tx, id, rev, request)?;
            let jobs = billed_jobs(tx, id)?;
            let currency = currency(&invoice.currency)?;
            let mut affected = vec![planned(tx, &invoice)?];
            affected.extend(planned_jobs(tx, &jobs)?);
            Ok(PlanBody {
                affected,
                consequences: vec![
                    consequence(ConsequenceCode::DocumentVoided, 1)?,
                    consequence(ConsequenceCode::JobsReleased, jobs.len())?,
                ],
                financial: Some(FinancialPreview::InvoiceVoid(VoidPreview {
                    released_jobs: jobs,
                    turnover_removed: minor(currency, posting.total_minor),
                    base_removed: super::views::amount(posted_base(&posting)?),
                })),
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let (invoice, _) = voidable(tx, id, rev, request)?;
            let jobs = billed_jobs(tx, id)?;
            let stamp = VoidStamp {
                invoice: id,
                void: StoredVoid {
                    voided_on: request.voided_on,
                    voided_at: ctx.now,
                    reason: request.reason.clone(),
                },
            };
            if !tx.mark_void(&stamp)? {
                return Err(BackendError::Conflict);
            }
            for job in &jobs {
                tx.delete_job_billing(*job)?;
            }
            bump(tx, &invoice)?;
            let mut changed = changed_detail(tx, ctx, id)?;
            changed.affected = job_subjects(&jobs);
            Ok(changed)
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(view_or_read(run, changed)?),
    })
}

/// The jobs a change reserves or releases, each audited by itself.
pub(crate) fn job_subjects<'a>(jobs: impl IntoIterator<Item = &'a JobId>) -> Vec<AuditSubject> {
    jobs.into_iter()
        .map(|job| subject(RecordKind::Job, job.0))
        .collect()
}

fn changed_detail(
    tx: &mut (
             impl BusinessTx
             + CrmTx
             + InvoiceTx
             + CreditTx
             + LedgerTx
             + RateTx
             + LegacyFinanceTx
             + WorkTx
         ),
    ctx: &Ctx,
    id: InvoiceId,
) -> Result<Changed<Option<InvoiceDetail>>> {
    let invoice = tx.invoice(id)?.ok_or(BackendError::DatasetDamaged)?;
    let detail = invoice_detail(tx, ctx, invoice)?;
    Ok(Changed::new(Some(detail), RecordKind::Invoice, id.0))
}

/// The view of a change, read now for a repeated request (which is told no
/// date, so its balance is read like any other).
fn view_or_read<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    changed: Changed<Option<InvoiceDetail>>,
) -> Result<InvoiceDetail> {
    match changed.view {
        Some(view) => Ok(view),
        None => get(run, InvoiceId(changed.subject.id)),
    }
}

fn planned(tx: &mut impl BusinessTx, invoice: &StoredInvoice) -> Result<PlannedRecord> {
    Ok(PlannedRecord {
        kind: RecordKind::Invoice,
        id: invoice.id.0,
        code: Some(invoice.code.as_str().to_owned()),
        revision: expose(tx.epoch()?, invoice.revision)?,
    })
}

fn planned_jobs(tx: &mut (impl BusinessTx + WorkTx), jobs: &[JobId]) -> Result<Vec<PlannedRecord>> {
    let epoch = tx.epoch()?;
    jobs.iter()
        .map(|id| {
            let job = tx.job(*id)?.ok_or(BackendError::DatasetDamaged)?;
            Ok(PlannedRecord {
                kind: RecordKind::Job,
                id: id.0,
                code: Some(job.code.as_str().to_owned()),
                revision: expose(epoch, job.revision)?,
            })
        })
        .collect()
}

pub(crate) fn consequence(code: ConsequenceCode, count: usize) -> Result<Consequence> {
    Ok(Consequence {
        code,
        count: u32::try_from(count).map_err(|_| BackendError::InvalidValue)?,
    })
}

/// The invoice named by a write, at the revision its caller read.
fn current(
    tx: &mut (impl BusinessTx + InvoiceTx + LegacyFinanceTx),
    id: InvoiceId,
    rev: i64,
) -> Result<StoredInvoice> {
    let Some(invoice) = tx.invoice(id)? else {
        return Err(missing(tx, id)?);
    };
    if expose(tx.epoch()?, invoice.revision)? != rev {
        return Err(BackendError::Conflict);
    }
    Ok(invoice)
}

/// Why a write found no invoice: a schema-3 one is never written (FR-50).
pub(crate) fn missing(tx: &mut impl LegacyFinanceTx, id: InvoiceId) -> Result<BackendError> {
    Ok(match tx.legacy_invoice(LegacyInvoiceId(id.0))? {
        Some(_) => BackendError::Rule(RuleViolation::LegacyReadOnly),
        None => BackendError::NotFound,
    })
}

fn draft_at(
    tx: &mut (impl BusinessTx + InvoiceTx + LegacyFinanceTx),
    id: InvoiceId,
    rev: i64,
) -> Result<StoredInvoice> {
    let invoice = current(tx, id, rev)?;
    if status(&invoice.status)? != DocumentStatus::Draft {
        return Err(BackendError::Rule(RuleViolation::NotADraft));
    }
    Ok(invoice)
}

fn bump(tx: &mut impl InvoiceTx, invoice: &StoredInvoice) -> Result<()> {
    if tx.bump_invoice(invoice.id, invoice.revision)? {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

fn apply<T: Clone>(stored: &mut Option<T>, patch: &Patch<T>) {
    match patch {
        Patch::Keep => {}
        Patch::Clear => *stored = None,
        Patch::Set(value) => *stored = Some(value.clone()),
    }
}

/// A draft invoice not yet stored.
struct Draft {
    invoice: StoredInvoice,
    currency: Currency,
    lines: Vec<StoredInvoiceLine>,
    components: Vec<StoredComponent>,
}

fn new_draft(
    tx: &mut (impl CrmTx + InvoiceTx + LegacyFinanceTx + WorkTx),
    ctx: &Ctx,
    request: &NewInvoiceDraft,
) -> Result<Draft> {
    check_job_count(request.jobs.len())?;
    if request.jobs.is_empty() {
        return Err(invalid(FieldId::InvoiceJobs, FieldReason::Required));
    }
    check_notes(FieldId::InvoiceNotes, request.notes.as_deref())?;
    let currency = wl_domain::CurrencyTable::builtin().get(&request.currency)?;
    tx.client(request.client)?.ok_or(BackendError::NotFound)?;
    let mut invoice = blank(ctx, request.client, &request.currency)?;
    invoice.notes.clone_from(&request.notes);
    invoice.due_on = request.due_on;
    let mut lines = Vec::with_capacity(request.jobs.len());
    for (position, id) in (1..).zip(&request.jobs) {
        if lines.iter().any(|line: &StoredInvoiceLine| line.job == *id) {
            return Err(invalid(FieldId::InvoiceJobs, FieldReason::Duplicate));
        }
        let job = billable(tx, *id, request.client, &request.currency)?;
        let mut line = draft_line(ctx, currency, invoice.id, &job)?;
        line.position = position;
        lines.push(line);
    }
    let owner = DocumentTarget::Invoice(invoice.id);
    let components = entered_components(ctx, owner, currency, &request.components)?;
    Ok(Draft {
        invoice,
        currency,
        lines,
        components,
    })
}

fn correction(
    tx: &mut (impl CrmTx + InvoiceTx + LegacyFinanceTx + WorkTx),
    ctx: &Ctx,
    original: &StoredInvoice,
) -> Result<Draft> {
    let currency = currency(&original.currency)?;
    let mut invoice = blank(ctx, original.client, &original.currency)?;
    invoice.corrects = Some(original.id);
    invoice.notes.clone_from(&original.notes);
    let mut lines = Vec::new();
    for old in tx.invoice_lines(original.id)? {
        let job = tx.job(old.job)?.ok_or(BackendError::DatasetDamaged)?;
        if exclusion(tx, &job, original.client, &original.currency)?.is_none() {
            let mut line = draft_line(ctx, currency, invoice.id, &job)?;
            line.position =
                u16::try_from(lines.len() + 1).map_err(|_| BackendError::InvalidValue)?;
            lines.push(line);
        }
    }
    let components = tx
        .components(DocumentTarget::Invoice(original.id))?
        .into_iter()
        .filter(|component| component.kind != ComponentKind::MinimumFee.code())
        .zip(1..)
        .map(|(component, position)| StoredComponent {
            id: ctx.ids.next_id(),
            owner: DocumentTarget::Invoice(invoice.id),
            position,
            basis_minor: None,
            amount_minor: None,
            ..component
        })
        .collect();
    Ok(Draft {
        invoice,
        currency,
        lines,
        components,
    })
}

/// A draft row with no code yet: [`store_draft`] allocates it.
fn blank(ctx: &Ctx, client: ClientId, currency: &str) -> Result<StoredInvoice> {
    Ok(StoredInvoice {
        id: InvoiceId(ctx.ids.next_id()),
        // Never stored or shown: `store_draft` replaces it.
        code: wl_domain::HumanCode::new("IV", u64::MAX)?,
        client,
        status: DocumentStatus::Draft.code().to_owned(),
        currency: currency.to_owned(),
        corrects: None,
        notes: None,
        due_on: None,
        posting: None,
        client_facts: None,
        void: None,
        ledger_seq: 0,
        credit_seq: 0,
        created_at: ctx.now,
        revision: 0,
    })
}

fn store_draft(tx: &mut (impl BusinessTx + InvoiceTx), ctx: &Ctx, draft: &mut Draft) -> Result<()> {
    let id = draft.invoice.id;
    draft.invoice.code = tx.allocate_code(CodeSeries::Invoice, ctx.now, ctx.actor)?;
    tx.insert_invoice_draft(&draft.invoice)?;
    tx.replace_draft_lines(id, &draft.lines)?;
    tx.replace_components(DocumentTarget::Invoice(id), &draft.components)?;
    let added: Vec<_> = draft.lines.iter().map(|line| (line.job, line.id)).collect();
    reserve(tx, ctx, id, &added)
}

/// Reserves each job for its line, which is already stored.
fn reserve(
    tx: &mut impl InvoiceTx,
    ctx: &Ctx,
    invoice: InvoiceId,
    added: &[(JobId, InvoiceLineId)],
) -> Result<()> {
    for &(job, line) in added {
        tx.insert_job_billing(&StoredJobBilling {
            job,
            invoice,
            line,
            since: ctx.now,
        })?;
    }
    Ok(())
}

fn check_job_count(jobs: usize) -> Result<()> {
    if jobs > MAX_JOBS {
        return Err(invalid(FieldId::InvoiceJobs, FieldReason::OutOfRange));
    }
    Ok(())
}

/// The job, if a draft of `client` in `currency` may bill it.
fn billable(
    tx: &mut (impl InvoiceTx + LegacyFinanceTx + WorkTx),
    id: JobId,
    client: ClientId,
    currency: &str,
) -> Result<StoredJob> {
    let job = tx.job(id)?.ok_or(BackendError::NotFound)?;
    match exclusion(tx, &job, client, currency)? {
        Some(reason) => Err(refusal(reason)),
        None => Ok(job),
    }
}

/// The line that copies the stored pricing of a job, never pricing it again.
fn draft_line(
    ctx: &Ctx,
    currency: Currency,
    invoice: InvoiceId,
    job: &StoredJob,
) -> Result<StoredInvoiceLine> {
    let line = StoredInvoiceLine {
        id: InvoiceLineId(ctx.ids.next_id()),
        invoice,
        position: 0,
        job: job.id,
        job_code: job.code.as_str().to_owned(),
        description: job.name.clone(),
        pricing_mode: None,
        rate: None,
        quantity: String::new(),
        unit_kind: None,
        unit_name: None,
        price_source: String::new(),
        amount_minor: 0,
    };
    Ok(match &job.pricing {
        StoredJobPricing::Legacy {
            quantity,
            unit_price_minor,
            amount_minor,
        } => StoredInvoiceLine {
            rate: Some(Money::from_minor(currency, *unit_price_minor).to_canonical_string()),
            quantity: quantity.clone(),
            price_source: PriceSource::Legacy.code().to_owned(),
            amount_minor: *amount_minor,
            ..line
        },
        StoredJobPricing::Snapshot(pricing) => StoredInvoiceLine {
            pricing_mode: Some(pricing.mode.clone()),
            rate: pricing.rate.clone(),
            quantity: pricing.quantity.clone(),
            unit_kind: pricing.unit.as_ref().map(|unit| unit.kind.clone()),
            unit_name: pricing.unit.as_ref().map(|unit| unit.name.clone()),
            price_source: pricing.price_source.clone(),
            amount_minor: pricing.amount_minor,
            ..line
        },
    })
}

fn entered_components(
    ctx: &Ctx,
    owner: DocumentTarget,
    currency: Currency,
    entered: &[ComponentInput],
) -> Result<Vec<StoredComponent>> {
    if entered.len() > MAX_COMPONENTS {
        return Err(invalid(FieldId::InvoiceComponents, FieldReason::OutOfRange));
    }
    (1..)
        .zip(entered)
        .map(|(position, input)| entered_component(ctx, owner, currency, position, input))
        .collect()
}

fn entered_component(
    ctx: &Ctx,
    owner: DocumentTarget,
    currency: Currency,
    position: u16,
    input: &ComponentInput,
) -> Result<StoredComponent> {
    check_label(&input.label)?;
    let (percent, fixed_minor) = match &input.value {
        ComponentValue::Percent(text) => (Some(parsed_percent(text)?), None),
        ComponentValue::Fixed(text) => {
            let fixed = Money::parse(currency, text)
                .map_err(|error| refused_number(FieldId::InvoiceComponents, error))?;
            (None, Some(fixed.minor()))
        }
    };
    let kind = match input.kind {
        wl_backend_api::ComponentKind::Discount => ComponentKind::Discount,
        wl_backend_api::ComponentKind::Markup => ComponentKind::Markup,
        wl_backend_api::ComponentKind::Adjustment => ComponentKind::Adjustment,
        wl_backend_api::ComponentKind::Expense => ComponentKind::Expense,
        wl_backend_api::ComponentKind::Tax => ComponentKind::Tax,
    };
    let is_item = matches!(kind, ComponentKind::Adjustment | ComponentKind::Expense);
    Ok(StoredComponent {
        id: ctx.ids.next_id(),
        owner,
        position,
        kind: kind.code().to_owned(),
        label: input.label.clone(),
        percent,
        fixed_minor,
        taxable: input.taxable && is_item,
        basis_minor: None,
        amount_minor: None,
        source: None,
    })
}

fn check_label(label: &str) -> Result<()> {
    let reason = if label.trim().is_empty() {
        FieldReason::Required
    } else if label.chars().count() > LABEL_CHARS {
        FieldReason::TooLong
    } else {
        return Ok(());
    };
    Err(invalid(FieldId::InvoiceComponents, reason))
}

fn parsed_percent(text: &str) -> Result<String> {
    let field = FieldId::InvoiceComponents;
    Percent::parse(text)
        .map(|percent| percent.to_canonical_string())
        .map_err(|error| match error {
            FinanceError::Negative => invalid(field, FieldReason::Negative),
            FinanceError::OutOfRange => invalid(field, FieldReason::OutOfRange),
            FinanceError::Domain(error) => refused_number(field, error),
            other => other.into(),
        })
}

/// Names the field of a number that could not be read.
fn refused_number(field: FieldId, error: DomainError) -> BackendError {
    match error {
        DomainError::ExcessScale => invalid(field, FieldReason::ExcessScale),
        DomainError::NonPositiveRate => invalid(field, FieldReason::NotPositive),
        DomainError::Overflow => BackendError::ArithmeticOverflow,
        _ => invalid(field, FieldReason::Malformed),
    }
}

/// An issue as it would happen now.
struct Issue {
    invoice: StoredInvoice,
    lines: Vec<StoredInvoiceLine>,
    priced: Priced,
    currency: Currency,
    base: Currency,
    base_total: Money,
    /// The rate of a foreign currency and the catalogue row it was taken from.
    rate: Option<(RateSnapshot, Option<ExchangeRateId>)>,
    issue_on: CivilDate,
    due_on: CivilDate,
    facts: StoredClientFacts,
    number: String,
    warnings: Vec<IssueWarning>,
}

impl Issue {
    fn prepare(
        tx: &mut (
                 impl BusinessTx
                 + CrmTx
                 + InvoiceTx
                 + LegacyFinanceTx
                 + SettingsTx
                 + RateTx
                 + NumberingTx
             ),
        id: InvoiceId,
        rev: i64,
        request: &IssueInvoice,
    ) -> Result<Self> {
        let invoice = draft_at(tx, id, rev)?;
        let lines = tx.invoice_lines(id)?;
        if lines.is_empty() {
            return Err(BackendError::Rule(RuleViolation::DraftEmpty));
        }
        let entered = tx.components(DocumentTarget::Invoice(id))?;
        let priced = price_draft(tx, &invoice, &lines, &entered)?;
        if priced.figures.total.minor() == 0 {
            return Err(BackendError::Rule(RuleViolation::TotalNotPositive));
        }
        let currency = currency(&invoice.currency)?;
        let base = base_currency(tx)?;
        let rate = rates::entered(
            tx,
            FieldId::InvoiceRate,
            currency,
            base,
            request.rate.as_ref(),
        )?;
        let base_total = base_amount(
            priced.figures.total,
            base,
            rate.as_ref().map(|(snapshot, _)| snapshot),
        )?;
        let client = tx
            .client(invoice.client)?
            .ok_or(BackendError::DatasetDamaged)?;
        let terms = client.payment_terms_days.unwrap_or(DEFAULT_TERMS_DAYS);
        let due_on = match request.due_on.or(invoice.due_on) {
            Some(entered) => entered,
            None => request
                .issue_on
                .checked_add_days(i64::from(terms))
                .ok_or(BackendError::ArithmeticOverflow)?,
        };
        if due_on < request.issue_on {
            return Err(BackendError::Rule(RuleViolation::DueBeforeIssue));
        }
        let number = numbering::peek(tx, DocumentKind::Invoice, invoice.client, request.issue_on)?;
        let mut warnings = Vec::new();
        if is_backdated(tx, invoice.client, request.issue_on)? {
            warnings.push(IssueWarning::IssueDateBeforeLastNumber);
        }
        if request
            .rate
            .as_ref()
            .is_some_and(|rate| rate.rate_on > request.issue_on)
        {
            warnings.push(IssueWarning::RateDateAfterIssueDate);
        }
        Ok(Self {
            facts: StoredClientFacts {
                name: client.name,
                company: client.company,
                address: client.address,
                country: client.country,
                vat_id: client.vat_id,
                tax_code: client.tax_code,
                payment_terms_days: client.payment_terms_days.map(i64::from),
            },
            invoice,
            lines,
            priced,
            currency,
            base,
            base_total,
            rate,
            issue_on: request.issue_on,
            due_on,
            number,
            warnings,
        })
    }

    fn plan(self, tx: &mut (impl BusinessTx + WorkTx), now: UtcTimestamp) -> Result<PlanBody> {
        let jobs: Vec<_> = self.lines.iter().map(|line| line.job).collect();
        let mut affected = vec![planned(tx, &self.invoice)?];
        affected.extend(planned_jobs(tx, &jobs)?);
        let provisional = vec![ProvisionalNumber {
            document: RecordRef {
                number: None,
                ..invoice_ref(&self.invoice)
            },
            number: self.number,
        }];
        let nil = RecordId::from_bytes([0; 16]);
        let rate = self
            .rate
            .map(|rate| snapshot_view(&snapshot_row(nil, rate, now)))
            .transpose()?;
        Ok(PlanBody {
            affected,
            consequences: vec![
                consequence(ConsequenceCode::DocumentIssued, 1)?,
                consequence(ConsequenceCode::NumberAllocated, 1)?,
            ],
            financial: Some(FinancialPreview::InvoiceIssue(Box::new(IssuePreview {
                document: Default::default(),
                totals: calculated_totals(self.currency, &self.priced)?,
                base_total: super::views::amount(self.base_total),
                rate,
                issue_on: self.issue_on,
                due_on: self.due_on,
                client_snapshot: client_preview(&self.facts)?,
                warnings: self.warnings,
            }))),
            provisional,
        })
    }

    /// Everything the invoice would print, from the figures it would post.
    fn printed(self, language: Language, issuer: Issuer) -> Result<Printed> {
        let figures = &self.priced.figures;
        let currency = self.currency;
        let base_total =
            (currency != self.base).then(|| facts::money(self.base, self.base_total.minor()));
        let fx = self.rate.map(|(rate, _)| Fx {
            base_currency: rate.base().code().as_str().to_owned(),
            rate: Decimal(rate.rate().to_canonical_string()),
            rate_on: facts::date(rate.rate_on()),
        });
        facts::invoice(
            issuer,
            InvoiceParts {
                language,
                number: self.number,
                issue_on: self.issue_on,
                due_on: self.due_on,
                client: &self.facts,
                lines: &self.lines,
                figures: facts::Figures {
                    currency,
                    components: &self.priced.components,
                    net_minor: figures.net.minor(),
                    tax_total_minor: figures.tax_total.minor(),
                    total_minor: figures.total.minor(),
                    base_total,
                    fx,
                },
                notes: self.invoice.notes,
            },
        )
    }

    fn commit(
        self,
        tx: &mut (impl BusinessTx + InvoiceTx + RateTx + NumberingTx),
        ctx: &Ctx,
    ) -> Result<()> {
        let id = self.invoice.id;
        let fx_snapshot = match self.rate {
            Some(rate) => {
                let row = snapshot_row(ctx.ids.next_id(), rate, ctx.now);
                tx.insert_snapshot(&row)?;
                Some(row.id)
            }
            None => None,
        };
        let number = numbering::allocate(
            tx,
            ctx,
            DocumentKind::Invoice,
            self.invoice.client,
            self.issue_on,
            subject(RecordKind::Invoice, id.0),
        )?;
        let components: Vec<_> = self
            .priced
            .components
            .into_iter()
            .map(|component| StoredComponent {
                id: ctx.ids.next_id(),
                ..component
            })
            .collect();
        tx.replace_components(DocumentTarget::Invoice(id), &components)?;
        let figures = &self.priced.figures;
        let stamp = IssueStamp {
            invoice: id,
            due_on: self.due_on,
            posting: StoredPosting {
                number: posted_number(&number.number, number.id),
                issue_on: self.issue_on,
                issued_at: ctx.now,
                scale: self.currency.scale(),
                base_currency: self.base.code().as_str().to_owned(),
                base_scale: self.base.scale(),
                fx_snapshot,
                lines_total_minor: figures.lines_total.minor(),
                net_minor: figures.net.minor(),
                tax_basis_minor: figures.tax_basis.minor(),
                tax_total_minor: figures.tax_total.minor(),
                total_minor: figures.total.minor(),
                base_total_minor: self.base_total.minor(),
                calc_policy: CALC_POLICY.to_owned(),
            },
            client_facts: self.facts,
        };
        if !tx.mark_issued(&stamp)? {
            return Err(BackendError::Rule(RuleViolation::NotADraft));
        }
        bump(tx, &self.invoice)
    }
}

fn client_preview(facts: &StoredClientFacts) -> Result<ClientSnapshot> {
    let terms = facts
        .payment_terms_days
        .map(u32::try_from)
        .transpose()
        .map_err(|_| BackendError::DatasetDamaged)?;
    Ok(ClientSnapshot {
        name: facts.name.clone(),
        company: facts.company.clone(),
        address: facts.address.clone(),
        country: facts.country.clone(),
        vat_id: facts.vat_id.clone(),
        tax_code: facts.tax_code.clone(),
        payment_terms_days: terms,
    })
}

fn snapshot_row(
    id: RecordId,
    (rate, catalogue_rate): (RateSnapshot, Option<ExchangeRateId>),
    created_at: UtcTimestamp,
) -> StoredRateSnapshot {
    StoredRateSnapshot {
        id,
        currency: rate.currency().code().as_str().to_owned(),
        base_currency: rate.base().code().as_str().to_owned(),
        rate: rate.rate().to_canonical_string(),
        direction: RateDirection::BasePerUnit.code().to_owned(),
        rate_on: rate.rate_on(),
        source: rate.source().code().to_owned(),
        catalogue_rate,
        created_at,
    }
}

/// Whether an invoice dated later already drew on the same sequence, or stands
/// voided on it (EC-17).
fn is_backdated(
    tx: &mut (impl InvoiceTx + NumberingTx),
    client: ClientId,
    issue_on: CivilDate,
) -> Result<bool> {
    let owns = tx
        .active_sequence(DocumentKind::Invoice, Some(client))?
        .is_some();
    for posted in [DocumentStatus::Issued, DocumentStatus::Void] {
        let filter = InvoiceQuery {
            client: owns.then_some(client),
            status: Some(posted),
            ..InvoiceQuery::default()
        };
        let invoices = every(
            tx,
            |tx, after, limit| tx.list_invoices(&filter, after, limit),
            |invoice| created_position(invoice.created_at, invoice.id.0),
        )?;
        for invoice in invoices {
            let later = invoice
                .posting
                .is_some_and(|posting| posting.issue_on > issue_on);
            let shares = owns
                || tx
                    .active_sequence(DocumentKind::Invoice, Some(invoice.client))?
                    .is_none();
            if later && shares {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// An issued invoice that nothing active settles or credits.
fn voidable(
    tx: &mut (impl BusinessTx + InvoiceTx + LegacyFinanceTx + CreditTx + LedgerTx),
    id: InvoiceId,
    rev: i64,
    request: &VoidDocument,
) -> Result<(StoredInvoice, StoredPosting)> {
    let invoice = current(tx, id, rev)?;
    match status(&invoice.status)? {
        DocumentStatus::Draft => {
            return Err(BackendError::Rule(RuleViolation::DocumentNotIssued));
        }
        DocumentStatus::Void => return Err(BackendError::Rule(RuleViolation::DocumentVoid)),
        DocumentStatus::Issued => {}
    }
    let posting = invoice
        .posting
        .clone()
        .ok_or(BackendError::DatasetDamaged)?;
    check_reason(FieldId::DocumentVoidReason, &request.reason)?;
    if request.voided_on < posting.issue_on {
        return Err(invalid(FieldId::DocumentVoidedOn, FieldReason::DateOrder));
    }
    let settled = legs(tx, crate::LedgerRef::Invoice(id))?
        .iter()
        .any(|leg| leg.reversal.is_none());
    let mut credited = false;
    for note in tx.credits_of_invoice(id)? {
        credited |= status(&note.status)? == DocumentStatus::Issued;
    }
    if settled || credited {
        return Err(BackendError::Rule(RuleViolation::VoidBlocked));
    }
    Ok((invoice, posting))
}

fn billed_jobs(tx: &mut impl InvoiceTx, id: InvoiceId) -> Result<Vec<JobId>> {
    Ok(tx.invoice_lines(id)?.iter().map(|line| line.job).collect())
}
