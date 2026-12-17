//! Action proposals (AD-25): the ports a proposal needs and the execution
//! dispatch. The stubs below are owned by later tasks; this file is not.

mod codec;
mod effective;
pub mod execute;
mod ports;
mod prepare;

pub use codec::{Canonical, MAX_PAYLOAD_BYTES, decode_payload, encode_payload};
pub use effective::Effective;
pub use prepare::ProposalService;

pub use ports::{
    DryRun, DryRunner, ExecutionOrder, Executor, NewProposal, PolicySource, ProposalRecord,
    ProposalStore, RevisionLookup, StateChange,
};

#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod tests;
