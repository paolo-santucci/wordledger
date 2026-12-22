//! Proposals (FR-14, FR-10): the model asks the backend through typed requests,
//! keeps the reason code of a stale outcome without offering a retry, drops a
//! reply that is no longer the latest, marks the modules an execution changed as
//! stale, and sends an approval only when the backend review says so.

use std::cell::RefCell;

use wl_backend_api::*;

use super::intent::Intent;
use super::model::{Model, Verdict};
use super::worker::{Request, handle};
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::{Command, Tags};

fn id(n: u8) -> ProposalId {
    ProposalId(RecordId::from_bytes([n; 16]))
}

fn plan() -> Plan {
    Plan {
        operation: OperationId::FxRateAdd,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("plan-1".to_owned()),
    }
}

fn view(n: u8, state: ProposalState) -> ProposalView {
    let at = UtcTimestamp::from_unix_millis(1_800_000_000_000).expect("a time");
    ProposalView {
        id: id(n),
        revision: 3,
        kind: OperationId::FxRateAdd,
        state,
        reason: None,
        source: ExternalInterface::Mcp,
        created_at: at,
        expires_at: at,
        reviewed_at: None,
        executed_at: None,
        targets: Vec::new(),
        preview: plan(),
        last_failure: None,
        result: None,
    }
}

fn review(n: u8, state: ProposalState, executable: bool) -> ProposalReview {
    ProposalReview {
        proposal: view(n, state),
        current: Ok(plan()),
        executable,
    }
}

fn result() -> ProposalResult {
    ProposalResult {
        operation: OperationId::FxRateAdd,
        records: Vec::new(),
        consequences: Vec::new(),
        audit_event: AuditEventId(RecordId::from_bytes([9; 16])),
    }
}

/// Answers what it was told to and remembers what it was asked.
struct Fake {
    rows: Vec<ProposalView>,
    review: ProposalReview,
    outcome: ProposalOutcome,
    calls: RefCell<Vec<String>>,
}

impl Fake {
    fn new(review: ProposalReview, outcome: ProposalOutcome) -> Self {
        Self {
            rows: vec![review.proposal.clone()],
            review,
            outcome,
            calls: RefCell::default(),
        }
    }

    fn note(&self, call: &str) {
        self.calls.borrow_mut().push(call.to_owned());
    }
}

impl ProposalBackend for Fake {
    fn simulate_proposal(&self, _: &CreateProposal) -> Result<Plan> {
        Err(BackendError::Unsupported)
    }

    fn create_proposal(&self, _: &CreateProposal) -> Result<ProposalView> {
        Err(BackendError::Unsupported)
    }

    fn list_proposals(&self, _: &ProposalQuery) -> Result<Page<ProposalView>> {
        self.note("list");
        Ok(Page {
            rows: self.rows.clone(),
            next: None,
            total: None,
        })
    }

    fn get_proposal(&self, _: ProposalId) -> Result<ProposalView> {
        Err(BackendError::Unsupported)
    }
}

impl ProposalAdmin for Fake {
    fn review_proposal(&self, _: ProposalId) -> Result<ProposalReview> {
        self.note("review");
        Ok(self.review.clone())
    }

    fn approve_proposal(&self, _: ProposalId, _: i64) -> Result<ProposalView> {
        self.note("approve");
        Ok(view(1, ProposalState::Approved))
    }

    fn reject_proposal(&self, _: ProposalId, _: i64) -> Result<ProposalView> {
        self.note("reject");
        Ok(view(1, ProposalState::Rejected))
    }

    fn execute_proposal(
        &self,
        _: ProposalId,
        _: i64,
        _: &CancelToken,
        _: &dyn ProgressSink,
    ) -> Result<ProposalOutcome> {
        self.note("execute");
        Ok(self.outcome.clone())
    }
}

struct Desk {
    model: Model,
    tags: Tags,
    commands: Vec<Command>,
    backend: Fake,
}

impl Desk {
    fn new(review: ProposalReview, outcome: ProposalOutcome) -> Self {
        Self {
            model: Model::default(),
            tags: Tags::default(),
            commands: Vec::new(),
            backend: Fake::new(review, outcome),
        }
    }

    fn cx(&mut self) -> (&mut Model, Context<'_>) {
        let cx = Context::new(Language::En, &mut self.tags, &mut self.commands);
        (&mut self.model, cx)
    }

    fn load(&mut self) {
        let (model, mut cx) = self.cx();
        model.load(&mut cx);
    }

    fn act(&mut self, intent: Intent) {
        let (model, mut cx) = self.cx();
        model.act(intent, &mut cx);
    }

    /// The commands queued so far, as tag and request.
    fn take(&mut self) -> Vec<(crate::worker::RequestTag, Request)> {
        self.commands
            .drain(..)
            .map(|command| match command {
                Command::Proposals(tag, request) => (tag, request),
                _ => panic!("a command of another module"),
            })
            .collect()
    }

    /// Runs every queued request on the fake and applies the replies in order.
    fn serve(&mut self) {
        for (tag, request) in self.take() {
            let reply = handle(&self.backend, &self.backend, request);
            self.model.apply(tag, reply);
        }
    }

    /// The list loaded and its first row opened for review.
    fn opened(&mut self) {
        self.load();
        self.serve();
        self.act(Intent::Open(id(1)));
        self.serve();
    }
}

#[test]
fn fr_prop_01_gui_model() {
    stale_outcome_keeps_the_reason_and_offers_no_retry();
    late_reply_is_discarded();
    executed_outcome_marks_the_three_modules_stale();
    approve_is_sent_only_when_the_review_is_executable();
}

fn stale_outcome_keeps_the_reason_and_offers_no_retry() {
    let outcome = ProposalOutcome::Stale(StaleReason::PolicyChanged);
    let mut desk = Desk::new(review(1, ProposalState::Approved, true), outcome);
    desk.opened();
    desk.act(Intent::Execute);
    desk.serve();
    let verdict = &desk.model.verdict.as_ref().expect("a verdict").verdict;
    assert_eq!(verdict, &Verdict::Stale(StaleReason::PolicyChanged));
    assert!(!verdict.can_retry());
    assert_eq!(desk.model.take_stale(), Default::default());
}

fn late_reply_is_discarded() {
    let outcome = ProposalOutcome::Executed(result());
    let mut desk = Desk::new(review(1, ProposalState::Approved, true), outcome);
    desk.opened();
    desk.act(Intent::Execute);
    let late = desk.take();
    // A restore made a new epoch: everything in flight is from an older generation.
    desk.model.invalidate();
    for (tag, request) in late {
        let reply = handle(&desk.backend, &desk.backend, request);
        desk.model.apply(tag, reply);
    }
    assert!(desk.model.verdict.is_none());
    assert_eq!(desk.model.take_stale(), Default::default());
    // A review read twice counts only for the second one.
    desk.load();
    desk.serve();
    desk.act(Intent::Open(id(1)));
    desk.act(Intent::Open(id(1)));
    let requests = desk.take();
    assert_eq!(requests.len(), 2);
    let (first, second) = (requests[0].0, requests[1].0);
    let reply =
        |tag| handle(&desk.backend, &desk.backend, Request::Review(id(1))).map(|r| (tag, r));
    let (tag, answer) = reply(first).expect("a review");
    desk.model.apply(tag, Ok(answer));
    assert!(desk.model.review().is_none(), "the older reply is dropped");
    let (tag, answer) = reply(second).expect("a review");
    desk.model.apply(tag, Ok(answer));
    assert!(desk.model.review().is_some());
}

fn executed_outcome_marks_the_three_modules_stale() {
    let outcome = ProposalOutcome::Executed(result());
    let mut desk = Desk::new(review(1, ProposalState::Approved, true), outcome);
    desk.opened();
    desk.act(Intent::Execute);
    desk.serve();
    let verdict = &desk.model.verdict.as_ref().expect("a verdict").verdict;
    assert_eq!(verdict, &Verdict::Executed(result()));
    assert!(!verdict.can_retry());
    let stale = desk.model.take_stale();
    assert!(stale.finance && stale.clients && stale.jobs);
    assert_eq!(desk.model.take_stale(), Default::default(), "taken once");
}

fn approve_is_sent_only_when_the_review_is_executable() {
    let outcome = ProposalOutcome::Expired;
    let mut blocked = Desk::new(review(1, ProposalState::Prepared, false), outcome.clone());
    blocked.opened();
    blocked.act(Intent::Approve);
    assert!(blocked.take().is_empty(), "the backend said no");
    blocked.act(Intent::Execute);
    assert!(blocked.take().is_empty());

    let mut open = Desk::new(review(1, ProposalState::Prepared, true), outcome);
    open.opened();
    open.act(Intent::Approve);
    let sent = open.take();
    assert_eq!(sent.len(), 1);
    assert!(matches!(&sent[0].1, Request::Approve { revision: 3, .. }));
    assert!(
        open.backend
            .calls
            .borrow()
            .iter()
            .all(|call| call != "approve")
    );
}

#[test]
fn a_refused_request_is_kept_as_a_failure_and_a_failed_execution_may_be_retried() {
    assert!(Verdict::Refused(Failure::BackendUnavailable).can_retry());
    assert!(!Verdict::Refused(Failure::Backend(BackendError::Conflict)).can_retry());
    assert!(Verdict::Failed(ErrorCode("NOT_FOUND".to_owned())).can_retry());
    assert!(!Verdict::Expired.can_retry());
}
