//! Execution of the five non-financial targets (FR-11, FR-13) against ports
//! that count every call: the order of the checks, the single use-case call
//! with the fresh token, and what a refusal leaves behind.

use std::sync::Mutex;

use wl_backend_api::Serialize;
use wl_backend_api::*;
use wl_domain::proposal::{ExpectedRevision, ProposalState, StaleReason};
use wl_domain::{AccessMode, FixedClock, IdSource, RecordId, UtcTimestamp};

use super::{OtherActions, execute_other};
use crate::proposals::{
    DryRun, DryRunner, ExecutionOrder, NewProposal, PolicySource, ProposalRecord, ProposalService,
    ProposalStore, RevisionLookup, StateChange, encode_payload,
};
use crate::{AuditEntry, BusinessTx, Fingerprinter};

fn rid(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-12-16T10:00:00.000Z").unwrap()
}

const FRESH_TOKEN: &str = "f";
const PROPOSAL: u8 = 9;

/// A fingerprint stand-in: equal canonical text, equal digest.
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
        rid(PROPOSAL)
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

/// The proposal ports in memory. `log` names every call in order.
struct Fake {
    log: Mutex<Vec<&'static str>>,
    record: Mutex<ProposalRecord>,
    current: Mutex<Vec<ExpectedRevision>>,
    fresh_plan_sha: Mutex<String>,
    dry_failure: Mutex<Option<BackendError>>,
    failures: Mutex<Vec<(i64, ErrorCode)>>,
    executed: Mutex<Vec<(i64, ProposalResult)>>,
}

impl Fake {
    fn with(action: &ProposedAction, state: ProposalState) -> Self {
        let payload = encode_payload(action, &TextDigest).unwrap();
        let target = target_of(action);
        let prepared = NewProposal {
            id: ProposalId(rid(PROPOSAL)),
            idempotency_key: IdempotencyKey("k".into()),
            kind: action.target(),
            payload: payload.text,
            payload_sha256: payload.sha256,
            plan: "{}".into(),
            plan_sha256: "b".repeat(64),
            source: wl_domain::ExternalInterface::Mcp,
            source_policy_revision: 4,
            origin_instance: "instance-a".into(),
            note: None,
            created_at: now(),
            expires_at: UtcTimestamp::parse_rfc3339("2026-12-17T10:00:00.000Z").unwrap(),
            targets: vec![target],
        };
        let record = ProposalRecord {
            prepared,
            state,
            reason: None,
            last_failure: None,
            reviewed_at: None,
            executed_at: None,
            result: None,
            audit_event: None,
            revision: 1,
        };
        Self {
            log: Mutex::default(),
            record: Mutex::new(record),
            current: Mutex::new(vec![ExpectedRevision {
                record: target.id,
                revision: target.revision,
            }]),
            fresh_plan_sha: Mutex::new("b".repeat(64)),
            dry_failure: Mutex::default(),
            failures: Mutex::default(),
            executed: Mutex::default(),
        }
    }

    fn approved(action: &ProposedAction) -> Self {
        Self::with(action, ProposalState::Approved)
    }

    fn note(&self, call: &'static str) {
        self.log.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<&'static str> {
        self.log.lock().unwrap().clone()
    }

    fn service<'a>(&'a self, clock: &'a FixedClock) -> ProposalService<'a, TextDigest> {
        ProposalService {
            store: self,
            policy: self,
            revisions: self,
            dry_runner: self,
            clock,
            ids: &Ids,
            fingerprinter: &TextDigest,
        }
    }
}

fn target_of(action: &ProposedAction) -> RecordRevision {
    use ProposedAction as A;
    let (kind, id, revision) = match action {
        A::PriceUpdate(r) => (RecordKind::Price, r.id.0, r.expected_revision),
        A::PriceCopyToClient(r) => (RecordKind::Client, r.client.0, 3),
        A::ClientArchive(r) => (RecordKind::Client, r.id.0, r.expected_revision),
        A::ProjectCancel(r) => (RecordKind::Project, r.id.0, r.expected_revision),
        A::JobCancel(r) => (RecordKind::Job, r.id.0, r.expected_revision),
        _ => (RecordKind::Invoice, rid(1), 3),
    };
    RecordRevision { kind, id, revision }
}

impl ProposalStore for Fake {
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
    fn record_failure(
        &self,
        _: ProposalId,
        revision: i64,
        failure: &ErrorCode,
    ) -> Result<ProposalRecord> {
        self.note("record_failure");
        self.failures
            .lock()
            .unwrap()
            .push((revision, failure.clone()));
        Ok(self.record.lock().unwrap().clone())
    }
    fn mark_executed_in_tx(
        &self,
        _: ProposalId,
        revision: i64,
        _: UtcTimestamp,
        run: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        self.note("mark_executed_in_tx");
        let result = run(&mut NoTx)?;
        self.executed.lock().unwrap().push((revision, result));
        Ok(self.record.lock().unwrap().clone())
    }
}

impl PolicySource for Fake {
    fn policy(&self, interface: wl_domain::ExternalInterface) -> Result<PolicyRecord> {
        self.note("policy");
        Ok(PolicyRecord {
            interface,
            mode: AccessMode::ReadWrite,
            revision: 4,
        })
    }
}

impl RevisionLookup for Fake {
    fn dataset_instance(&self) -> Result<String> {
        self.note("dataset_instance");
        Ok("instance-a".into())
    }
    fn revisions(&self, _: &[RecordRevision]) -> Result<Vec<ExpectedRevision>> {
        self.note("revisions");
        Ok(self.current.lock().unwrap().clone())
    }
}

impl DryRunner for Fake {
    fn dry_run(&self, action: &ProposedAction) -> Result<DryRun> {
        self.note("dry_run");
        if let Some(error) = *self.dry_failure.lock().unwrap() {
            return Err(error);
        }
        Ok(DryRun {
            plan: Plan {
                operation: action.target(),
                affected: Vec::new(),
                consequences: Vec::new(),
                financial: None,
                provisional: Vec::new(),
                token: PlanToken(FRESH_TOKEN.repeat(64)),
            },
            plan_sha256: self.fresh_plan_sha.lock().unwrap().clone(),
        })
    }
}

/// The use cases, recording what each was called with.
#[derive(Default)]
struct Actions {
    calls: Mutex<Vec<String>>,
    refusal: Mutex<Option<BackendError>>,
}

impl Actions {
    fn refusing(error: BackendError) -> Self {
        Self {
            calls: Mutex::default(),
            refusal: Mutex::new(Some(error)),
        }
    }

    fn call(&self, order: &ExecutionOrder, args: String) -> Result<ProposalResult> {
        self.calls.lock().unwrap().push(format!(
            "{args} token={} key={}",
            order.plan.0, order.idempotency_key.0
        ));
        if let Some(error) = *self.refusal.lock().unwrap() {
            return Err(error);
        }
        Ok(ProposalResult {
            operation: order.action.target(),
            records: Vec::new(),
            consequences: Vec::new(),
            audit_event: AuditEventId(rid(7)),
        })
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl OtherActions for Actions {
    fn update_price(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &Revised<PriceId, PricePatch>,
    ) -> Result<ProposalResult> {
        let patch = request.request.unit_price.clone().unwrap_or_default();
        self.call(
            order,
            format!(
                "update_price {:?} r{} {patch}",
                request.id.0, request.expected_revision
            ),
        )
    }
    fn copy_prices(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &CopyPrices,
    ) -> Result<ProposalResult> {
        self.call(
            order,
            format!(
                "copy_prices {:?} x{}",
                request.client.0,
                request.sources.len()
            ),
        )
    }
    fn archive_client(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<ClientId>,
    ) -> Result<ProposalResult> {
        self.call(
            order,
            format!(
                "archive_client {:?} r{}",
                request.id.0, request.expected_revision
            ),
        )
    }
    fn cancel_project(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<ProjectId>,
    ) -> Result<ProposalResult> {
        self.call(
            order,
            format!(
                "cancel_project {:?} r{}",
                request.id.0, request.expected_revision
            ),
        )
    }
    fn cancel_job(
        &self,
        _: &mut dyn BusinessTx,
        order: &ExecutionOrder,
        request: &RecordTarget<JobId>,
    ) -> Result<ProposalResult> {
        self.call(
            order,
            format!(
                "cancel_job {:?} r{}",
                request.id.0, request.expected_revision
            ),
        )
    }
}

fn run(fake: &Fake, actions: &Actions) -> Result<ProposalOutcome> {
    let clock = FixedClock::new(now());
    execute_other(&fake.service(&clock), actions, ProposalId(rid(PROPOSAL)), 1)
}

fn five() -> [(ProposedAction, String); 5] {
    let key = format!("key=proposal:{}", rid(PROPOSAL));
    let token = format!("token={}", FRESH_TOKEN.repeat(64));
    let line = |args: String| format!("{args} {token} {key}");
    [
        (
            ProposedAction::PriceUpdate(Revised {
                id: PriceId(rid(1)),
                expected_revision: 3,
                request: PricePatch {
                    unit_price: Some("12.50".into()),
                },
            }),
            line(format!("update_price {:?} r3 12.50", PriceId(rid(1)).0)),
        ),
        (
            ProposedAction::PriceCopyToClient(CopyPrices {
                client: ClientId(rid(2)),
                sources: vec![PriceId(rid(3)), PriceId(rid(4))],
            }),
            line(format!("copy_prices {:?} x2", ClientId(rid(2)).0)),
        ),
        (
            ProposedAction::ClientArchive(RecordTarget {
                id: ClientId(rid(5)),
                expected_revision: 3,
            }),
            line(format!("archive_client {:?} r3", ClientId(rid(5)).0)),
        ),
        (
            ProposedAction::ProjectCancel(RecordTarget {
                id: ProjectId(rid(6)),
                expected_revision: 3,
            }),
            line(format!("cancel_project {:?} r3", ProjectId(rid(6)).0)),
        ),
        (
            ProposedAction::JobCancel(RecordTarget {
                id: JobId(rid(8)),
                expected_revision: 3,
            }),
            line(format!("cancel_job {:?} r3", JobId(rid(8)).0)),
        ),
    ]
}

fn job_cancel() -> ProposedAction {
    five()[4].0.clone()
}

fn client_archive() -> ProposedAction {
    five()[2].0.clone()
}

#[test]
fn fr_prop_02_execute_other_calls_each_use_case_once() {
    for (action, expected_call) in five() {
        let fake = Fake::approved(&action);
        let actions = Actions::default();

        let outcome = run(&fake, &actions).unwrap();

        let ProposalOutcome::Executed(result) = outcome else {
            panic!("{:?}: {outcome:?}", action.target());
        };
        assert_eq!(result.operation, action.target());
        assert_eq!(actions.calls(), [expected_call], "{:?}", action.target());
        assert_eq!(fake.executed.lock().unwrap().len(), 1);
        assert_eq!(fake.executed.lock().unwrap()[0].0, 1);
        assert!(fake.failures.lock().unwrap().is_empty());
    }
}

#[test]
fn fr_prop_02_execute_other_revalidates_in_the_ad_26_order() {
    let action = client_archive();
    let fake = Fake::approved(&action);

    run(&fake, &Actions::default()).unwrap();

    assert_eq!(
        fake.calls(),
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
fn fr_prop_02_execute_other_stale_revision_writes_nothing() {
    let action = job_cancel();
    let fake = Fake::approved(&action);
    let target = target_of(&action);
    *fake.current.lock().unwrap() = vec![ExpectedRevision {
        record: target.id,
        revision: target.revision + 1,
    }];
    let actions = Actions::default();

    let outcome = run(&fake, &actions).unwrap();

    assert_eq!(
        outcome,
        ProposalOutcome::Stale(StaleReason::RevisionChanged)
    );
    assert!(actions.calls().is_empty());
    assert!(!fake.calls().contains(&"dry_run"));
    assert!(!fake.calls().contains(&"mark_executed_in_tx"));
    assert!(!fake.calls().contains(&"record_failure"));
}

#[test]
fn fr_prop_02_execute_other_changed_plan_writes_nothing() {
    let action = job_cancel();
    let fake = Fake::approved(&action);
    *fake.fresh_plan_sha.lock().unwrap() = "c".repeat(64);
    let actions = Actions::default();

    let outcome = run(&fake, &actions).unwrap();

    assert_eq!(outcome, ProposalOutcome::Stale(StaleReason::PlanChanged));
    assert!(actions.calls().is_empty());
    assert!(!fake.calls().contains(&"mark_executed_in_tx"));
}

#[test]
fn fr_prop_02_execute_other_refusal_is_failed_and_stays_approved() {
    let action = client_archive();
    let fake = Fake::approved(&action);
    let refusal = BackendError::Rule(RuleViolation::InvalidTransition);
    let actions = Actions::refusing(refusal);

    let outcome = run(&fake, &actions).unwrap();

    let code = ErrorCode::of(refusal);
    assert_eq!(outcome, ProposalOutcome::Failed(code.clone()));
    assert_eq!(actions.calls().len(), 1);
    assert_eq!(*fake.failures.lock().unwrap(), [(1, code)]);
    assert!(fake.executed.lock().unwrap().is_empty());
    assert!(!fake.calls().contains(&"transition"));
    assert_eq!(fake.record.lock().unwrap().state, ProposalState::Approved);
}

#[test]
fn fr_prop_02_execute_other_dry_run_failure_is_failed() {
    let action = job_cancel();
    let fake = Fake::approved(&action);
    *fake.dry_failure.lock().unwrap() = Some(BackendError::NotFound);
    let actions = Actions::default();

    let outcome = run(&fake, &actions).unwrap();

    assert_eq!(
        outcome,
        ProposalOutcome::Failed(ErrorCode::of(BackendError::NotFound))
    );
    assert!(actions.calls().is_empty());
    assert_eq!(fake.failures.lock().unwrap().len(), 1);
}

#[test]
fn fr_prop_02_execute_other_use_case_plan_stale_is_stale_not_failed() {
    let action = job_cancel();
    let fake = Fake::approved(&action);
    let actions = Actions::refusing(BackendError::PlanStale);

    let outcome = run(&fake, &actions).unwrap();

    assert_eq!(outcome, ProposalOutcome::Stale(StaleReason::PlanChanged));
    assert!(fake.failures.lock().unwrap().is_empty());
}

#[test]
fn fr_prop_02_execute_other_only_an_approved_proposal_runs() {
    let action = job_cancel();
    let fake = Fake::with(&action, ProposalState::Prepared);
    let actions = Actions::default();

    let outcome = run(&fake, &actions);

    assert_eq!(
        outcome,
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    );
    assert!(actions.calls().is_empty());
    assert!(!fake.calls().contains(&"dry_run"));
}

#[test]
fn fr_prop_02_execute_other_refuses_a_stale_proposal_revision() {
    let action = job_cancel();
    let fake = Fake::approved(&action);
    let clock = FixedClock::new(now());

    let outcome = execute_other(
        &fake.service(&clock),
        &Actions::default(),
        ProposalId(rid(PROPOSAL)),
        0,
    );

    assert_eq!(outcome, Err(BackendError::Conflict));
    assert_eq!(fake.calls(), ["get"]);
}

#[test]
fn fr_prop_02_execute_other_refuses_an_altered_payload() {
    let action = job_cancel();
    let fake = Fake::approved(&action);
    fake.record.lock().unwrap().prepared.payload_sha256 = "d".repeat(64);
    let actions = Actions::default();

    let outcome = run(&fake, &actions);

    assert_eq!(outcome, Err(BackendError::DatasetDamaged));
    assert!(actions.calls().is_empty());
}

#[test]
fn fr_prop_02_execute_other_leaves_financial_targets_to_their_module() {
    let action = ProposedAction::PaymentRecord(NewCashMovement {
        client: ClientId(rid(1)),
        currency: "EUR".into(),
        date: CivilDate::new(2026, 12, 16).unwrap(),
        amounts: CashAmounts::Gross("10.00".into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: Vec::new(),
    });
    let fake = Fake::approved(&action);
    let actions = Actions::default();

    let outcome = run(&fake, &actions);

    assert_eq!(outcome, Err(BackendError::Unsupported));
    assert!(actions.calls().is_empty());
    assert!(!fake.calls().contains(&"mark_executed_in_tx"));
}
