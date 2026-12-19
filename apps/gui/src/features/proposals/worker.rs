//! The proposal reads and decisions, run on the worker thread. Whether a
//! proposal can be approved or executed is the backend's answer; nothing here
//! derives it.

use wl_backend_api::{
    CancelToken, Cursor, OperationStage, Page, PageRequest, ProgressSink, ProposalAdmin,
    ProposalBackend, ProposalId, ProposalOutcome, ProposalQuery, ProposalReview, ProposalState,
    ProposalView,
};

use crate::messages::Failure;

/// What the views ask for. Only the last three write.
#[derive(Debug)]
pub enum Request {
    List {
        state: Option<ProposalState>,
        cursor: Option<Cursor>,
    },
    /// The stored plan beside a fresh one.
    Review(ProposalId),
    /// Each at the revision last read.
    Approve {
        id: ProposalId,
        revision: i64,
    },
    Reject {
        id: ProposalId,
        revision: i64,
    },
    Execute {
        id: ProposalId,
        revision: i64,
    },
}

/// What the backend answered.
pub enum Reply {
    Proposals(Page<ProposalView>),
    Review(Box<ProposalReview>),
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Approved(Box<ProposalView>),
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Rejected(Box<ProposalView>),
    Outcome(Box<ProposalOutcome>),
}

/// An execution reports no stages of its own to this window.
struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

pub fn handle(
    backend: &impl ProposalBackend,
    admin: &impl ProposalAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List { state, cursor } => {
            let query = ProposalQuery {
                state,
                source: None,
                page: PageRequest {
                    limit: None,
                    cursor,
                },
            };
            Reply::Proposals(backend.list_proposals(&query)?)
        }
        Request::Review(id) => Reply::Review(Box::new(admin.review_proposal(id)?)),
        Request::Approve { id, revision } => {
            Reply::Approved(Box::new(admin.approve_proposal(id, revision)?))
        }
        Request::Reject { id, revision } => {
            Reply::Rejected(Box::new(admin.reject_proposal(id, revision)?))
        }
        Request::Execute { id, revision } => {
            // Only the owner's choice runs it; a cancel is never requested from here.
            let cancel = CancelToken::default();
            let outcome = admin.execute_proposal(id, revision, &cancel, &Silent)?;
            Reply::Outcome(Box::new(outcome))
        }
    })
}
