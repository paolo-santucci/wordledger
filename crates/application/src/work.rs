//! Jobs and their lifecycle.
//!
//! A job stores the pricing snapshot [`pricing::snapshot`] made; no read and no
//! other change prices it again. A schema-3 job has no snapshot and keeps its
//! stored price columns until its pricing is edited (OQ-30).

use wl_backend_api::{
    Amount, BackendError, Coded, Consequence, ConsequenceCode, Execution, FieldError, FieldId,
    FieldReason, Fields, IdempotencyKey, JobBilling, JobId, JobOrigin, JobPatch, JobQuery, JobRow,
    JobView, Membership, NewJob, OperationId, Outcome, Page, PageRequest, Patch, PlannedRecord,
    PricingView, ProjectId, RecordKind, Result, RuleViolation, ServiceGroupId, WorkStatus,
};
use wl_domain::{
    CivilDateTime, CodeSet, Currency, CurrencyTable, JobStatus, Money, PriceSource, PricingMode,
    RecordId,
};

use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::revision::expose;
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::settings::{WorkRecord, check_assignment};
use crate::work_rules::{
    check_new_job, check_new_work_client, check_reassign, check_same_client, workflow_mode,
};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, CodeSeries, Fingerprinter, InvoiceTx,
    LegacyFinanceTx, PartyRef, PricingTx, ProfileLock, ReferenceTx, SettingsTx, StatusOwner,
    StoredJob, StoredJobPricing, StoredMembershipChange, StoredPricing, WorkTx, pricing,
};

const LINE_CHARS: usize = 512;
const TEXT_CHARS: usize = 65_536;

pub fn list_jobs<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &JobQuery,
    page: &PageRequest,
) -> Result<Page<JobRow>> {
    let op = OperationId::JobList;
    run.read(op, |tx, _| {
        let limit = page.limit()?;
        let after = page
            .cursor
            .as_ref()
            .map(|cursor| decode_cursor(op, cursor))
            .transpose()?;
        // One row more than the page tells whether another page follows.
        let mut found = tx.list_jobs(query, after.as_ref(), limit + 1)?;
        let more = found.len() > usize::from(limit);
        found.truncate(usize::from(limit));
        let next = match found.last() {
            Some(last) if more => Some(encode_cursor(
                op,
                &Keyset {
                    key: last.created_at.to_rfc3339(),
                    id: last.id.0,
                },
            )?),
            _ => None,
        };
        let epoch = tx.epoch()?;
        let rows = found
            .into_iter()
            .map(|job| {
                let billing = billing_of(tx, job.id)?;
                job_row(job, epoch, billing)
            })
            .collect::<Result<_>>()?;
        Ok(Page { rows, next })
    })
}

pub fn job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: JobId,
) -> Result<JobView> {
    run.read(OperationId::JobGet, |tx, _| read_view(tx, id))
}

pub fn create_job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewJob,
    key: Option<&IdempotencyKey>,
) -> Result<JobView> {
    run.write_keyed(
        OperationId::JobCreate,
        &request.fields(),
        key,
        request,
        |tx, ctx| insert_job(tx, ctx, request),
        |tx, ids| {
            let id = ids.first().ok_or(BackendError::DatasetDamaged)?;
            read_view(tx, JobId(*id))
        },
    )
}

pub fn update_job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: JobId,
    revision: i64,
    patch: &JobPatch,
) -> Result<JobView> {
    run.write(OperationId::JobUpdate, &patch.fields(), |tx, _| {
        let mut job = changeable_job(tx, id, revision)?;
        // The client and currency of a job are fixed, so pricing is the only
        // billed fact a patch can name (FR-09).
        if patch.pricing.is_some() {
            require_unbilled(tx, id)?;
        }
        apply_details(&mut job, patch)?;
        apply_references(tx, &mut job, patch)?;
        if let Some(requested) = &patch.pricing {
            // An unknown currency has no scale to price in.
            let currency = stored_currency(&job.currency)?;
            let snapshot =
                pricing::snapshot(tx, job.client, currency.code(), job.service, requested)?;
            job.pricing = StoredJobPricing::Snapshot(Box::new(snapshot));
        }
        if let Some(requested) = &patch.special_statuses {
            replace_statuses(tx, id, requested)?;
        }
        save_job(tx, job)
    })
}

pub fn complete_job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: JobId,
    revision: i64,
    completed_at: CivilDateTime,
) -> Result<JobView> {
    run.write(
        OperationId::JobComplete,
        &[FieldId::JobCompletedAt],
        |tx, _| {
            let mut job = changeable_job(tx, id, revision)?;
            require_status(&job, JobStatus::Open)?;
            job.status = JobStatus::Delivered.code().to_owned();
            job.completed_at = Some(completed_at);
            save_job(tx, job)
        },
    )
}

pub fn reopen_job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: JobId,
    revision: i64,
) -> Result<JobView> {
    run.write(OperationId::JobReopen, &[], |tx, _| {
        let mut job = changeable_job(tx, id, revision)?;
        require_unbilled(tx, id)?;
        require_status(&job, JobStatus::Delivered)?;
        job.status = JobStatus::Open.code().to_owned();
        job.completed_at = None;
        save_job(tx, job)
    })
}

/// Attaches, moves or detaches a job within the mode and same-client rules,
/// keeping its pricing snapshot and recording the change under the audit row of
/// the operation.
pub fn reassign_job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: JobId,
    revision: i64,
    to: Membership,
) -> Result<JobView> {
    run.write_recorded(
        OperationId::JobReassign,
        &[FieldId::JobMembership],
        |tx, _| {
            let mut job = reassignable_job(tx, id, revision, to)?;
            let from = job.project;
            job.project = target_project(to);
            let view = save_job(tx, job)?;
            Ok(Reassigned { view, from })
        },
        |tx, ctx, moved, audit_seq| {
            tx.insert_membership_change(&StoredMembershipChange {
                id: ctx.ids.next_id(),
                job: id,
                from: moved.from,
                to: moved.view.project,
                changed_at: ctx.now,
                audit_seq,
            })
        },
    )
    .map(|moved| moved.view)
}

pub fn cancel_job<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: JobId,
    revision: i64,
    execution: Execution,
) -> Result<Outcome<JobView>> {
    run.sensitive(
        OperationId::JobCancel,
        &[],
        execution,
        &(id, revision),
        |tx, _| {
            let job = cancellable_job(tx, id, revision)?;
            Ok(PlanBody {
                affected: vec![PlannedRecord {
                    kind: RecordKind::Job,
                    id: id.0,
                    code: Some(job.code.as_str().to_owned()),
                    revision,
                }],
                consequences: vec![Consequence {
                    code: ConsequenceCode::RecordCancelled,
                    count: 1,
                }],
                financial: None,
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let mut job = cancellable_job(tx, id, revision)?;
            job.status = JobStatus::Cancelled.code().to_owned();
            job.cancelled_at = Some(ctx.now);
            save_job(tx, job)
        },
    )
}

impl Audited for JobView {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: RecordKind::Job.code(),
            id: self.id.0,
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

/// A reassigned job and the project it left.
struct Reassigned {
    view: JobView,
    from: Option<ProjectId>,
}

impl Audited for Reassigned {
    fn subject(&self) -> AuditSubject {
        self.view.subject()
    }

    fn result_ids(&self) -> Vec<RecordId> {
        self.view.result_ids()
    }

    fn detail_code(&self) -> Option<&'static str> {
        Some(match (self.from, self.view.project) {
            (None, _) => "attach",
            (_, None) => "detach",
            _ => "move",
        })
    }
}

fn insert_job(
    tx: &mut (
             impl WorkTx
             + BusinessTx
             + PricingTx
             + ReferenceTx
             + SettingsTx
             + InvoiceTx
             + LegacyFinanceTx
         ),
    ctx: &Ctx,
    request: &NewJob,
) -> Result<JobView> {
    check_new_text(request)?;
    check_date_order(request.assigned_at, request.deadline_at)?;
    let membership = request
        .project
        .map_or(Membership::Independent, Membership::Project);
    check_new_job(workflow_mode(&tx.business_settings()?)?, &membership)?;
    let party = tx.party(request.client)?.ok_or(BackendError::NotFound)?;
    check_new_references(tx, &party, request)?;
    let currency = new_currency(&party, request.currency.as_deref())?;
    check_assignment(WorkRecord::Job, &[], &request.special_statuses, |id| {
        tx.special_status_ref(id)
    })?;
    let snapshot = pricing::snapshot(
        tx,
        request.client,
        currency.code(),
        request.service,
        &request.pricing,
    )?;
    let job = StoredJob {
        id: JobId(ctx.ids.next_id()),
        code: tx.allocate_code(CodeSeries::Job, ctx.now, ctx.actor)?,
        client: request.client,
        project: request.project,
        contact: request.contact,
        name: request.name.clone(),
        client_reference: request.client_reference.clone(),
        po_number: request.po_number.clone(),
        service_group: request.service_group,
        service: request.service,
        currency: currency.code().as_str().to_owned(),
        pricing: StoredJobPricing::Snapshot(Box::new(snapshot)),
        assigned_at: request.assigned_at,
        deadline_at: request.deadline_at,
        completed_at: None,
        cancelled_at: None,
        status: JobStatus::Open.code().to_owned(),
        work_notes: request.work_notes.clone(),
        instructions: request.instructions.clone(),
        origin_quote: None,
        origin_quote_item: None,
        created_at: ctx.now,
        revision: 0,
    };
    tx.insert_job(&job)?;
    tx.replace_special_statuses(StatusOwner::Job(job.id), &request.special_statuses)?;
    let epoch = tx.epoch()?;
    job_view(tx, job, epoch)
}

/// The client, project, contact and service group of a new job. Its service is
/// checked when it is priced.
fn check_new_references(
    tx: &mut (impl PricingTx + ReferenceTx),
    party: &PartyRef,
    request: &NewJob,
) -> Result<()> {
    check_new_work_client(party)?;
    if let Some(project) = request.project {
        check_project(tx, request.client, project)?;
    }
    if let Some(contact) = request.contact {
        check_contact(tx, request.client, contact)?;
    }
    if let Some(group) = request.service_group {
        check_group(tx, group)?;
    }
    Ok(())
}

fn check_project(
    tx: &mut impl ReferenceTx,
    client: wl_backend_api::ClientId,
    project: ProjectId,
) -> Result<()> {
    let (owner, _) = tx.project_owner(project)?.ok_or(BackendError::NotFound)?;
    check_same_client(client, owner)
}

fn check_contact(
    tx: &mut impl ReferenceTx,
    client: wl_backend_api::ClientId,
    contact: wl_backend_api::ContactId,
) -> Result<()> {
    let (owner, archived) = tx.contact_owner(contact)?.ok_or(BackendError::NotFound)?;
    check_same_client(client, owner)?;
    require_active(!archived)
}

fn check_group(tx: &mut impl PricingTx, id: ServiceGroupId) -> Result<()> {
    let group = tx.service_group(id)?.ok_or(BackendError::NotFound)?;
    require_active(group.archived_at.is_none())
}

fn require_active(active: bool) -> Result<()> {
    if active {
        Ok(())
    } else {
        Err(BackendError::Rule(RuleViolation::ArchivedReference))
    }
}

/// The requested currency, else that of the client.
fn new_currency(party: &PartyRef, requested: Option<&str>) -> Result<Currency> {
    match requested {
        Some(code) => Ok(CurrencyTable::builtin().get(code)?),
        None => stored_currency(&party.currency),
    }
}

fn stored_currency(code: &str) -> Result<Currency> {
    CurrencyTable::builtin()
        .get(code)
        .map_err(|_| BackendError::NeedsReview)
}

/// Applies the text and date fields. A `Keep` leaves the stored value as it is.
fn apply_details(job: &mut StoredJob, patch: &JobPatch) -> Result<()> {
    if let Some(name) = &patch.name {
        check_name(name)?;
        job.name.clone_from(name);
    }
    let texts = [
        (
            &patch.client_reference,
            &mut job.client_reference,
            FieldId::JobClientReference,
            LINE_CHARS,
        ),
        (
            &patch.po_number,
            &mut job.po_number,
            FieldId::JobPoNumber,
            LINE_CHARS,
        ),
        (
            &patch.work_notes,
            &mut job.work_notes,
            FieldId::JobWorkNotes,
            TEXT_CHARS,
        ),
        (
            &patch.instructions,
            &mut job.instructions,
            FieldId::JobInstructions,
            TEXT_CHARS,
        ),
    ];
    for (change, target, field, limit) in texts {
        if let Patch::Set(text) = change {
            check_text(field, limit, text)?;
        }
        apply(change, target);
    }
    apply(&patch.assigned_at, &mut job.assigned_at);
    apply(&patch.deadline_at, &mut job.deadline_at);
    if !patch.assigned_at.is_keep() || !patch.deadline_at.is_keep() {
        check_date_order(job.assigned_at, job.deadline_at)?;
    }
    Ok(())
}

/// Applies the contact, service group and service. Only a reference the job did
/// not already hold is checked, so an archived one can stay.
fn apply_references(
    tx: &mut (impl PricingTx + ReferenceTx),
    job: &mut StoredJob,
    patch: &JobPatch,
) -> Result<()> {
    if let Patch::Set(contact) = patch.contact
        && job.contact != Some(contact)
    {
        check_contact(tx, job.client, contact)?;
    }
    if let Patch::Set(group) = patch.service_group
        && job.service_group != Some(group)
    {
        check_group(tx, group)?;
    }
    if let Patch::Set(service) = patch.service
        && job.service != Some(service)
    {
        let found = tx.service_ref(service)?.ok_or(BackendError::NotFound)?;
        require_active(!found.archived)?;
    }
    apply(&patch.contact, &mut job.contact);
    apply(&patch.service_group, &mut job.service_group);
    apply(&patch.service, &mut job.service);
    Ok(())
}

fn replace_statuses(
    tx: &mut (impl WorkTx + ReferenceTx),
    id: JobId,
    requested: &[wl_backend_api::SpecialStatusId],
) -> Result<()> {
    let owner = StatusOwner::Job(id);
    let held = tx.special_statuses_of(owner)?;
    check_assignment(WorkRecord::Job, &held, requested, |id| {
        tx.special_status_ref(id)
    })?;
    tx.replace_special_statuses(owner, requested)
}

fn apply<T: Clone>(change: &Patch<T>, target: &mut Option<T>) {
    match change {
        Patch::Keep => {}
        Patch::Clear => *target = None,
        Patch::Set(value) => *target = Some(value.clone()),
    }
}

/// The job `id`, if it may take the membership `to`.
fn reassignable_job(
    tx: &mut (impl WorkTx + BusinessTx + ReferenceTx + SettingsTx + InvoiceTx + LegacyFinanceTx),
    id: JobId,
    revision: i64,
    to: Membership,
) -> Result<StoredJob> {
    let job = changeable_job(tx, id, revision)?;
    require_unbilled(tx, id)?;
    check_reassign(workflow_mode(&tx.business_settings()?)?, &to)?;
    let target = target_project(to);
    require_transition(job.project != target)?;
    if let Some(project) = target {
        check_project(tx, job.client, project)?;
    }
    Ok(job)
}

fn target_project(membership: Membership) -> Option<ProjectId> {
    match membership {
        Membership::Project(project) => Some(project),
        Membership::Independent => None,
    }
}

/// The job `id` as last read by a caller that states `revision`.
fn current_job(tx: &mut (impl WorkTx + BusinessTx), id: JobId, revision: i64) -> Result<StoredJob> {
    let job = tx.job(id)?.ok_or(BackendError::NotFound)?;
    if expose(tx.epoch()?, job.revision)? != revision {
        return Err(BackendError::Conflict);
    }
    Ok(job)
}

/// [`current_job`], refusing a cancelled one.
fn changeable_job(
    tx: &mut (impl WorkTx + BusinessTx),
    id: JobId,
    revision: i64,
) -> Result<StoredJob> {
    let job = current_job(tx, id, revision)?;
    require_not_cancelled(&job)?;
    Ok(job)
}

fn require_not_cancelled(job: &StoredJob) -> Result<()> {
    if job.cancelled_at.is_some() || job.status == JobStatus::Cancelled.code() {
        return Err(BackendError::Rule(RuleViolation::RecordCancelled));
    }
    Ok(())
}

/// The job `id`, if it may be cancelled. A completed job is reopened first
/// (OQ-34), and a billed one is refused as billed rather than as completed.
fn cancellable_job(
    tx: &mut (impl WorkTx + BusinessTx + InvoiceTx + LegacyFinanceTx),
    id: JobId,
    revision: i64,
) -> Result<StoredJob> {
    let job = changeable_job(tx, id, revision)?;
    require_unbilled(tx, id)?;
    require_status(&job, JobStatus::Open)?;
    Ok(job)
}

/// Refuses a job that a document, of this or of an earlier schema, bills.
fn require_unbilled(tx: &mut (impl InvoiceTx + LegacyFinanceTx), id: JobId) -> Result<()> {
    if tx.job_billing(id)?.is_some() || !tx.legacy_billing(id)?.is_empty() {
        return Err(BackendError::Rule(RuleViolation::JobBilled));
    }
    Ok(())
}

/// The document that bills the job `id`, if any.
fn billing_of(tx: &mut (impl InvoiceTx + LegacyFinanceTx), id: JobId) -> Result<JobBilling> {
    if let Some(billing) = tx.job_billing(id)? {
        let invoice = billing.invoice;
        let posting = tx
            .invoice(invoice)?
            .ok_or(BackendError::DatasetDamaged)?
            .posting;
        return Ok(match posting {
            None => JobBilling::Draft { invoice },
            Some(posting) => JobBilling::Issued {
                invoice,
                number: posting.number.text,
            },
        });
    }
    let Some(invoice) = tx.legacy_billing(id)?.into_iter().next() else {
        return Ok(JobBilling::Unbilled);
    };
    let legacy = tx
        .legacy_invoice(invoice)?
        .ok_or(BackendError::DatasetDamaged)?;
    Ok(JobBilling::Legacy {
        invoice,
        code: legacy.code.as_str().to_owned(),
    })
}

/// A status this version does not know is never written over.
fn require_status(job: &StoredJob, expected: JobStatus) -> Result<()> {
    let status = JobStatus::parse_code(&job.status).ok_or(BackendError::NeedsReview)?;
    require_transition(status == expected)
}

fn require_transition(allowed: bool) -> Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    }
}

/// Writes a changed job under its next revision.
fn save_job(
    tx: &mut (impl WorkTx + BusinessTx + InvoiceTx + LegacyFinanceTx),
    mut job: StoredJob,
) -> Result<JobView> {
    job.revision = job
        .revision
        .checked_add(1)
        .ok_or(BackendError::InvalidValue)?;
    tx.update_job(&job)?;
    let epoch = tx.epoch()?;
    job_view(tx, job, epoch)
}

fn read_view(
    tx: &mut (impl WorkTx + BusinessTx + InvoiceTx + LegacyFinanceTx),
    id: JobId,
) -> Result<JobView> {
    let job = tx.job(id)?.ok_or(BackendError::NotFound)?;
    let epoch = tx.epoch()?;
    job_view(tx, job, epoch)
}

fn job_view(
    tx: &mut (impl WorkTx + InvoiceTx + LegacyFinanceTx),
    job: StoredJob,
    epoch: u32,
) -> Result<JobView> {
    Ok(JobView {
        billing: billing_of(tx, job.id)?,
        pricing: pricing_view(&job.currency, &job.pricing)?,
        status: status_view(&job.status),
        special_statuses: tx.special_statuses_of(StatusOwner::Job(job.id))?,
        origin: job
            .origin_quote
            .zip(job.origin_quote_item)
            .map(|(quote, item)| JobOrigin { quote, item }),
        revision: expose(epoch, job.revision)?,
        id: job.id,
        code: job.code.as_str().to_owned(),
        client: job.client,
        project: job.project,
        contact: job.contact,
        name: job.name,
        client_reference: job.client_reference,
        po_number: job.po_number,
        service_group: job.service_group,
        service: job.service,
        assigned_at: job.assigned_at,
        deadline_at: job.deadline_at,
        completed_at: job.completed_at,
        cancelled_at: job.cancelled_at,
        work_notes: job.work_notes,
        instructions: job.instructions,
        created_at: job.created_at,
    })
}

fn job_row(job: StoredJob, epoch: u32, billing: JobBilling) -> Result<JobRow> {
    let amount_minor = match &job.pricing {
        StoredJobPricing::Legacy { amount_minor, .. } => *amount_minor,
        StoredJobPricing::Snapshot(snapshot) => snapshot.amount_minor,
    };
    Ok(JobRow {
        total: total(&job.currency, amount_minor),
        status: status_view(&job.status),
        revision: expose(epoch, job.revision)?,
        id: job.id,
        code: job.code.as_str().to_owned(),
        name: job.name,
        client: job.client,
        project: job.project,
        deadline_at: job.deadline_at,
        billing,
    })
}

/// The status of a stored job code; an unknown code is shown as stored.
fn status_view(stored: &str) -> Coded<WorkStatus> {
    let value = JobStatus::parse_code(stored).map(WorkStatus::from);
    Coded {
        needs_review: value.is_none(),
        code: value.map_or_else(|| stored.to_owned(), |status| status.code().to_owned()),
        value,
    }
}

fn pricing_view(currency: &str, stored: &StoredJobPricing) -> Result<PricingView> {
    let known = CurrencyTable::builtin().get(currency).ok();
    match stored {
        StoredJobPricing::Snapshot(snapshot) => snapshot_view(currency, known, snapshot),
        StoredJobPricing::Legacy {
            quantity,
            unit_price_minor,
            amount_minor,
        } => Ok(PricingView {
            mode: known_code(PricingMode::PerUnit),
            currency: currency.to_owned(),
            quantity: quantity.clone(),
            unit: None,
            conversion: None,
            rate: known.map(|currency| {
                Money::from_minor(currency, *unit_price_minor).to_canonical_string()
            }),
            price_source: known_code(PriceSource::Legacy),
            price: None,
            minimum_fee_applied: None,
            total: total(currency, *amount_minor),
        }),
    }
}

/// A snapshot in a currency this version does not know keeps everything but its
/// amounts, whose scale is unknown.
fn snapshot_view(
    currency: &str,
    known: Option<Currency>,
    stored: &StoredPricing,
) -> Result<PricingView> {
    if let Some(known) = known {
        return pricing::view(known, stored);
    }
    // Every field but the amounts is independent of the currency.
    let mut view = pricing::view(stored_currency("EUR")?, stored)?;
    view.currency = currency.to_owned();
    view.minimum_fee_applied = stored.minimum_fee_minor.map(|minor| total(currency, minor));
    view.total = total(currency, stored.amount_minor);
    Ok(view)
}

/// The amount is empty for a currency this version does not know: minor units
/// shown at a guessed scale would be a wrong amount.
fn total(currency: &str, minor: i64) -> Amount {
    let amount = CurrencyTable::builtin()
        .get(currency)
        .map(|known| Money::from_minor(known, minor).to_canonical_string())
        .unwrap_or_default();
    Amount {
        currency: currency.to_owned(),
        amount,
    }
}

fn known_code<T: CodeSet>(value: T) -> Coded<T> {
    Coded {
        needs_review: false,
        code: value.code().to_owned(),
        value: Some(value),
    }
}

fn check_new_text(request: &NewJob) -> Result<()> {
    check_name(&request.name)?;
    let texts = [
        (
            &request.client_reference,
            FieldId::JobClientReference,
            LINE_CHARS,
        ),
        (&request.po_number, FieldId::JobPoNumber, LINE_CHARS),
        (&request.work_notes, FieldId::JobWorkNotes, TEXT_CHARS),
        (&request.instructions, FieldId::JobInstructions, TEXT_CHARS),
    ];
    for (text, field, limit) in texts {
        if let Some(text) = text {
            check_text(field, limit, text)?;
        }
    }
    Ok(())
}

fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(invalid(FieldId::JobName, FieldReason::Required));
    }
    check_text(FieldId::JobName, LINE_CHARS, name)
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

/// A deadline may not precede the assignment (OQ-35).
fn check_date_order(
    assigned_at: Option<CivilDateTime>,
    deadline_at: Option<CivilDateTime>,
) -> Result<()> {
    match (assigned_at, deadline_at) {
        (Some(assigned), Some(deadline)) if deadline < assigned => {
            Err(invalid(FieldId::JobDeadlineAt, FieldReason::DateOrder))
        }
        _ => Ok(()),
    }
}

fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}
