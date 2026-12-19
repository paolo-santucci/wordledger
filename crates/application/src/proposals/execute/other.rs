//! Execution of the five non-financial targets: price update, price copy to a
//! client, client archive, project cancel and job cancel (FR-11, FR-13).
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
//! The use cases of `pricing`, `crm`, `projects` and `work` open their own
//! transaction on a generic `BusinessStore`, while the proposal store hands the
//! work a `&mut dyn BusinessTx`, which cannot reach the generic transaction
//! traits those use cases need. [`OtherActions`] is the object-safe seam: the
//! composition implements each method by running the named use case with
//! `Execution::Confirm(order.plan)` inside `tx` (its transaction-bound runner),
//! so that the business write and the `executed` transition commit or fail
//! together. Nothing in this module can open a second transaction.

use wl_backend_api::{
    BackendError, ClientId, CopyPrices, ErrorCode, IdempotencyKey, JobId, PriceId, PricePatch,
    ProjectId, ProposalId, ProposalOutcome, ProposalResult, ProposedAction, RecordTarget, Result,
    Revised, RuleViolation, StaleReason,
};
use wl_domain::proposal::ProposalState;

use super::Module;
use crate::proposals::{ExecutionOrder, ProposalService, decode_payload, encode_payload};
use crate::{BusinessTx, Fingerprinter};

pub(super) const MODULE: Module = Module::Other;

/// The use cases of the five targets, each applied in `tx` with the confirmation
/// in `order`: `order.plan` as `Execution::Confirm` and, where the use case is
/// keyed, `order.idempotency_key`. The result names the operation of
/// `order.action`.
pub trait OtherActions {
    /// `pricing::update_price`
    fn update_price(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<PriceId, PricePatch>,
    ) -> Result<ProposalResult>;
    /// `pricing::copy_prices_to_client`
    fn copy_prices(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &CopyPrices,
    ) -> Result<ProposalResult>;
    /// `crm::archive_client`
    fn archive_client(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<ClientId>,
    ) -> Result<ProposalResult>;
    /// `projects::cancel_project`
    fn cancel_project(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<ProjectId>,
    ) -> Result<ProposalResult>;
    /// `work::cancel_job`
    fn cancel_job(
        &self,
        tx: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<JobId>,
    ) -> Result<ProposalResult>;
}

/// Executes the approved proposal `id` if it targets one of the five. Stale and
/// expired are outcomes and write nothing. A refusal by the use case (or by the
/// fresh dry run) is `Failed`: the proposal stays approved and keeps the code.
pub fn execute_other<F: Fingerprinter>(
    service: &ProposalService<'_, F>,
    actions: &dyn OtherActions,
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
        _ => return Err(BackendError::Rule(RuleViolation::InvalidTransition)),
    }
    let prepared = &record.prepared;
    let action = decode_payload(&prepared.payload)?;
    let intact = encode_payload(&action, service.fingerprinter)?.sha256 == prepared.payload_sha256
        && action.target() == prepared.kind;
    if !intact {
        return Err(BackendError::DatasetDamaged);
    }
    if !is_mine(&action) {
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
    actions: &dyn OtherActions,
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
fn is_mine(action: &ProposedAction) -> bool {
    use ProposedAction as A;
    match action {
        A::PriceUpdate(_)
        | A::PriceCopyToClient(_)
        | A::ClientArchive(_)
        | A::ProjectCancel(_)
        | A::JobCancel(_) => true,
        A::InvoiceIssue(_)
        | A::CreditNoteIssue(_)
        | A::PaymentRecord(_)
        | A::RefundRecord(_)
        | A::PaymentAllocate(_)
        | A::RefundAllocate(_)
        | A::AdjustmentRecord(_)
        | A::BatchInvoiceCommit(_)
        | A::BatchPaymentCommit(_) => false,
    }
}

fn apply(
    actions: &dyn OtherActions,
    tx: &mut dyn BusinessTx,
    order: &ExecutionOrder,
) -> Result<ProposalResult> {
    use ProposedAction as A;
    let result = match &order.action {
        A::PriceUpdate(request) => actions.update_price(tx, order, request),
        A::PriceCopyToClient(request) => actions.copy_prices(tx, order, request),
        A::ClientArchive(request) => actions.archive_client(tx, order, request),
        A::ProjectCancel(request) => actions.cancel_project(tx, order, request),
        A::JobCancel(request) => actions.cancel_job(tx, order, request),
        A::InvoiceIssue(_)
        | A::CreditNoteIssue(_)
        | A::PaymentRecord(_)
        | A::RefundRecord(_)
        | A::PaymentAllocate(_)
        | A::RefundAllocate(_)
        | A::AdjustmentRecord(_)
        | A::BatchInvoiceCommit(_)
        | A::BatchPaymentCommit(_) => Err(BackendError::Unsupported),
    }?;
    if result.operation == order.action.target() {
        Ok(result)
    } else {
        Err(BackendError::Storage)
    }
}

// The routes the dispatch table in `mod.rs` still names. They answer before
// any port is reachable; [`execute_other`] is the real entry.

pub(super) fn price_update(_: &Revised<PriceId, PricePatch>) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn price_copy_to_client(_: &CopyPrices) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn client_archive(_: &RecordTarget<ClientId>) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn project_cancel(_: &RecordTarget<ProjectId>) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

pub(super) fn job_cancel(_: &RecordTarget<JobId>) -> Result<ProposalResult> {
    Err(BackendError::Unsupported)
}

#[cfg(test)]
mod tests;
