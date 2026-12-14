//! Batch invoicing and batch payments (ALG-13). A preview builds what a commit
//! builds and writes nothing; a commit applies each item on its own.

use std::collections::HashSet;

use wl_backend_api::{BackendError, RuleViolation};
use wl_backend_api::{
    BatchId, BatchItemPlan, BatchItemReport, BatchItemStatus, BatchKind, BatchReport,
    BillableQuery, Consequence, ConsequenceCode, DraftGroup, ExclusionReason, Execution, Fields,
    FinancialPreview, IdempotencyKey, InvoiceBatchPreview, InvoiceBatchRequest, InvoiceId, JobId,
    NewCashMovement, NewCashMovementDraft, NewInvoiceDraft, OperationId, Outcome, PaymentBatchItem,
    PaymentBatchPreview, PaymentBatchRequest, PaymentId, PlannedRecord, RecordKind, RecordRef,
    Result,
};
use wl_domain::{CodeSet, RecordId};

use crate::revision::expose;
use crate::runner::{BatchCommand, BatchEntry, Ctx, PlanBody, UseCase, is_item_refusal};
use crate::{
    AccessGate, BatchTx, BusinessStore, CashKind, CashRef, Fingerprinter, LedgerRef, ProfileLock,
    StoredBatch, StoredBatchItem, StoredJob, WorkTx,
};

use super::cash::{self, Movement};
use super::eligibility::exclusion;
use super::invoices::{self, consequence};
use super::settlement::{Allocation, SettlementTx, planned_records};
use super::views::{Changed, created_position, every, invoice_ref, record_ref};

/// The most jobs an invoice batch expands to, and the most items a payment
/// batch takes.
const LIMIT: usize = 500;

/// The stored form of a batch item. This crate has no serializer of its own;
/// what is encoded must decode to an equal value.
pub trait BatchCodec: Send + Sync {
    fn encode_draft(&self, draft: &NewInvoiceDraft) -> Result<String>;
    fn decode_draft(&self, text: &str) -> Result<NewInvoiceDraft>;
    fn encode_payment(&self, item: &PaymentBatchItem) -> Result<String>;
    fn decode_payment(&self, text: &str) -> Result<PaymentBatchItem>;
}

/// Every port a batch reaches.
pub(crate) trait BatchJobsTx: SettlementTx + WorkTx {}

impl<T: SettlementTx + WorkTx> BatchJobsTx for T {}

pub fn preview_invoices<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &InvoiceBatchRequest,
) -> Result<InvoiceBatchPreview> {
    run.read(OperationId::BatchInvoicePreview, |tx, ctx| {
        Selection::read(tx, request)?.preview(tx, ctx, request)
    })
}

pub fn preview_payments<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &PaymentBatchRequest,
) -> Result<PaymentBatchPreview> {
    run.read(OperationId::BatchPaymentPreview, |tx, ctx| {
        Ok(planned_payments(tx, ctx, request)?.preview)
    })
}

pub fn get<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: BatchId,
) -> Result<BatchReport> {
    run.read(OperationId::BatchGet, |tx, _| {
        let batch = tx.run(id)?.ok_or(BackendError::NotFound)?;
        report(tx, batch)
    })
}

/// Creates one draft per client and currency of the eligible jobs.
pub fn commit_invoices<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    codec: &impl BatchCodec,
    request: &InvoiceBatchRequest,
    key: &IdempotencyKey,
    execution: Execution,
) -> Result<Outcome<BatchReport>> {
    let command = BatchCommand {
        op: OperationId::BatchInvoiceCommit,
        kind: BatchKind::InvoiceDrafts,
        fields: &request.fields(),
        key,
        execution,
    };
    run.batched(
        command,
        request,
        |tx, ctx| invoice_plan(tx, ctx, request),
        |tx, _| invoice_entries(tx, codec, request),
        |tx, ctx, item| {
            let draft = codec.decode_draft(&item.request)?;
            let id = invoices::create_in(tx, ctx, &draft)?;
            let mut done = Changed::new((), RecordKind::Invoice, id.0);
            done.affected = invoices::job_subjects(&draft.jobs);
            Ok(done)
        },
        |tx, batch| report(tx, batch),
    )
}

/// Records or allocates each payment on its own.
pub fn commit_payments<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    codec: &impl BatchCodec,
    request: &PaymentBatchRequest,
    key: &IdempotencyKey,
    execution: Execution,
) -> Result<Outcome<BatchReport>> {
    let command = BatchCommand {
        op: OperationId::BatchPaymentCommit,
        kind: BatchKind::Payments,
        fields: &request.fields(),
        key,
        execution,
    };
    run.batched(
        command,
        request,
        |tx, ctx| payment_plan(tx, ctx, request),
        |_, _| payment_entries(codec, request),
        |tx, ctx, item| apply_payment(tx, ctx, codec, item),
        |tx, batch| report(tx, batch),
    )
}

fn too_large() -> BackendError {
    BackendError::Rule(RuleViolation::BatchTooLarge)
}

fn empty() -> BackendError {
    BackendError::Rule(RuleViolation::BatchEmpty)
}

// Invoicing.

/// The jobs a request selects, split by eligibility.
struct Selection {
    /// Grouped by client and currency, in first-appearance order.
    groups: Vec<Vec<StoredJob>>,
    excluded: Vec<(StoredJob, ExclusionReason)>,
}

/// Clients first, then projects, then jobs, each job once.
fn expand(tx: &mut impl BatchJobsTx, request: &InvoiceBatchRequest) -> Result<Vec<StoredJob>> {
    let selection = &request.selection;
    let mut filters = Vec::new();
    for &client in &selection.clients {
        tx.client(client)?.ok_or(BackendError::NotFound)?;
        filters.push(BillableQuery {
            client: Some(client),
            ..BillableQuery::default()
        });
    }
    for &project in &selection.projects {
        tx.project(project)?.ok_or(BackendError::NotFound)?;
        filters.push(BillableQuery {
            project: Some(project),
            ..BillableQuery::default()
        });
    }
    let mut seen: HashSet<JobId> = HashSet::new();
    let mut jobs = Vec::new();
    for filter in filters {
        let found = every(
            tx,
            |tx, after, limit| tx.billable_candidates(&filter, after, limit),
            |job: &StoredJob| created_position(job.created_at, job.id.0),
        )?;
        jobs.extend(found.into_iter().filter(|job| seen.insert(job.id)));
        if jobs.len() > LIMIT {
            return Err(too_large());
        }
    }
    for &id in &selection.jobs {
        if seen.insert(id) {
            jobs.push(tx.job(id)?.ok_or(BackendError::NotFound)?);
        }
        if jobs.len() > LIMIT {
            return Err(too_large());
        }
    }
    Ok(jobs)
}

/// The draft that bills `jobs`, which share their client and currency.
fn draft_of(jobs: &[StoredJob], request: &InvoiceBatchRequest) -> Result<NewInvoiceDraft> {
    let first = jobs.first().ok_or(BackendError::InvalidValue)?;
    Ok(NewInvoiceDraft {
        client: first.client,
        currency: first.currency.clone(),
        jobs: jobs.iter().map(|job| job.id).collect(),
        components: request.components.clone(),
        notes: None,
        due_on: None,
    })
}

impl Selection {
    fn read(tx: &mut impl BatchJobsTx, request: &InvoiceBatchRequest) -> Result<Self> {
        let mut groups: Vec<Vec<StoredJob>> = Vec::new();
        let mut excluded = Vec::new();
        for job in expand(tx, request)? {
            if let Some(reason) = exclusion(tx, &job, job.client, &job.currency)? {
                excluded.push((job, reason));
                continue;
            }
            let group = groups.iter_mut().find(|group| {
                group.first().is_some_and(|first| {
                    first.client == job.client && first.currency == job.currency
                })
            });
            match group {
                Some(group) => group.push(job),
                None => groups.push(vec![job]),
            }
        }
        Ok(Self { groups, excluded })
    }

    fn preview(
        &self,
        tx: &mut impl BatchJobsTx,
        ctx: &Ctx,
        request: &InvoiceBatchRequest,
    ) -> Result<InvoiceBatchPreview> {
        let mut groups = Vec::with_capacity(self.groups.len());
        for jobs in &self.groups {
            let draft = draft_of(jobs, request)?;
            let totals = invoices::proposed_totals(tx, ctx, &draft)?;
            groups.push(DraftGroup {
                client: draft.client,
                currency: draft.currency,
                jobs: draft.jobs,
                lines_total: totals.lines_total.clone(),
                totals,
            });
        }
        let excluded = self.excluded.iter().map(|(job, why)| (job.id, *why));
        Ok(InvoiceBatchPreview {
            groups,
            excluded: excluded.collect(),
        })
    }
}

fn invoice_plan(
    tx: &mut impl BatchJobsTx,
    ctx: &Ctx,
    request: &InvoiceBatchRequest,
) -> Result<PlanBody> {
    let selection = Selection::read(tx, request)?;
    if selection.groups.is_empty() {
        return Err(empty());
    }
    let preview = selection.preview(tx, ctx, request)?;
    let epoch = tx.epoch()?;
    let affected = selection
        .groups
        .iter()
        .flatten()
        .map(|job| {
            Ok(PlannedRecord {
                kind: RecordKind::Job,
                id: job.id.0,
                code: Some(job.code.as_str().to_owned()),
                revision: expose(epoch, job.revision)?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(PlanBody {
        affected,
        consequences: vec![consequence(
            ConsequenceCode::DraftsCreated,
            selection.groups.len(),
        )?],
        financial: Some(FinancialPreview::InvoiceBatch(preview)),
        provisional: Vec::new(),
    })
}

/// One item per draft, then one per excluded job.
fn invoice_entries(
    tx: &mut impl BatchJobsTx,
    codec: &impl BatchCodec,
    request: &InvoiceBatchRequest,
) -> Result<Vec<BatchEntry>> {
    let selection = Selection::read(tx, request)?;
    let mut entries = Vec::new();
    for jobs in &selection.groups {
        let draft = draft_of(jobs, request)?;
        entries.push(BatchEntry::Pending(codec.encode_draft(&draft)?));
    }
    for (job, reason) in selection.excluded {
        let draft = draft_of(&[job], request)?;
        entries.push(BatchEntry::Excluded {
            request: codec.encode_draft(&draft)?,
            reason: reason.code(),
        });
    }
    Ok(entries)
}

// Payments.

/// The movement an item records, unless its amount was never entered.
fn entered(draft: &NewCashMovementDraft) -> Option<NewCashMovement> {
    Some(NewCashMovement {
        client: draft.client,
        currency: draft.currency.clone(),
        date: draft.date,
        amounts: draft.amounts.clone()?,
        rate: draft.rate.clone(),
        fee: draft.fee.clone(),
        method: draft.method.clone(),
        reference: draft.reference.clone(),
        notes: None,
        allocations: draft.allocations.clone(),
    })
}

/// A payment batch as it would be applied now.
struct Payments {
    preview: PaymentBatchPreview,
    changed: Vec<LedgerRef>,
    planned: usize,
    /// Items with an amount, whether or not they would be refused.
    pending: usize,
}

/// One item as it would happen now, with the records it would change.
fn planned_item(
    tx: &mut impl BatchJobsTx,
    ctx: &Ctx,
    item: &PaymentBatchItem,
) -> Result<Option<(BatchItemPlan, Vec<LedgerRef>)>> {
    Ok(Some(match item {
        PaymentBatchItem::New { movement } => {
            let Some(request) = entered(movement) else {
                return Ok(None);
            };
            let movement = Movement::of(tx, ctx, CashKind::Payment, &request, &[])?;
            let preview = movement.preview(tx, ctx)?;
            (
                BatchItemPlan::Planned(Box::new(preview)),
                movement.documents(),
            )
        }
        PaymentBatchItem::Existing {
            payment,
            allocations,
        } => {
            let movement = CashRef::Payment(*payment);
            let allocation = Allocation::prepare(tx, ctx, movement, allocations.iter())?;
            let settlements = allocation.preview(tx, ctx)?;
            let row = cash::stored(tx, movement)?;
            let preview = cash::recorded_preview(tx, &row, settlements)?;
            (
                BatchItemPlan::Planned(Box::new(preview)),
                allocation.records(),
            )
        }
    }))
}

/// An item that would be refused is left out of the preview; applying it
/// records why, without holding back the others.
fn planned_payments(
    tx: &mut impl BatchJobsTx,
    ctx: &Ctx,
    request: &PaymentBatchRequest,
) -> Result<Payments> {
    if request.items.len() > LIMIT {
        return Err(too_large());
    }
    let mut payments = Payments {
        preview: PaymentBatchPreview { items: Vec::new() },
        changed: Vec::new(),
        planned: 0,
        pending: 0,
    };
    for (position, item) in (1..).zip(&request.items) {
        match planned_item(tx, ctx, item) {
            Ok(Some((plan, records))) => {
                payments.pending += 1;
                payments.planned += 1;
                payments.preview.items.push((position, plan));
                for record in records {
                    if !payments.changed.contains(&record) {
                        payments.changed.push(record);
                    }
                }
            }
            Ok(None) => {
                let excluded = BatchItemPlan::Excluded(ExclusionReason::AmountRequired);
                payments.preview.items.push((position, excluded));
            }
            Err(cause) if is_item_refusal(&cause) => payments.pending += 1,
            Err(cause) => return Err(cause),
        }
    }
    Ok(payments)
}

fn payment_plan(
    tx: &mut impl BatchJobsTx,
    ctx: &Ctx,
    request: &PaymentBatchRequest,
) -> Result<PlanBody> {
    let payments = planned_payments(tx, ctx, request)?;
    if payments.pending == 0 {
        return Err(empty());
    }
    let mut consequences: Vec<Consequence> = Vec::new();
    if payments.planned > 0 {
        consequences.push(consequence(
            ConsequenceCode::MovementRecorded,
            payments.planned,
        )?);
    }
    if !payments.changed.is_empty() {
        consequences.push(consequence(
            ConsequenceCode::BalanceChanged,
            payments.changed.len(),
        )?);
    }
    Ok(PlanBody {
        affected: planned_records(tx, &payments.changed)?,
        consequences,
        financial: Some(FinancialPreview::PaymentBatch(payments.preview)),
        provisional: Vec::new(),
    })
}

fn payment_entries(
    codec: &impl BatchCodec,
    request: &PaymentBatchRequest,
) -> Result<Vec<BatchEntry>> {
    if request.items.len() > LIMIT {
        return Err(too_large());
    }
    request
        .items
        .iter()
        .map(|item| {
            let text = codec.encode_payment(item)?;
            let lacks_amount = matches!(
                item,
                PaymentBatchItem::New { movement } if movement.amounts.is_none()
            );
            Ok(if lacks_amount {
                BatchEntry::Excluded {
                    request: text,
                    reason: ExclusionReason::AmountRequired.code(),
                }
            } else {
                BatchEntry::Pending(text)
            })
        })
        .collect()
}

fn apply_payment(
    tx: &mut impl BatchJobsTx,
    ctx: &Ctx,
    codec: &impl BatchCodec,
    item: &StoredBatchItem,
) -> Result<Changed<()>> {
    match codec.decode_payment(&item.request)? {
        PaymentBatchItem::New { movement } => {
            let request = entered(&movement).ok_or(BackendError::DatasetDamaged)?;
            let movement = Movement::of(tx, ctx, CashKind::Payment, &request, &[])?;
            let done = movement.commit(tx, ctx)?;
            Ok(Changed {
                view: (),
                subject: done.subject,
                affected: done.affected,
            })
        }
        PaymentBatchItem::Existing {
            payment,
            allocations,
        } => {
            let movement = CashRef::Payment(payment);
            let allocation = Allocation::prepare(tx, ctx, movement, allocations.iter())?;
            let posted = allocation.post(tx, ctx)?;
            let mut done = Changed::new((), RecordKind::Payment, payment.0);
            done.affected = crate::runner::Audited::also_affected(&posted);
            Ok(done)
        }
    }
}

// Reports.

/// What an applied item created or changed, by its code when it still exists.
fn result_ref(tx: &mut impl BatchJobsTx, kind: BatchKind, id: RecordId) -> Result<RecordRef> {
    Ok(match kind {
        BatchKind::InvoiceDrafts => match tx.invoice(InvoiceId(id))? {
            Some(invoice) => invoice_ref(&invoice),
            // A draft can be discarded after its batch.
            None => record_ref(RecordKind::Invoice, id),
        },
        BatchKind::Payments => match tx.payment(PaymentId(id))? {
            Some(row) => cash::reference(&row),
            None => return Err(BackendError::DatasetDamaged),
        },
    })
}

fn report(tx: &mut impl BatchJobsTx, batch: StoredBatch) -> Result<BatchReport> {
    let kind = BatchKind::parse_code(&batch.run.kind).ok_or(BackendError::NeedsReview)?;
    let mut items = Vec::with_capacity(batch.items.len());
    for item in batch.items {
        let status = BatchItemStatus::parse_code(&item.status).ok_or(BackendError::NeedsReview)?;
        let mut results = Vec::new();
        for id in item.result_ids.unwrap_or_default() {
            results.push(result_ref(tx, kind, id)?);
        }
        items.push(BatchItemReport {
            position: item.position,
            status,
            results,
            reason: item.outcome_code,
        });
    }
    Ok(BatchReport {
        id: batch.run.id,
        code: batch.run.code.as_str().to_owned(),
        kind,
        finished: batch.run.finished_at.is_some(),
        items,
    })
}
