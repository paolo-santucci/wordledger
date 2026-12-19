//! What the owner can ask of the proposals module.

use wl_backend_api::ProposalState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Narrows the inbox to one state, or with `None` shows every one.
    Filter(Option<ProposalState>),
    /// Opens the review of the listed row.
    Select(usize),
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
