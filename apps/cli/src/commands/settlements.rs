//! Postings against documents, and the non-cash adjustments.

use wl_backend_api::{BusinessBackend, NewAdjustment, SettlementId, SettlementProposal};

use crate::args::{ConfirmedCreate, InputFile, Reverse, Target};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Settlements {
    Show(Target) => SettlementGet,
    /// Compute a posting without storing it.
    Simulate(InputFile) => SettlementSimulate,
    Reverse(Reverse) => SettlementReverse,
});

subcommands!(Adjustments {
    Record(ConfirmedCreate) => AdjustmentRecord,
});

pub fn run<B: BusinessBackend>(backend: &B, action: Settlements) -> Result<Reply, Failure> {
    match action {
        Settlements::Show(target) => Reply::of(&backend.settlement(SettlementId(target.id))?),
        Settlements::Simulate(input) => {
            let proposal: SettlementProposal = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.simulate_settlement(&proposal)?)
        }
        Settlements::Reverse(reverse) => {
            let (record, reversal, execution) = reverse.into_parts();
            let id = SettlementId(record.target.id);
            let revision = record.expected_revision;
            Reply::of(&backend.reverse_settlement(id, revision, &reversal, execution)?)
        }
    }
}

pub fn adjustments<B: BusinessBackend>(backend: &B, action: Adjustments) -> Result<Reply, Failure> {
    match action {
        Adjustments::Record(record) => {
            let request: NewAdjustment = record
                .create
                .input
                .load(|bytes| serde_json::from_slice(bytes))?;
            let key = record.create.key.key();
            let execution = record.confirmation.execution();
            Reply::of(&backend.record_adjustment(&request, key.as_ref(), execution)?)
        }
    }
}
