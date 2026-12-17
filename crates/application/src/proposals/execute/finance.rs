//! Execution of the nine financial targets: invoice and credit note issue,
//! payment and refund record, their allocations, adjustment record and the
//! invoice and payment batch commits (FR-11, FR-13, NFR-M6-05).
//!
//! The order is that of AD-26 and ends in the transaction of
//! [`ProposalStore::mark_executed_in_tx`]: the stored state is approved, it is
//! not expired, the dataset instance, the source's mode and policy revision and
//! the record revisions are those the proposal was prepared against, and a fresh
//! dry run gives the digest that was stored. Only then is the use case called,
//! once, with the token of that fresh dry run and the key `proposal:<id>`.
//!
//! # The execution seam
//!
//! The finance use cases open their own transaction on a generic
//! [`BusinessStore`], and the finance transaction traits (invoices, cash,
//! ledger, numbering, batches) are generic associated types of that store, so a
//! `&mut dyn BusinessTx` cannot reach them. [`FinanceActions`] is the object-safe
//! seam: the composition implements each method by running the named use case
//! with `Execution::Confirm(order.plan)` and `order.idempotency_key` in `tx`
//! (its transaction-bound runner), so that the business write and the
//! `executed` transition commit or fail together. The key makes a second attempt
//! after a failed commit replay the first result instead of writing twice.
//! Nothing in this module opens a second transaction.

use wl_backend_api::{
    AllocationInput, BackendError, CreditNoteId, ErrorCode, IdempotencyKey, InvoiceBatchRequest,
    InvoiceId, IssueCreditNote, IssueInvoice, NewAdjustment, NewCashMovement, PaymentBatchRequest,
    PaymentId, ProposalId, ProposalOutcome, ProposalResult, ProposedAction, RefundId, Result,
    Revised, RuleViolation, StaleReason,
};
use wl_domain::proposal::ProposalState;

use super::Module;
use crate::proposals::{ExecutionOrder, ProposalService, decode_payload, encode_payload};
use crate::{BusinessTx, Fingerprinter};

pub(super) const MODULE: Module = Module::Finance;

/// The use cases of the nine targets, each applied in `tx` with the confirmation
/// in `order`: `order.plan` as `Execution::Confirm` and `order.idempotency_key`. The
/// result names the operation of `order.action`.
pub trait FinanceActions {
    /// `invoices::issue` (or `issue_documented`, as the graphical action does)
    fn issue_invoice(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<InvoiceId, IssueInvoice>,
    ) -> Result<ProposalResult>;
    /// `credits::issue` (or `issue_documented`)
    fn issue_credit_note(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<CreditNoteId, IssueCreditNote>,
    ) -> Result<ProposalResult>;
    /// `cash::record_payment`
    fn record_payment(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &NewCashMovement,
    ) -> Result<ProposalResult>;
    /// `cash::record_refund`
    fn record_refund(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &NewCashMovement,
    ) -> Result<ProposalResult>;
    /// `settlement::allocate_payment`
    fn allocate_payment(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<PaymentId, Vec<AllocationInput>>,
    ) -> Result<ProposalResult>;
    /// `settlement::allocate_refund`
    fn allocate_refund(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<RefundId, Vec<AllocationInput>>,
    ) -> Result<ProposalResult>;
    /// `settlement::adjust`
    fn record_adjustment(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &NewAdjustment,
    ) -> Result<ProposalResult>;
    /// `batch::commit_invoices`
    fn commit_invoice_batch(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &InvoiceBatchRequest,
    ) -> Result<ProposalResult>;
    /// `batch::commit_payments`
    fn commit_payment_batch(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &PaymentBatchRequest,
    ) -> Result<ProposalResult>;
}

/// Executes the approved proposal `id` if it targets one of the nine. Stale and
/// expired are outcomes and write nothing. A refusal by the use case (or by the
/// fresh dry run) is `Failed`: the proposal stays approved and keeps the code.
pub fn execute_finance<F: Fingerprinter>(
    service: &ProposalService<'_, F>,
    actions: &dyn FinanceActions,
    id: ProposalId,
    expected_revision: i64,
) -> Result<ProposalOutcome> {
    let record = service.store.get(id)?;
    if record.revision != expected_revision {
        return Err(BackendError::Conflict);
    }
    let effective = service.effective(&record)?;
    match effective.state {
        ProposalState::Approved => {}
        ProposalState::Expired => return Ok(ProposalOutcome::Expired),
        ProposalState::Stale => {
            let reason = effective.reason.ok_or(BackendError::DatasetDamaged)?;
            return Ok(ProposalOutcome::Stale(reason));
        }
        ProposalState::Prepared | ProposalState::Rejected | ProposalState::Executed => {
            return Err(BackendError::Rule(RuleViolation::InvalidTransition));
        }
    }
    let prepared = &record.prepared;
    let action = decode_payload(&prepared.payload)?;
    let intact = encode_payload(&action, service.fingerprinter)?.sha256 == prepared.payload_sha256
        && action.target() == prepared.kind;
    if !intact {
        return Err(BackendError::DatasetDamaged);
    }
    if !is_financial(&action) {
        return Err(BackendError::Unsupported);
    }
    let fresh = match service.dry_runner.dry_run(&action) {
        Ok(fresh) => fresh,
        Err(cause) => return failed(service, id, expected_revision, cause),
    };
    if fresh.plan_sha256 != prepared.plan_sha256 {
        return Ok(ProposalOutcome::Stale(StaleReason::PlanChanged));
    }
    let order = ExecutionOrder {
        action,
        plan: fresh.plan.token,
        idempotency_key: IdempotencyKey(format!("proposal:{}", id.0)),
    };
    apply_in_transaction(service, actions, id, expected_revision, &order)
}

/// Runs the use case inside the transaction that marks the proposal executed.
fn apply_in_transaction<F>(
    service: &ProposalService<'_, F>,
    actions: &dyn FinanceActions,
    id: ProposalId,
    expected_revision: i64,
    order: &ExecutionOrder,
) -> Result<ProposalOutcome> {
    let mut applied = None;
    let mut refusal = None;
    let marked =
        service
            .store
            .mark_executed_in_tx(
                id,
                expected_revision,
                service.clock.now(),
                &mut |tx| match apply(actions, tx, order) {
                    Ok(result) => {
                        applied = Some(result.clone());
                        Ok(result)
                    }
                    Err(cause) => {
                        refusal = Some(cause);
                        Err(cause)
                    }
                },
            );
    match (marked, refusal) {
        (Ok(_), _) => applied
            .map(ProposalOutcome::Executed)
            .ok_or(BackendError::Storage),
        (Err(_), Some(BackendError::PlanStale)) => {
            Ok(ProposalOutcome::Stale(StaleReason::PlanChanged))
        }
        (Err(_), Some(cause)) => failed(service, id, expected_revision, cause),
        (Err(cause), None) => Err(cause),
    }
}

fn failed<F>(
    service: &ProposalService<'_, F>,
    id: ProposalId,
    expected_revision: i64,
    cause: BackendError,
) -> Result<ProposalOutcome> {
    let code = ErrorCode::of(cause);
    service.store.record_failure(id, expected_revision, &code)?;
    Ok(ProposalOutcome::Failed(code))
}

/// Whether this module executes the target. No wildcard: a new variant does not
/// compile until it is placed here and in [`apply`].
fn is_financial(action: &ProposedAction) -> bool {
    use ProposedAction as A;
    match action {
        A::InvoiceIssue(_)
        | A::CreditNoteIssue(_)
        | A::PaymentRecord(_)
        | A::RefundRecord(_)
        | A::PaymentAllocate(_)
        | A::RefundAllocate(_)
        | A::AdjustmentRecord(_)
        | A::BatchInvoiceCommit(_)
        | A::BatchPaymentCommit(_) => true,
        A::PriceUpdate(_)
        | A::PriceCopyToClient(_)
        | A::ClientArchive(_)
        | A::ProjectCancel(_)
        | A::JobCancel(_) => false,
    }
}

fn apply(
    actions: &dyn FinanceActions,
    tx: &mut dyn BusinessTx,
    order: &ExecutionOrder,
) -> Result<ProposalResult> {
    use ProposedAction as A;
    let result = match &order.action {
        A::InvoiceIssue(request) => actions.issue_invoice(tx, order, request),
        A::CreditNoteIssue(request) => actions.issue_credit_note(tx, order, request),
        A::PaymentRecord(request) => actions.record_payment(tx, order, request),
        A::RefundRecord(request) => actions.record_refund(tx, order, request),
        A::PaymentAllocate(request) => actions.allocate_payment(tx, order, request),
        A::RefundAllocate(request) => actions.allocate_refund(tx, order, request),
        A::AdjustmentRecord(request) => actions.record_adjustment(tx, order, request),
        A::BatchInvoiceCommit(request) => actions.commit_invoice_batch(tx, order, request),
        A::BatchPaymentCommit(request) => actions.commit_payment_batch(tx, order, request),
        A::PriceUpdate(_)
        | A::PriceCopyToClient(_)
        | A::ClientArchive(_)
        | A::ProjectCancel(_)
        | A::JobCancel(_) => Err(BackendError::Unsupported),
    }?;
    if result.operation == order.action.target() {
        Ok(result)
    } else {
        Err(BackendError::Storage)
    }
}

// The routes the dispatch table in `mod.rs` still names. They answer before
// any port is reachable; [`execute_finance`] is the real entry.

pub(super) fn invoice_issue(_: &Revised<InvoiceId, IssueInvoice>) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn credit_note_issue(
    _: &Revised<CreditNoteId, IssueCreditNote>,
) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn payment_record(_: &NewCashMovement) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn refund_record(_: &NewCashMovement) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn payment_allocate(
    _: &Revised<PaymentId, Vec<AllocationInput>>,
) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn refund_allocate(
    _: &Revised<RefundId, Vec<AllocationInput>>,
) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn adjustment_record(_: &NewAdjustment) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn batch_invoice_commit(_: &InvoiceBatchRequest) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn batch_payment_commit(_: &PaymentBatchRequest) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

#[cfg(test)]
mod tests;
