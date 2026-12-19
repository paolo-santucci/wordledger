//! Execution of an approved proposal over the local profile.
//!
//! # The seam, as built
//!
//! The application runs the use case of the target inside the transaction that
//! marks the proposal executed, through a `&mut dyn BusinessTx`. Over the real
//! store that cannot work: the use cases are generic over the store, and
//! `SqliteBusinessStore` opens a connection of its own for every write, so the
//! object-safe transaction cannot be handed back to them. Issuing an invoice
//! also renders and archives a document in steps that lie outside any one
//! database transaction (the staged journal of M5). So the business write and
//! the `executed` transition cannot be one SQLite transaction here (plan
//! section 6, TASK-27).
//!
//! What is built keeps the one-effect guarantee by other means:
//!
//! 1. the use case runs first, once, under the owner's authority, with the token
//!    of the fresh dry run and the key `proposal-<id>`, so a repeat of the same
//!    confirmation replays the first result;
//! 2. one transaction then appends the `proposal.execute` audit row and marks
//!    the proposal executed, with its result.
//!
//! If step 2 fails, the business change stands and the proposal stays
//! `approved`; the records it targeted have moved on, so its effective state is
//! `stale` and it cannot run again.

use wl_application::proposals::execute::{FinanceActions, OtherActions};
use wl_application::proposals::{
    ExecutionOrder, NewProposal, ProposalRecord, ProposalStore, StateChange,
};
use wl_application::{
    AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, BusinessTx, StoredDemo,
};
use wl_backend_api::{
    AllocationInput, AuditEventId, BackendError, CancelToken, ClientId, ConsequenceCode,
    CopyPrices, CreditNoteId, CrmBackend, ErrorCode, Execution, FinanceBackend, IdempotencyKey,
    InvoiceBatchRequest, InvoiceId, IssueCreditNote, IssueInvoice, JobId, NewAdjustment,
    NewCashMovement, OperationId, Outcome, Page, PaymentBatchRequest, PaymentId, PriceId,
    PricePatch, PricingBackend, ProjectId, ProposalId, ProposalQuery, ProposalResult, RecordKind,
    RecordRef, RecordTarget, RefundId, Result, Revised, SettlementView, WorkBackend,
};
use wl_domain::{Clock, RecordId, UtcTimestamp};

use wl_application::BusinessStore;
use wl_persistence::SqliteBusinessStore;

use crate::LocalBackend;

/// A proposal store whose execution marks the proposal after the use case ran
/// (see the module documentation). Every other operation is the inner store's.
pub(super) struct ExecutingStore<'a> {
    pub(super) inner: &'a dyn ProposalStore,
}

impl ProposalStore for ExecutingStore<'_> {
    fn insert(&self, new: &NewProposal, audit: AuditEntry) -> Result<ProposalRecord> {
        self.inner.insert(new, audit)
    }

    fn get(&self, id: ProposalId) -> Result<ProposalRecord> {
        self.inner.get(id)
    }

    fn find_by_key(&self, key: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
        self.inner.find_by_key(key)
    }

    fn list(&self, query: &ProposalQuery) -> Result<Page<ProposalRecord>> {
        self.inner.list(query)
    }

    fn transition(
        &self,
        id: ProposalId,
        expected_revision: i64,
        change: &StateChange,
        audit: Option<AuditEntry>,
    ) -> Result<ProposalRecord> {
        self.inner.transition(id, expected_revision, change, audit)
    }

    fn record_failure(
        &self,
        id: ProposalId,
        expected_revision: i64,
        failure: &ErrorCode,
    ) -> Result<ProposalRecord> {
        self.inner.record_failure(id, expected_revision, failure)
    }

    fn mark_executed_in_tx(
        &self,
        id: ProposalId,
        expected_revision: i64,
        executed_at: UtcTimestamp,
        run: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        let applied = run(&mut Detached)?;
        self.inner
            .mark_executed_in_tx(id, expected_revision, executed_at, &mut |_| {
                Ok(applied.clone())
            })
    }
}

/// The audit event of the persistence boundary: the integer sequence in the
/// low eight bytes, big-endian, the high eight zero (see `repo/proposals.rs`).
fn audit_event_id(seq: AuditSeq) -> Result<AuditEventId> {
    let seq = u64::try_from(seq.0).map_err(|_| BackendError::InvalidValue)?;
    let mut bytes = [0_u8; 16];
    bytes[8..].copy_from_slice(&seq.to_be_bytes());
    Ok(AuditEventId(RecordId::from_bytes(bytes)))
}

/// The transaction handed to the use cases, which run on their own. It fails
/// closed: nothing can be read or written through it.
struct Detached;

impl BusinessTx for Detached {
    fn epoch(&mut self) -> Result<u32> {
        Err(BackendError::Storage)
    }

    fn demo(&mut self) -> Result<StoredDemo> {
        Err(BackendError::Storage)
    }

    fn store_demo(&mut self, _: StoredDemo) -> Result<()> {
        Err(BackendError::Storage)
    }

    fn append_audit(&mut self, _: AuditEntry) -> Result<AuditSeq> {
        Err(BackendError::Storage)
    }
}

/// Applies the targets with the owner's authority and the confirmation of the
/// fresh dry run. The transaction it is given is not used (see the module
/// documentation).
pub(super) struct OwnerActions<'a> {
    pub(super) owner: &'a LocalBackend,
    pub(super) cancel: &'a CancelToken,
    /// Where the §proposal.execute§ audit row is written.
    pub(super) audit: &'a SqliteBusinessStore,
    pub(super) clock: &'a dyn Clock,
    pub(super) proposal: ProposalId,
}

impl OwnerActions<'_> {
    /// The result of an execution, after the §proposal.execute§ audit row that
    /// names it. The row is written once the use case has committed, in a
    /// transaction of its own.
    fn finished(&self, operation: OperationId, records: Vec<RecordRef>) -> Result<ProposalResult> {
        let entry = AuditEntry {
            subject: Some(AuditSubject {
                kind: RecordKind::Proposal.code(),
                id: self.proposal.0,
            }),
            ..AuditEntry::succeeded(
                self.clock.now(),
                AuditActor::Gui,
                AuditAction::Business(OperationId::ProposalExecute),
            )
        };
        let seq = self.audit.write(|tx| tx.append_audit(entry))?;
        Ok(ProposalResult {
            operation,
            records,
            consequences: vec![ConsequenceCode::ProposalExecuted],
            audit_event: audit_event_id(seq)?,
        })
    }
}

/// The key of the confirmation. The application names it `proposal:<id>`, and a
/// colon is not a character of a key.
fn key_of(order: &ExecutionOrder) -> Result<IdempotencyKey> {
    let key = IdempotencyKey(order.idempotency_key.0.replace(':', "-"));
    key.validate()?;
    Ok(key)
}

fn confirmation(order: &ExecutionOrder) -> Execution {
    Execution::Confirm(order.plan.clone())
}

fn applied<T>(outcome: Outcome<T>) -> Result<T> {
    match outcome {
        Outcome::Applied(value) => Ok(value),
        Outcome::Planned(_) => Err(BackendError::Storage),
    }
}

fn reference(kind: RecordKind, id: RecordId, code: &str, number: Option<String>) -> RecordRef {
    RecordRef {
        kind,
        id,
        code: Some(code.to_owned()),
        number,
    }
}

fn plain(kind: RecordKind, id: RecordId) -> RecordRef {
    RecordRef {
        kind,
        id,
        code: None,
        number: None,
    }
}

fn settlement_refs<'a>(views: impl Iterator<Item = &'a SettlementView>) -> Vec<RecordRef> {
    views
        .filter_map(|view| view.id)
        .map(|id| plain(RecordKind::Settlement, id.0))
        .collect()
}

impl FinanceActions for OwnerActions<'_> {
    fn issue_invoice(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<InvoiceId, IssueInvoice>,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self.owner.issue_invoice(
            request.id,
            request.expected_revision,
            &request.request,
            Some(&key),
            confirmation(order),
            self.cancel,
        )?;
        let invoice = applied(outcome)?;
        let record = reference(
            RecordKind::Invoice,
            invoice.id.0,
            &invoice.code,
            invoice.number,
        );
        self.finished(OperationId::InvoiceIssue, vec![record])
    }

    fn issue_credit_note(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<CreditNoteId, IssueCreditNote>,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self.owner.issue_credit_note(
            request.id,
            request.expected_revision,
            &request.request,
            Some(&key),
            confirmation(order),
            self.cancel,
        )?;
        let note = applied(outcome)?;
        self.finished(OperationId::CreditNoteIssue, vec![note.row.id])
    }

    fn record_payment(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &NewCashMovement,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self
            .owner
            .record_payment(request, Some(&key), confirmation(order))?;
        let payment = applied(outcome)?;
        self.finished(OperationId::PaymentRecord, vec![payment.row.id])
    }

    fn record_refund(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &NewCashMovement,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self
            .owner
            .record_refund(request, Some(&key), confirmation(order))?;
        let refund = applied(outcome)?;
        self.finished(OperationId::RefundRecord, vec![refund.row.id])
    }

    fn allocate_payment(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<PaymentId, Vec<AllocationInput>>,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self.owner.allocate_payment(
            request.id,
            request.expected_revision,
            &request.request,
            Some(&key),
            confirmation(order),
        )?;
        let settlements = applied(outcome)?;
        self.finished(
            OperationId::PaymentAllocate,
            settlement_refs(settlements.iter()),
        )
    }

    fn allocate_refund(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<RefundId, Vec<AllocationInput>>,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self.owner.allocate_refund(
            request.id,
            request.expected_revision,
            &request.request,
            Some(&key),
            confirmation(order),
        )?;
        let settlements = applied(outcome)?;
        self.finished(
            OperationId::RefundAllocate,
            settlement_refs(settlements.iter()),
        )
    }

    fn record_adjustment(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &NewAdjustment,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self
            .owner
            .record_adjustment(request, Some(&key), confirmation(order))?;
        let settlement = applied(outcome)?;
        self.finished(
            OperationId::AdjustmentRecord,
            settlement_refs(std::iter::once(&settlement)),
        )
    }

    fn commit_invoice_batch(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &InvoiceBatchRequest,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self
            .owner
            .commit_invoice_batch(request, &key, confirmation(order))?;
        let report = applied(outcome)?;
        let record = reference(RecordKind::Batch, report.id.0, &report.code, None);
        self.finished(OperationId::BatchInvoiceCommit, vec![record])
    }

    fn commit_payment_batch(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &PaymentBatchRequest,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self
            .owner
            .commit_payment_batch(request, &key, confirmation(order))?;
        let report = applied(outcome)?;
        let record = reference(RecordKind::Batch, report.id.0, &report.code, None);
        self.finished(OperationId::BatchPaymentCommit, vec![record])
    }
}

impl OtherActions for OwnerActions<'_> {
    fn update_price(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<PriceId, PricePatch>,
    ) -> Result<ProposalResult> {
        let outcome = self.owner.update_price(
            request.id,
            request.expected_revision,
            &request.request,
            confirmation(order),
        )?;
        let price = applied(outcome)?;
        self.finished(
            OperationId::PriceUpdate,
            vec![plain(RecordKind::Price, price.id.0)],
        )
    }

    fn copy_prices(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &CopyPrices,
    ) -> Result<ProposalResult> {
        let key = key_of(order)?;
        let outcome = self
            .owner
            .copy_prices_to_client(request, Some(&key), confirmation(order))?;
        let records = applied(outcome)?
            .iter()
            .map(|price| plain(RecordKind::Price, price.id.0))
            .collect();
        self.finished(OperationId::PriceCopyToClient, records)
    }

    fn archive_client(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<ClientId>,
    ) -> Result<ProposalResult> {
        let outcome = self.owner.archive_client(
            request.id,
            request.expected_revision,
            confirmation(order),
        )?;
        let client = applied(outcome)?;
        let record = reference(RecordKind::Client, client.id.0, &client.code, None);
        self.finished(OperationId::ClientArchive, vec![record])
    }

    fn cancel_project(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<ProjectId>,
    ) -> Result<ProposalResult> {
        let outcome = self.owner.cancel_project(
            request.id,
            request.expected_revision,
            confirmation(order),
        )?;
        let project = applied(outcome)?;
        let record = reference(RecordKind::Project, project.id.0, &project.code, None);
        self.finished(OperationId::ProjectCancel, vec![record])
    }

    fn cancel_job(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<JobId>,
    ) -> Result<ProposalResult> {
        let outcome =
            self.owner
                .cancel_job(request.id, request.expected_revision, confirmation(order))?;
        let job = applied(outcome)?;
        let record = reference(RecordKind::Job, job.id.0, &job.code, None);
        self.finished(OperationId::JobCancel, vec![record])
    }
}
