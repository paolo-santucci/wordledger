//! What the owner can ask of the proposals module.

use wl_backend_api::{ProposalId, ProposalState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Narrows the inbox to one state, or with `None` shows every one.
    Filter(Option<ProposalState>),
    /// Opens the review of this proposal (Enter or a double click).
    Open(ProposalId),
    /// Reads the inbox again.
    Retry,
    More,
    /// Sent only when the backend review says the proposal can be executed.
    Approve,
    Reject,
    /// Also the retry of an execution that failed on its own payload.
    Execute,
    /// Closes the outcome shown.
    Dismiss,
}
