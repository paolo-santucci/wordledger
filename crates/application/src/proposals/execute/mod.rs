//! Routes each of the 14 proposal targets to the module that executes it.
//! The match is exhaustive and has no wildcard arm: a new `ProposedAction`
//! variant does not compile until it is routed here.

pub(super) mod finance;
pub(super) mod other;

pub use finance::{FinanceActions, execute_finance};
pub use other::{OtherActions, execute_other};

use wl_backend_api::{ProposalResult, ProposedAction, Result};

/// The module that executes a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Finance,
    Other,
}

/// The module that took an action and what it returned.
#[derive(Debug)]
pub struct Routed {
    pub module: Module,
    pub result: Result<ProposalResult>,
}

pub fn dispatch(action: &ProposedAction) -> Routed {
    use ProposedAction as A;
    let finance = |result| Routed {
        module: finance::MODULE,
        result,
    };
    let other = |result| Routed {
        module: other::MODULE,
        result,
    };
    match action {
        A::InvoiceIssue(request) => finance(finance::invoice_issue(request)),
        A::CreditNoteIssue(request) => finance(finance::credit_note_issue(request)),
        A::PaymentRecord(request) => finance(finance::payment_record(request)),
        A::RefundRecord(request) => finance(finance::refund_record(request)),
        A::PaymentAllocate(request) => finance(finance::payment_allocate(request)),
        A::RefundAllocate(request) => finance(finance::refund_allocate(request)),
        A::AdjustmentRecord(request) => finance(finance::adjustment_record(request)),
        A::BatchInvoiceCommit(request) => finance(finance::batch_invoice_commit(request)),
        A::BatchPaymentCommit(request) => finance(finance::batch_payment_commit(request)),
        A::PriceUpdate(request) => other(other::price_update(request)),
        A::PriceCopyToClient(request) => other(other::price_copy_to_client(request)),
        A::ClientArchive(request) => other(other::client_archive(request)),
        A::ProjectCancel(request) => other(other::project_cancel(request)),
        A::JobCancel(request) => other(other::job_cancel(request)),
    }
}
