//! Money received. The argument shapes are those of the refunds too.

use wl_backend_api::{
    AllocationInput, BackendError, BusinessBackend, CashQuery, ClientId, LegacyPaymentId,
    NewCashMovement, PaymentId, RecordId,
};

use crate::args::{Confirmation, ConfirmedCreate, Key, Paging, Reverse, Target, Update, record_id};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Payments {
    List(List) => PaymentList,
    Show(Target) => PaymentGet,
    Record(ConfirmedCreate) => PaymentRecord,
    /// Put money not yet allocated on documents.
    Allocate(Allocate) => PaymentAllocate,
    Reverse(Reverse) => PaymentReverse,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    #[command(flatten)]
    pub page: Paging,
}

impl List {
    pub fn query(&self) -> CashQuery {
        CashQuery {
            client: self.client.map(ClientId),
        }
    }
}

/// The `--input` file is a JSON array of allocations.
#[derive(Debug, clap::Args)]
pub struct Allocate {
    #[command(flatten)]
    pub update: Update,
    #[command(flatten)]
    pub key: Key,
    #[command(flatten)]
    pub confirmation: Confirmation,
}

impl Allocate {
    pub fn allocations(&self) -> Result<Vec<AllocationInput>, Failure> {
        self.update
            .input
            .load(|bytes| serde_json::from_slice(bytes))
    }
}

pub fn run<B: BusinessBackend>(backend: &B, action: Payments) -> Result<Reply, Failure> {
    match action {
        Payments::List(list) => {
            let query = list.query();
            Reply::of(&backend.list_payments(&query, &list.page.request())?)
        }
        Payments::Show(target) => show(backend, target.id),
        Payments::Record(record) => {
            let request: NewCashMovement = record
                .create
                .input
                .load(|bytes| serde_json::from_slice(bytes))?;
            let key = record.create.key.key();
            let execution = record.confirmation.execution();
            Reply::of(&backend.record_payment(&request, key.as_ref(), execution)?)
        }
        Payments::Allocate(allocate) => {
            let allocations = allocate.allocations()?;
            let id = PaymentId(allocate.update.record.target.id);
            let revision = allocate.update.record.expected_revision;
            let key = allocate.key.key();
            let execution = allocate.confirmation.execution();
            Reply::of(&backend.allocate_payment(
                id,
                revision,
                &allocations,
                key.as_ref(),
                execution,
            )?)
        }
        Payments::Reverse(reverse) => {
            let (record, reversal, execution) = reverse.into_parts();
            let id = PaymentId(record.target.id);
            let revision = record.expected_revision;
            Reply::of(&backend.reverse_payment(id, revision, &reversal, execution)?)
        }
    }
}

/// A payment of before M4 is read by its own operation.
fn show<B: BusinessBackend>(backend: &B, id: RecordId) -> Result<Reply, Failure> {
    match backend.payment(PaymentId(id)) {
        Err(BackendError::NotFound) => Reply::of(&backend.legacy_payment(LegacyPaymentId(id))?),
        found => Reply::of(&found?),
    }
}
