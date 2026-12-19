//! Execution of the nine financial proposal targets (FR-11, FR-13,
//! NFR-M6-05) against in-memory ports: the proposal path must reach the same
//! use-case entry point as the graphical action, with the same arguments, the
//! fresh plan token and the key `proposal:<id>`.

use std::collections::HashMap;
use std::sync::Mutex;

use wl_backend_api::Serialize;
use wl_backend_api::*;
use wl_domain::proposal::{ExpectedRevision, ProposalState, StaleReason};
use wl_domain::{AccessMode, ExternalInterface, FixedClock, IdSource, RecordId, UtcTimestamp};

use super::{FinanceActions, execute_finance};
use crate::proposals::{
    DryRun, DryRunner, ExecutionOrder, NewProposal, PolicySource, ProposalRecord, ProposalService,
    ProposalStore, RevisionLookup, StateChange, encode_payload,
};
use crate::{AuditEntry, BusinessTx, Fingerprinter};

fn rid(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn day() -> CivilDate {
    CivilDate::new(2026, 12, 16).unwrap()
}

const STORED_PLAN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const FRESH_TOKEN: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

struct TextDigest;

impl Fingerprinter for TextDigest {
    fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String> {
        let text = serde_json::to_value(value).unwrap().to_string();
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Ok(format!("{hash:016x}").repeat(4))
    }
}

struct Ids;

impl IdSource for Ids {
    fn next_id(&self) -> RecordId {
        rid(9)
    }
}

struct NoTx;

impl BusinessTx for NoTx {
    fn epoch(&mut self) -> Result<u32> {
        Err(BackendError::Unsupported)
    }
    fn demo(&mut self) -> Result<crate::StoredDemo> {
        Err(BackendError::Unsupported)
    }
    fn store_demo(&mut self, _: crate::StoredDemo) -> Result<()> {
        Err(BackendError::Unsupported)
    }
    fn append_audit(&mut self, _: AuditEntry) -> Result<crate::AuditSeq> {
        Err(BackendError::Unsupported)
    }
}

fn proposal_id() -> ProposalId {
    ProposalId(rid(8))
}

fn result_of(operation: OperationId) -> ProposalResult {
    ProposalResult {
        operation,
        records: Vec::new(),
        consequences: Vec::new(),
        audit_event: AuditEventId(rid(5)),
    }
}

/// One call of the use-case layer: entry point, arguments, key and token.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    entry: &'static str,
    args: String,
    key: String,
    plan: String,
}

/// The use cases the graphical action calls, as a writer that journals by
/// key: a repeated key returns the first result and writes nothing.
#[derive(Default)]
struct Actions {
    calls: Mutex<Vec<Call>>,
    journal: Mutex<HashMap<String, ProposalResult>>,
    writes: Mutex<u32>,
    failure: Mutex<Option<BackendError>>,
}

impl Actions {
    fn run(
        &self,
        entry: &'static str,
        args: String,
        order: &ExecutionOrder,
    ) -> Result<ProposalResult> {
        let key = order.idempotency_key.0.clone();
        self.calls.lock().unwrap().push(Call {
            entry,
            args,
            key: key.clone(),
            plan: order.plan.0.clone(),
        });
        if let Some(first) = self.journal.lock().unwrap().get(&key) {
            return Ok(first.clone());
        }
        if let Some(error) = *self.failure.lock().unwrap() {
            return Err(error);
        }
        *self.writes.lock().unwrap() += 1;
        let done = result_of(order.action.target());
        self.journal.lock().unwrap().insert(key, done.clone());
        Ok(done)
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn writes(&self) -> u32 {
        *self.writes.lock().unwrap()
    }
}

macro_rules! action {
    ($($method:ident($request:ty);)+) => {
        $(
            fn $method(
                &self,
                _: &mut dyn BusinessTx,
                order: &ExecutionOrder,
                request: &$request,
            ) -> Result<ProposalResult> {
                self.run(stringify!($method), format!("{request:?}"), order)
            }
        )+
    };
}

impl FinanceActions for Actions {
    action! {
        issue_invoice(Revised<InvoiceId, IssueInvoice>);
        issue_credit_note(Revised<CreditNoteId, IssueCreditNote>);
        record_payment(NewCashMovement);
        record_refund(NewCashMovement);
        allocate_payment(Revised<PaymentId, Vec<AllocationInput>>);
        allocate_refund(Revised<RefundId, Vec<AllocationInput>>);
        record_adjustment(NewAdjustment);
        commit_invoice_batch(InvoiceBatchRequest);
        commit_payment_batch(PaymentBatchRequest);
    }
}

/// Every proposal port in memory, with the knobs the tests turn.
struct World {
    record: Mutex<ProposalRecord>,
    log: Mutex<Vec<&'static str>>,
    failures: Mutex<Vec<ErrorCode>>,
    drifted: Mutex<bool>,
    fresh_plan_sha: Mutex<String>,
    mark_fails: Mutex<bool>,
    now: UtcTimestamp,
}

impl World {
    fn holding(action: &ProposedAction, state: ProposalState) -> Self {
        let payload = encode_payload(action, &TextDigest).unwrap();
        let prepared = NewProposal {
            id: proposal_id(),
            idempotency_key: IdempotencyKey("create-1".into()),
            kind: action.target(),
            payload: payload.text,
            payload_sha256: payload.sha256,
            plan: "{}".into(),
            plan_sha256: STORED_PLAN.into(),
            source: ExternalInterface::Mcp,
            source_policy_revision: 4,
            origin_instance: "instance-a".into(),
            note: None,
            created_at: at("2026-12-16T10:00:00.000Z"),
            expires_at: at("2026-12-17T10:00:00.000Z"),
            targets: vec![RecordRevision {
                kind: RecordKind::Invoice,
                id: rid(1),
                revision: 3,
            }],
        };
        Self {
            record: Mutex::new(ProposalRecord {
                prepared,
                state,
                reason: None,
                last_failure: None,
                reviewed_at: None,
                executed_at: None,
                result: None,
                audit_event: None,
                revision: 2,
            }),
            log: Mutex::default(),
            failures: Mutex::default(),
            drifted: Mutex::new(false),
            fresh_plan_sha: Mutex::new(STORED_PLAN.into()),
            mark_fails: Mutex::new(false),
            now: at("2026-12-16T12:00:00.000Z"),
        }
    }

    fn approved(action: &ProposedAction) -> Self {
        Self::holding(action, ProposalState::Approved)
    }

    fn note(&self, call: &'static str) {
        self.log.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<&'static str> {
        self.log.lock().unwrap().clone()
    }

    fn state(&self) -> ProposalState {
        self.record.lock().unwrap().state
    }

    fn execute(&self, actions: &Actions) -> Result<ProposalOutcome> {
        let clock = FixedClock::new(self.now);
        let service = ProposalService {
            store: self,
            policy: self,
            revisions: self,
            dry_runner: self,
            clock: &clock,
            ids: &Ids,
            fingerprinter: &TextDigest,
        };
        execute_finance(&service, actions, proposal_id(), 2)
    }
}

impl ProposalStore for World {
    fn insert(&self, _: &NewProposal, _: AuditEntry) -> Result<ProposalRecord> {
        Err(BackendError::Unsupported)
    }
    fn get(&self, _: ProposalId) -> Result<ProposalRecord> {
        self.note("get");
        Ok(self.record.lock().unwrap().clone())
    }
    fn find_by_key(&self, _: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
        Err(BackendError::Unsupported)
    }
    fn list(&self, _: &ProposalQuery) -> Result<Page<ProposalRecord>> {
        Err(BackendError::Unsupported)
    }
    fn transition(
        &self,
        _: ProposalId,
        _: i64,
        _: &StateChange,
        _: Option<AuditEntry>,
    ) -> Result<ProposalRecord> {
        self.note("transition");
        Err(BackendError::Unsupported)
    }
    fn record_failure(&self, _: ProposalId, _: i64, failure: &ErrorCode) -> Result<ProposalRecord> {
        self.note("record_failure");
        self.failures.lock().unwrap().push(failure.clone());
        let mut record = self.record.lock().unwrap();
        record.last_failure = Some(failure.clone());
        Ok(record.clone())
    }
    fn mark_executed_in_tx(
        &self,
        _: ProposalId,
        _: i64,
        executed_at: UtcTimestamp,
        run: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        self.note("mark_executed_in_tx");
        let done = run(&mut NoTx)?;
        if *self.mark_fails.lock().unwrap() {
            return Err(BackendError::Storage);
        }
        let mut record = self.record.lock().unwrap();
        record.state = ProposalState::Executed;
        record.executed_at = Some(executed_at);
        record.audit_event = Some(done.audit_event);
        record.result = Some(serde_json::to_string(&done).unwrap());
        Ok(record.clone())
    }
}

impl PolicySource for World {
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord> {
        self.note("policy");
        Ok(PolicyRecord {
            interface,
            mode: AccessMode::ReadWrite,
            revision: 4,
        })
    }
}

impl RevisionLookup for World {
    fn dataset_instance(&self) -> Result<String> {
        self.note("dataset_instance");
        Ok("instance-a".into())
    }
    fn revisions(&self, _: &[RecordRevision]) -> Result<Vec<ExpectedRevision>> {
        self.note("revisions");
        let revision = if *self.drifted.lock().unwrap() { 4 } else { 3 };
        Ok(vec![ExpectedRevision {
            record: rid(1),
            revision,
        }])
    }
}

impl DryRunner for World {
    fn dry_run(&self, action: &ProposedAction) -> Result<DryRun> {
        self.note("dry_run");
        Ok(DryRun {
            plan: Plan {
                operation: action.target(),
                affected: Vec::new(),
                consequences: Vec::new(),
                financial: None,
                provisional: Vec::new(),
                token: PlanToken(FRESH_TOKEN.into()),
            },
            plan_sha256: self.fresh_plan_sha.lock().unwrap().clone(),
        })
    }
}

fn movement() -> NewCashMovement {
    NewCashMovement {
        client: ClientId(rid(2)),
        currency: "EUR".into(),
        date: day(),
        amounts: CashAmounts::Gross("10.00".into()),
        rate: None,
        fee: None,
        method: None,
        reference: Some("ref-1".into()),
        notes: None,
        allocations: Vec::new(),
    }
}

fn issue_options() -> IssueInvoice {
    IssueInvoice {
        issue_on: day(),
        due_on: None,
        rate: None,
        document: IssueDocumentOptions::default(),
    }
}

fn credit_options() -> IssueCreditNote {
    IssueCreditNote {
        issue_on: day(),
        document: IssueDocumentOptions::default(),
    }
}

fn adjustment() -> NewAdjustment {
    NewAdjustment {
        invoice: InvoiceId(rid(3)),
        kind: AdjustmentKind::WriteOff,
        amount: "1.00".into(),
        effective_on: day(),
        reason: "rounding".into(),
    }
}

fn invoice_batch() -> InvoiceBatchRequest {
    InvoiceBatchRequest {
        selection: BatchSelection::default(),
        components: Vec::new(),
    }
}

fn payment_batch() -> PaymentBatchRequest {
    PaymentBatchRequest { items: Vec::new() }
}

fn revised<I, B>(id: I, request: B) -> Revised<I, B> {
    Revised {
        id,
        expected_revision: 3,
        request,
    }
}

/// Each financial variant with the entry point and the request the graphical
/// action passes for it.
fn nine() -> Vec<(ProposedAction, &'static str, String)> {
    use ProposedAction as A;
    let invoice = revised(InvoiceId(rid(3)), issue_options());
    let credit = revised(CreditNoteId(rid(4)), credit_options());
    let payment = revised(PaymentId(rid(5)), Vec::new());
    let refund = revised(RefundId(rid(6)), Vec::new());
    let shown = |request: &dyn std::fmt::Debug| format!("{request:?}");
    vec![
        (
            A::InvoiceIssue(invoice.clone()),
            "issue_invoice",
            shown(&invoice),
        ),
        (
            A::CreditNoteIssue(credit.clone()),
            "issue_credit_note",
            shown(&credit),
        ),
        (
            A::PaymentRecord(movement()),
            "record_payment",
            shown(&movement()),
        ),
        (
            A::RefundRecord(movement()),
            "record_refund",
            shown(&movement()),
        ),
        (
            A::PaymentAllocate(payment.clone()),
            "allocate_payment",
            shown(&payment),
        ),
        (
            A::RefundAllocate(refund.clone()),
            "allocate_refund",
            shown(&refund),
        ),
        (
            A::AdjustmentRecord(adjustment()),
            "record_adjustment",
            shown(&adjustment()),
        ),
        (
            A::BatchInvoiceCommit(invoice_batch()),
            "commit_invoice_batch",
            shown(&invoice_batch()),
        ),
        (
            A::BatchPaymentCommit(payment_batch()),
            "commit_payment_batch",
            shown(&payment_batch()),
        ),
    ]
}

fn archive() -> ProposedAction {
    ProposedAction::ClientArchive(RecordTarget {
        id: ClientId(rid(2)),
        expected_revision: 3,
    })
}

fn invoice_issue() -> ProposedAction {
    nine().remove(0).0
}

fn key() -> String {
    format!("proposal:{}", proposal_id().0)
}

#[test]
fn fr_prop_02_execute_fin_calls_the_graphical_entry_point_with_the_same_arguments() {
    for (action, entry, args) in nine() {
        let world = World::approved(&action);
        let actions = Actions::default();

        let outcome = world.execute(&actions).unwrap();

        let operation = action.target();
        assert_eq!(
            outcome,
            ProposalOutcome::Executed(result_of(operation)),
            "{operation:?}"
        );
        let expected = Call {
            entry,
            args,
            key: key(),
            plan: FRESH_TOKEN.into(),
        };
        assert_eq!(actions.calls(), vec![expected], "{operation:?}");
        assert_eq!(world.state(), ProposalState::Executed, "{operation:?}");
    }
}

#[test]
fn fr_prop_02_execute_fin_key_is_proposal_colon_id_and_token_is_the_fresh_one() {
    let world = World::approved(&invoice_issue());
    let actions = Actions::default();

    world.execute(&actions).unwrap();

    let call = actions.calls().remove(0);
    assert_eq!(call.key, key());
    assert!(call.key.starts_with("proposal:"));
    assert_eq!(call.plan, FRESH_TOKEN);
}

#[test]
fn fr_prop_02_execute_fin_revalidates_before_it_runs_the_use_case() {
    let world = World::approved(&invoice_issue());

    world.execute(&Actions::default()).unwrap();

    assert_eq!(
        world.calls(),
        [
            "get",
            "policy",
            "dataset_instance",
            "revisions",
            "dry_run",
            "mark_executed_in_tx"
        ]
    );
}

#[test]
fn fr_prop_02_execute_fin_repeating_the_key_returns_the_first_result_and_writes_once() {
    let world = World::approved(&invoice_issue());
    let actions = Actions::default();
    *world.mark_fails.lock().unwrap() = true;

    let crashed = world.execute(&actions);
    assert!(matches!(crashed, Err(BackendError::Storage)));
    assert_eq!(world.state(), ProposalState::Approved);

    *world.mark_fails.lock().unwrap() = false;
    let retried = world.execute(&actions).unwrap();

    assert_eq!(
        retried,
        ProposalOutcome::Executed(result_of(OperationId::InvoiceIssue))
    );
    let calls = actions.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].key, calls[1].key);
    assert_eq!(actions.writes(), 1);
}

#[test]
fn fr_prop_02_execute_fin_changed_revision_is_stale_with_no_writer_call() {
    let world = World::approved(&invoice_issue());
    *world.drifted.lock().unwrap() = true;
    let actions = Actions::default();

    let outcome = world.execute(&actions).unwrap();

    assert_eq!(
        outcome,
        ProposalOutcome::Stale(StaleReason::RevisionChanged)
    );
    assert!(actions.calls().is_empty());
    assert!(!world.calls().contains(&"dry_run"));
    assert!(!world.calls().contains(&"mark_executed_in_tx"));
}

#[test]
fn fr_prop_02_execute_fin_changed_plan_digest_is_stale_plan_changed() {
    let world = World::approved(&invoice_issue());
    *world.fresh_plan_sha.lock().unwrap() = "d".repeat(64);
    let actions = Actions::default();

    let outcome = world.execute(&actions).unwrap();

    assert_eq!(outcome, ProposalOutcome::Stale(StaleReason::PlanChanged));
    assert!(actions.calls().is_empty());
    assert_eq!(world.state(), ProposalState::Approved);
}

#[test]
fn fr_prop_02_execute_fin_expired_proposal_does_nothing() {
    let mut world = World::approved(&invoice_issue());
    world.now = at("2026-12-17T10:00:00.000Z");
    let actions = Actions::default();

    let outcome = world.execute(&actions).unwrap();

    assert_eq!(outcome, ProposalOutcome::Expired);
    assert!(actions.calls().is_empty());
}

#[test]
fn fr_prop_02_execute_fin_use_case_error_keeps_approved_and_records_last_failure() {
    let world = World::approved(&invoice_issue());
    let actions = Actions::default();
    *actions.failure.lock().unwrap() = Some(BackendError::NotFound);

    let outcome = world.execute(&actions).unwrap();

    assert_eq!(
        outcome,
        ProposalOutcome::Failed(ErrorCode("NOT_FOUND".into()))
    );
    assert_eq!(world.state(), ProposalState::Approved);
    assert_eq!(
        world.record.lock().unwrap().last_failure,
        Some(ErrorCode("NOT_FOUND".into()))
    );
    assert_eq!(world.record.lock().unwrap().executed_at, None);
    assert_eq!(world.calls().last(), Some(&"record_failure"));
}

#[test]
fn fr_prop_02_execute_fin_runs_only_an_approved_proposal() {
    for state in [
        ProposalState::Prepared,
        ProposalState::Rejected,
        ProposalState::Executed,
    ] {
        let world = World::holding(&invoice_issue(), state);
        let actions = Actions::default();

        let outcome = world.execute(&actions);

        assert!(
            matches!(
                outcome,
                Err(BackendError::Rule(RuleViolation::InvalidTransition))
            ),
            "{state:?}"
        );
        assert!(actions.calls().is_empty(), "{state:?}");
    }
}

#[test]
fn fr_prop_02_execute_fin_refuses_a_target_that_is_not_financial() {
    let world = World::approved(&archive());
    let actions = Actions::default();

    let outcome = world.execute(&actions);

    assert!(matches!(outcome, Err(BackendError::Unsupported)));
    assert!(actions.calls().is_empty());
    assert!(!world.calls().contains(&"dry_run"));
}

#[test]
fn fr_prop_02_execute_fin_refuses_a_payload_that_no_longer_matches_its_digest() {
    let world = World::approved(&invoice_issue());
    world.record.lock().unwrap().prepared.payload_sha256 = "e".repeat(64);
    let actions = Actions::default();

    let outcome = world.execute(&actions);

    assert!(matches!(outcome, Err(BackendError::DatasetDamaged)));
    assert!(actions.calls().is_empty());
}

#[test]
fn fr_prop_02_execute_fin_a_stale_revision_argument_is_a_conflict() {
    let world = World::approved(&invoice_issue());
    let clock = FixedClock::new(world.now);
    let service = ProposalService {
        store: &world,
        policy: &world,
        revisions: &world,
        dry_runner: &world,
        clock: &clock,
        ids: &Ids,
        fingerprinter: &TextDigest,
    };
    let actions = Actions::default();

    let outcome = execute_finance(&service, &actions, proposal_id(), 1);

    assert!(matches!(outcome, Err(BackendError::Conflict)));
    assert!(actions.calls().is_empty());
}
