//! Invoice drafts and payments made many at once. A commit answers one object
//! with the outcome of each item.

use wl_backend_api::{
    BatchId, BusinessBackend, IdempotencyKey, InvoiceBatchRequest, PaymentBatchRequest,
};

use crate::args::{Confirmation, InputFile, Target};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Batch {
    #[command(subcommand)]
    Invoices(Invoices),
    #[command(subcommand)]
    Payments(Payments),
    Show(Target) => BatchGet,
});

subcommands!(Invoices {
    Preview(InputFile) => BatchInvoicePreview,
    Commit(Commit) => BatchInvoiceCommit,
});

subcommands!(Payments {
    Preview(InputFile) => BatchPaymentPreview,
    Commit(Commit) => BatchPaymentCommit,
});

/// The key is required: repeating the command resumes the same run.
#[derive(Debug, clap::Args)]
pub struct Commit {
    #[command(flatten)]
    input: InputFile,
    #[arg(long, value_name = "KEY")]
    idempotency_key: String,
    #[command(flatten)]
    confirmation: Confirmation,
}

pub fn run<B: BusinessBackend>(backend: &B, action: Batch) -> Result<Reply, Failure> {
    match action {
        Batch::Invoices(action) => invoices(backend, action),
        Batch::Payments(action) => payments(backend, action),
        Batch::Show(target) => Reply::of(&backend.batch(BatchId(target.id))?),
    }
}

fn invoices<B: BusinessBackend>(backend: &B, action: Invoices) -> Result<Reply, Failure> {
    match action {
        Invoices::Preview(input) => {
            let request: InvoiceBatchRequest = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.preview_invoice_batch(&request)?)
        }
        Invoices::Commit(commit) => {
            let request: InvoiceBatchRequest =
                commit.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = IdempotencyKey(commit.idempotency_key);
            let execution = commit.confirmation.execution();
            Reply::of(&backend.commit_invoice_batch(&request, &key, execution)?)
        }
    }
}

fn payments<B: BusinessBackend>(backend: &B, action: Payments) -> Result<Reply, Failure> {
    match action {
        Payments::Preview(input) => {
            let request: PaymentBatchRequest = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.preview_payment_batch(&request)?)
        }
        Payments::Commit(commit) => {
            let request: PaymentBatchRequest =
                commit.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = IdempotencyKey(commit.idempotency_key);
            let execution = commit.confirmation.execution();
            Reply::of(&backend.commit_payment_batch(&request, &key, execution)?)
        }
    }
}
