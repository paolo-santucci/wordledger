//! Money paid back: the commands of the payments, on refunds.

use wl_backend_api::{BusinessBackend, NewCashMovement, RefundId};

use crate::args::{ConfirmedCreate, Reverse, Target};
use crate::commands::payments::{Allocate, List};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Refunds {
    List(List) => RefundList,
    Show(Target) => RefundGet,
    Record(ConfirmedCreate) => RefundRecord,
    /// Put money not yet allocated on credit notes.
    Allocate(Allocate) => RefundAllocate,
    Reverse(Reverse) => RefundReverse,
});

pub fn run<B: BusinessBackend>(backend: &B, action: Refunds) -> Result<Reply, Failure> {
    match action {
        Refunds::List(list) => {
            let query = list.query();
            Reply::of(&backend.list_refunds(&query, &list.page.request())?)
        }
        Refunds::Show(target) => Reply::of(&backend.refund(RefundId(target.id))?),
        Refunds::Record(record) => {
            let request: NewCashMovement = record
                .create
                .input
                .load(|bytes| serde_json::from_slice(bytes))?;
            let key = record.create.key.key();
            let execution = record.confirmation.execution();
            Reply::of(&backend.record_refund(&request, key.as_ref(), execution)?)
        }
        Refunds::Allocate(allocate) => {
            let allocations = allocate.allocations()?;
            let id = RefundId(allocate.update.record.target.id);
            let revision = allocate.update.record.expected_revision;
            let key = allocate.key.key();
            let execution = allocate.confirmation.execution();
            Reply::of(&backend.allocate_refund(
                id,
                revision,
                &allocations,
                key.as_ref(),
                execution,
            )?)
        }
        Refunds::Reverse(reverse) => {
            let (record, reversal, execution) = reverse.into_parts();
            let id = RefundId(record.target.id);
            let revision = record.expected_revision;
            Reply::of(&backend.reverse_refund(id, revision, &reversal, execution)?)
        }
    }
}
