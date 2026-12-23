//! What the proposals module has loaded and decided. Every figure and every
//! "executable" answer is the backend's; a reply counts only for the latest
//! request of its kind.

use wl_backend_api::{
    BackendError, ColumnId, ErrorCode, Page, ProposalId, ProposalOutcome, ProposalResult,
    ProposalReview, ProposalState, ProposalView, StaleReason,
};

use super::intent::Intent;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::messages::Failure;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::paged::{PagedList, Remote};
use crate::worker::{Command, RequestTag};

const LIST: &str = "proposals_list";
const REVIEW: &str = "proposals_review";
const DECIDE: &str = "proposals_decide";

/// Id, catalogue context and width of each column; the widths add up to 750pt.
pub(super) const COLUMNS: [(&str, &str, u16); 5] = [
    ("action", "proposals.column.action", 180),
    ("target", "proposals.column.target", 150),
    ("origin", "proposals.column.origin", 100),
    ("created", "proposals.column.created", 180),
    ("state", "proposals.column.state", 140),
];
const MIN_WIDTH: u16 = 96;

pub(super) fn column_id(id: &str) -> ColumnId {
    ColumnId::new(id).unwrap_or_else(|| unreachable!("{id} is a valid column identifier"))
}

/// Selection, cursor and column layout of the inbox, by proposal id.
pub(super) struct Inbox(pub(super) GridCore<ProposalId>);

impl Default for Inbox {
    fn default() -> Self {
        let columns = COLUMNS.map(|(id, _, width)| ColumnDef {
            id: column_id(id),
            min_width: MIN_WIDTH,
            default_width: width,
        });
        let core = GridCore::new(columns.into(), SelectionMode::Single);
        Self(core.unwrap_or_else(|_| unreachable!("the inbox columns are a valid catalogue")))
    }
}

/// How a decision or an execution ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Approved,
    Rejected,
    Executed(ProposalResult),
    /// What the proposal was made of changed; the reason code is kept.
    Stale(StaleReason),
    Expired,
    /// The business refused it; the proposal stays approved.
    Failed(ErrorCode),
    /// The request itself did not go through.
    Refused(Failure),
}

impl Verdict {
    /// A stale, expired or executed proposal cannot run again. A business
    /// failure may be retried on the identical payload (AD-26), and so may a
    /// request that did not reach the backend, but not one that lost a race.
    pub fn can_retry(&self) -> bool {
        match self {
            Self::Failed(_) => true,
            Self::Refused(failure) => !matches!(
                failure,
                Failure::Backend(BackendError::Conflict | BackendError::PlanStale)
            ),
            _ => false,
        }
    }
}

/// The verdict and the proposal it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub id: ProposalId,
    pub verdict: Verdict,
}

/// The modules whose records an execution may have changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stale {
    pub finance: bool,
    pub clients: bool,
    pub jobs: bool,
}

#[derive(Default)]
pub struct Model {
    pub list: PagedList<ProposalView>,
    /// The state the inbox is narrowed to.
    pub filter: Option<ProposalState>,
    pub(super) grid: Inbox,
    /// A following page is on its way.
    pub(super) paging: bool,
    /// The proposal whose review takes the page.
    pub(super) open: Option<ProposalId>,
    review: Remote<Box<ProposalReview>>,
    /// The decision or execution on its way.
    deciding: Option<(RequestTag, ProposalId)>,
    pub verdict: Option<Judged>,
    stale: Stale,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        // A reply of the wrong kind is a failure of the worker, never data.
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let result = result.and_then(|reply| match reply {
                    Reply::Proposals(page) => Ok(page),
                    _ => Err(wrong),
                });
                self.accept_page(tag, result);
            }
            REVIEW => {
                let result = result.and_then(|reply| match reply {
                    Reply::Review(review) => Ok(review),
                    _ => Err(wrong),
                });
                self.review.accept(tag, result);
            }
            DECIDE => self.apply_decision(tag, result),
            _ => {}
        }
    }

    /// Ids that are no longer loaded leave the selection and the cursor.
    fn accept_page(&mut self, tag: RequestTag, page: Result<Page<ProposalView>, Failure>) {
        if !self.list.accept(tag, page) {
            return;
        }
        self.paging = false;
        // After a failure or a cursor mismatch there is no new page to compare.
        if self.list.failure().is_some() || self.list.needs_load() {
            return;
        }
        let ids: Vec<_> = self.list.rows().iter().map(|row| row.id).collect();
        self.grid.0.loaded(&ids, self.list.total());
    }

    fn apply_decision(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some((pending, id)) = self.deciding else {
            return;
        };
        if pending != tag {
            return;
        }
        self.deciding = None;
        let verdict = match result {
            Ok(Reply::Approved(_)) => Verdict::Approved,
            Ok(Reply::Rejected(_)) => Verdict::Rejected,
            Ok(Reply::Outcome(outcome)) => self.outcome(*outcome),
            Ok(_) => Verdict::Refused(Failure::BackendUnavailable),
            Err(failure) => Verdict::Refused(failure),
        };
        self.verdict = Some(Judged { id, verdict });
        self.reload();
    }

    fn outcome(&mut self, outcome: ProposalOutcome) -> Verdict {
        match outcome {
            ProposalOutcome::Executed(result) => {
                self.stale = Stale {
                    finance: true,
                    clients: true,
                    jobs: true,
                };
                Verdict::Executed(result)
            }
            ProposalOutcome::Stale(reason) => Verdict::Stale(reason),
            ProposalOutcome::Expired => Verdict::Expired,
            ProposalOutcome::Failed(code) => Verdict::Failed(code),
        }
    }

    /// The modules to read again, once: the window marks them.
    pub fn take_stale(&mut self) -> Stale {
        std::mem::take(&mut self.stale)
    }

    /// A new activation epoch: nothing in flight or kept is of this dataset.
    pub fn invalidate(&mut self) {
        let filter = self.filter;
        *self = Self {
            filter,
            ..Self::default()
        };
    }

    /// The inbox is read again and an open review closes, back to its row.
    pub fn reload(&mut self) {
        self.list.invalidate();
        self.paging = false;
        if self.open.take().is_some() {
            self.grid.0.reveal_cursor_on_return();
        }
        self.review.invalidate();
    }

    #[cfg(test)]
    pub fn selected(&self) -> Option<ProposalId> {
        self.grid.0.selection().ids().next().copied()
    }

    #[cfg(test)]
    pub fn cursor(&self) -> Option<ProposalId> {
        self.grid.0.cursor().copied()
    }

    /// The review of the open proposal, once it is read.
    pub fn review(&self) -> Option<&ProposalReview> {
        self.review.value().map(|review| &**review)
    }

    pub fn review_failure(&self) -> Option<Failure> {
        self.review.failure()
    }

    pub fn is_deciding(&self) -> bool {
        self.deciding.is_some()
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        if self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, self.filter.is_some());
            let state = self.filter;
            cx.send(Command::Proposals(
                tag,
                Request::List {
                    state,
                    cursor: None,
                },
            ));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Filter(state) => {
                self.filter = state;
                self.grid.0.clear_selection();
                self.grid.0.set_cursor(None);
                self.reload();
            }
            Intent::Open(id) => self.open_review(id, cx),
            Intent::Retry => self.reload(),
            Intent::More => self.more(cx),
            Intent::Approve => self.decide(cx, Decision::Approve),
            Intent::Reject => self.decide(cx, Decision::Reject),
            Intent::Execute => self.decide(cx, Decision::Execute),
            Intent::Dismiss => self.verdict = None,
        }
    }

    fn more(&mut self, cx: &mut Context) {
        if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
            self.paging = true;
            let state = self.filter;
            let cursor = Some(cursor);
            cx.send(Command::Proposals(tag, Request::List { state, cursor }));
        }
    }

    fn open_review(&mut self, id: ProposalId, cx: &mut Context) {
        // A single-selection list never refuses.
        let _ = self.grid.0.select(id);
        self.grid.0.set_cursor(Some(id));
        self.open = Some(id);
        if self.verdict.as_ref().is_some_and(|judged| judged.id != id) {
            self.verdict = None;
        }
        let tag = self.review.begin(cx.tags, REVIEW);
        cx.send(Command::Proposals(tag, Request::Review(id)));
    }

    /// Sends at most one decision, and only one the review allows.
    fn decide(&mut self, cx: &mut Context, decision: Decision) {
        if self.deciding.is_some() {
            return;
        }
        let Some(review) = self.review.value() else {
            return;
        };
        let (id, revision) = (review.proposal.id, review.proposal.revision);
        let state = review.proposal.state;
        let request = match decision {
            Decision::Approve if review.executable && state == ProposalState::Prepared => {
                Request::Approve { id, revision }
            }
            Decision::Execute if review.executable && state == ProposalState::Approved => {
                Request::Execute { id, revision }
            }
            Decision::Reject
                if matches!(state, ProposalState::Prepared | ProposalState::Approved) =>
            {
                Request::Reject { id, revision }
            }
            _ => return,
        };
        let tag = cx.tags.next(DECIDE);
        self.deciding = Some((tag, id));
        self.verdict = None;
        cx.send(Command::Proposals(tag, request));
    }
}

#[derive(Clone, Copy)]
enum Decision {
    Approve,
    Reject,
    Execute,
}
