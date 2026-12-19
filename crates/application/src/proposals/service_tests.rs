//! Prepare, decide and effective state of proposals (FR-08, FR-09, FR-11,
//! FR-12; EC-12), against in-memory ports that count every call.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use wl_backend_api::Serialize;
use wl_backend_api::*;
use wl_domain::proposal::{ExpectedRevision, ProposalState, StaleReason};
use wl_domain::{
    AccessMode, Clock, ExternalInterface, FixedClock, IdSource, RecordId, UtcTimestamp,
};

use super::ports::*;
use super::{MAX_PAYLOAD_BYTES, ProposalService, decode_payload, encode_payload};
use crate::{AuditAction, AuditActor, AuditEntry, BusinessTx, Fingerprinter};

fn rid(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn created() -> UtcTimestamp {
    at("2026-12-16T10:00:00.000Z")
}

fn movement(reference: Option<String>) -> NewCashMovement {
    NewCashMovement {
        client: ClientId(rid(1)),
        currency: "EUR".into(),
        date: CivilDate::new(2026, 12, 16).unwrap(),
        amounts: CashAmounts::Gross("10.00".into()),
        rate: None,
        fee: None,
        method: None,
        reference,
        notes: None,
        allocations: Vec::new(),
    }
}

fn request(key: &str, action: ProposedAction) -> CreateProposal {
    CreateProposal {
        action,
        note: None,
        idempotency_key: IdempotencyKey(key.into()),
    }
}

fn archive(client: u8) -> ProposedAction {
    ProposedAction::ClientArchive(RecordTarget {
        id: ClientId(rid(client)),
        expected_revision: 3,
    })
}

fn plan_of(affected: Vec<PlannedRecord>) -> Plan {
    Plan {
        operation: OperationId::ClientArchive,
        affected,
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("0".repeat(64)),
    }
}

fn client_row() -> PlannedRecord {
    PlannedRecord {
        kind: RecordKind::Client,
        id: rid(1),
        code: None,
        revision: 3,
    }
}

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
        rid(9)
    }
}

/// Every port in memory. The log names each call, so a test sees exactly which
/// ports a use case touched.
struct Fake {
    log: Mutex<Vec<&'static str>>,
    inserted: Mutex<Vec<(NewProposal, AuditEntry)>>,
    transitions: Mutex<Vec<(i64, StateChange, Option<AuditEntry>)>>,
    stored: Mutex<Option<ProposalRecord>>,
    policy_fails: AtomicBool,
    mode: Mutex<AccessMode>,
    policy_revision: Mutex<i64>,
    dry_failure: Mutex<Option<BackendError>>,
    plan: Mutex<Plan>,
    current: Mutex<Vec<ExpectedRevision>>,
}

impl Fake {
    fn new() -> Self {
        Self {
            log: Mutex::default(),
            inserted: Mutex::default(),
            transitions: Mutex::default(),
            stored: Mutex::default(),
            policy_fails: AtomicBool::new(false),
            mode: Mutex::new(AccessMode::ReadWrite),
            policy_revision: Mutex::new(4),
            dry_failure: Mutex::default(),
            plan: Mutex::new(plan_of(vec![client_row()])),
            current: Mutex::new(vec![ExpectedRevision {
                record: rid(1),
                revision: 3,
            }]),
        }
    }

    fn note(&self, call: &'static str) {
        self.log.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<&'static str> {
        self.log.lock().unwrap().clone()
    }

    fn record_of(new: &NewProposal, state: ProposalState) -> ProposalRecord {
        ProposalRecord {
            prepared: new.clone(),
            state,
            reason: None,
            last_failure: None,
            reviewed_at: None,
            executed_at: None,
            result: None,
            audit_event: None,
            revision: 0,
        }
    }

    /// A proposal already stored in `state`, prepared at `created()`.
    fn with_stored(&self, state: ProposalState) {
        let service = service(self);
        let prepared = service.prepare(&request("k", archive(1)), ExternalInterface::Mcp);
        let new = self.inserted.lock().unwrap()[0].0.clone();
        drop(prepared);
        *self.stored.lock().unwrap() = Some(Self::record_of(&new, state));
        self.inserted.lock().unwrap().clear();
        self.log.lock().unwrap().clear();
    }
}

impl ProposalStore for Fake {
    fn insert(&self, new: &NewProposal, audit: AuditEntry) -> Result<ProposalRecord> {
        self.note("insert");
        self.inserted.lock().unwrap().push((new.clone(), audit));
        Ok(Self::record_of(new, ProposalState::Prepared))
    }
    fn get(&self, _: ProposalId) -> Result<ProposalRecord> {
        self.note("get");
        self.stored
            .lock()
            .unwrap()
            .clone()
            .ok_or(BackendError::NotFound)
    }
    fn find_by_key(&self, key: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
        self.note("find_by_key");
        let inserted = self.inserted.lock().unwrap();
        Ok(inserted
            .iter()
            .find(|(new, _)| new.idempotency_key == *key)
            .map(|(new, _)| Self::record_of(new, ProposalState::Prepared)))
    }
    fn list(&self, _: &ProposalQuery) -> Result<Page<ProposalRecord>> {
        Err(BackendError::Unsupported)
    }
    fn transition(
        &self,
        _: ProposalId,
        expected_revision: i64,
        change: &StateChange,
        audit: Option<AuditEntry>,
    ) -> Result<ProposalRecord> {
        self.note("transition");
        self.transitions
            .lock()
            .unwrap()
            .push((expected_revision, change.clone(), audit));
        let mut record = self.stored.lock().unwrap().clone().unwrap();
        record.state = change.to;
        Ok(record)
    }
    fn record_failure(&self, _: ProposalId, _: i64, _: &ErrorCode) -> Result<ProposalRecord> {
        Err(BackendError::Unsupported)
    }
    fn mark_executed_in_tx(
        &self,
        _: ProposalId,
        _: i64,
        _: UtcTimestamp,
        _: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        Err(BackendError::Unsupported)
    }
}

impl PolicySource for Fake {
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord> {
        self.note("policy");
        if self.policy_fails.load(Ordering::SeqCst) {
            return Err(BackendError::Storage);
        }
        Ok(PolicyRecord {
            interface,
            mode: *self.mode.lock().unwrap(),
            revision: *self.policy_revision.lock().unwrap(),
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
    fn dry_run(&self, _: &ProposedAction) -> Result<DryRun> {
        self.note("dry_run");
        if let Some(error) = *self.dry_failure.lock().unwrap() {
            return Err(error);
        }
        Ok(DryRun {
            plan: self.plan.lock().unwrap().clone(),
            plan_sha256: "b".repeat(64),
        })
    }
}

fn clock() -> FixedClock {
    FixedClock::new(created())
}

fn service(fake: &Fake) -> ProposalService<'_, TextDigest> {
    // Leaked so the test helpers can hand out one borrowed service per call.
    let clock: &'static dyn Clock = Box::leak(Box::new(clock()));
    ProposalService {
        store: fake,
        policy: fake,
        revisions: fake,
        dry_runner: fake,
        clock,
        ids: &Ids,
        fingerprinter: &TextDigest,
    }
}

fn code(error: BackendError) -> &'static str {
    error.code()
}

#[test]
fn fr_prop_01_prepare_inert() {
    let fake = Fake::new();
    let record = service(&fake)
        .prepare(&request("key-1", archive(1)), ExternalInterface::Mcp)
        .unwrap();

    assert_eq!(
        fake.calls(),
        [
            "policy",
            "find_by_key",
            "dataset_instance",
            "dry_run",
            "insert"
        ]
    );
    let inserted = fake.inserted.lock().unwrap();
    assert_eq!(inserted.len(), 1);
    let (new, audit) = &inserted[0];
    assert_eq!(new.id, ProposalId(rid(9)));
    assert_eq!(new.kind, OperationId::ClientArchive);
    assert_eq!(new.source, ExternalInterface::Mcp);
    assert_eq!(new.source_policy_revision, 4);
    assert_eq!(new.origin_instance, "instance-a");
    assert_eq!(new.created_at, created());
    assert_eq!(new.expires_at, at("2026-12-17T10:00:00.000Z"));
    assert_eq!(new.plan_sha256, "b".repeat(64));
    assert_eq!(new.payload_sha256.len(), 64);
    assert_eq!(
        new.targets,
        [RecordRevision {
            kind: RecordKind::Client,
            id: rid(1),
            revision: 3
        }]
    );
    let expected = encode_payload(&archive(1), &TextDigest).unwrap();
    assert_eq!(new.payload, expected.text);
    assert_eq!(new.payload_sha256, expected.sha256);
    assert!(
        new.payload
            .starts_with(r#"{"kind":"client.archive","payload":{"expected_revision":3,"id":"#)
    );
    assert_eq!(
        audit.action,
        AuditAction::Business(OperationId::ProposalCreate)
    );
    assert_eq!(audit.actor, AuditActor::Mcp);
    assert_eq!(record.state, ProposalState::Prepared);
}

#[test]
fn fr_prop_01_prepare_refuses_payload_over_256_kib() {
    let base = encode_payload(
        &ProposedAction::PaymentRecord(movement(Some(String::new()))),
        &TextDigest,
    )
    .unwrap()
    .text
    .len();
    let fits = ProposedAction::PaymentRecord(movement(Some("x".repeat(MAX_PAYLOAD_BYTES - base))));
    let over =
        ProposedAction::PaymentRecord(movement(Some("x".repeat(MAX_PAYLOAD_BYTES - base + 1))));

    let fake = Fake::new();
    service(&fake)
        .prepare(&request("fits", fits), ExternalInterface::Cli)
        .unwrap();
    assert_eq!(fake.inserted.lock().unwrap().len(), 1);

    let fake = Fake::new();
    let error = service(&fake)
        .prepare(&request("over", over), ExternalInterface::Cli)
        .unwrap_err();
    assert_eq!(code(error), "VALIDATION_FAILED");
    assert!(fake.inserted.lock().unwrap().is_empty());
    assert!(!fake.calls().contains(&"dry_run"));
}

#[test]
fn fr_prop_01_same_key_same_payload_returns_the_stored_proposal() {
    let fake = Fake::new();
    let first = service(&fake)
        .prepare(&request("key-1", archive(1)), ExternalInterface::Cli)
        .unwrap();
    let again = service(&fake)
        .prepare(&request("key-1", archive(1)), ExternalInterface::Cli)
        .unwrap();

    assert_eq!(first.prepared, again.prepared);
    assert_eq!(fake.inserted.lock().unwrap().len(), 1);
    assert_eq!(fake.calls().iter().filter(|c| **c == "dry_run").count(), 1);
}

#[test]
fn fr_prop_01_same_key_other_payload_is_idempotency_key_reused() {
    let fake = Fake::new();
    service(&fake)
        .prepare(&request("key-1", archive(1)), ExternalInterface::Cli)
        .unwrap();
    let error = service(&fake)
        .prepare(&request("key-1", archive(2)), ExternalInterface::Cli)
        .unwrap_err();

    assert_eq!(code(error), "IDEMPOTENCY_KEY_REUSED");
    assert_eq!(fake.inserted.lock().unwrap().len(), 1);
}

#[test]
fn fr_prop_01_failing_dry_run_returns_its_code_and_stores_nothing() {
    let fake = Fake::new();
    *fake.dry_failure.lock().unwrap() = Some(BackendError::NotFound);
    let error = service(&fake)
        .prepare(&request("key-1", archive(1)), ExternalInterface::Cli)
        .unwrap_err();

    assert_eq!(code(error), "NOT_FOUND");
    assert!(fake.inserted.lock().unwrap().is_empty());
}

#[test]
fn fr_prop_01_prepare_needs_a_readable_read_and_write_policy() {
    for failing in [true, false] {
        let fake = Fake::new();
        fake.policy_fails.store(failing, Ordering::SeqCst);
        *fake.mode.lock().unwrap() = AccessMode::ReadOnly;
        let error = service(&fake)
            .prepare(&request("key-1", archive(1)), ExternalInterface::Mcp)
            .unwrap_err();

        assert_eq!(code(error), "ACCESS_DENIED");
        assert!(fake.inserted.lock().unwrap().is_empty());
        assert!(!fake.calls().contains(&"dry_run"));
    }
}

#[test]
fn fr_prop_01_prepare_refuses_a_note_over_the_limit() {
    let fake = Fake::new();
    let mut long = request("key-1", archive(1));
    long.note = Some("n".repeat(MAX_NOTE_CHARS + 1));
    let error = service(&fake)
        .prepare(&long, ExternalInterface::Cli)
        .unwrap_err();

    assert_eq!(code(error), "VALIDATION_FAILED");
    assert!(fake.calls().is_empty());
}

#[test]
fn fr_prop_02_codec_is_byte_identical_sorted_and_strict() {
    let action = ProposedAction::PaymentRecord(movement(Some("ref".into())));
    let first = encode_payload(&action, &TextDigest).unwrap();
    let second = encode_payload(&action, &TextDigest).unwrap();

    assert_eq!(first, second);
    assert!(first.text.contains(r#""amounts":{"#));
    let positions: Vec<usize> = [
        "\"allocations\"",
        "\"amounts\"",
        "\"client\"",
        "\"currency\"",
    ]
    .iter()
    .map(|key| first.text.find(key).unwrap())
    .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(decode_payload(&first.text).unwrap(), action);

    let unknown = first
        .text
        .replacen("{\"allocations\"", "{\"extra\":1,\"allocations\"", 1);
    assert_eq!(
        code(decode_payload(&unknown).unwrap_err()),
        "VALIDATION_FAILED"
    );
    let outside = first.text.replace("payment.record", "invoice.void");
    assert_eq!(
        code(decode_payload(&outside).unwrap_err()),
        "VALIDATION_FAILED"
    );
    let huge = " ".repeat(MAX_PAYLOAD_BYTES + 1);
    assert_eq!(
        code(decode_payload(&huge).unwrap_err()),
        "VALIDATION_FAILED"
    );

    let other = ProposedAction::PaymentRecord(NewCashMovement {
        amounts: CashAmounts::Gross("10.01".into()),
        ..movement(Some("ref".into()))
    });
    assert_ne!(
        encode_payload(&other, &TextDigest).unwrap().sha256,
        first.sha256
    );
}

#[test]
fn fr_prop_02_effective_on_read_fails_closed_when_the_policy_is_unreadable() {
    let fake = Fake::new();
    fake.with_stored(ProposalState::Approved);
    fake.policy_fails.store(true, Ordering::SeqCst);
    let record = fake.stored.lock().unwrap().clone().unwrap();

    let error = service(&fake).effective(&record).unwrap_err();

    assert_eq!(code(error), "ACCESS_DENIED");
    assert!(fake.transitions.lock().unwrap().is_empty());
    assert_eq!(
        fake.stored.lock().unwrap().as_ref().unwrap().state,
        ProposalState::Approved
    );
}

#[test]
fn fr_prop_02_effective_on_read_follows_the_order_of_ad_26() {
    let fake = Fake::new();
    fake.with_stored(ProposalState::Approved);
    let record = fake.stored.lock().unwrap().clone().unwrap();
    let state = |fake: &Fake| service(fake).effective(&record).unwrap();

    assert_eq!(state(&fake).state, ProposalState::Approved);

    fake.current.lock().unwrap()[0].revision = 4;
    assert_eq!(state(&fake).reason, Some(StaleReason::RevisionChanged));
    *fake.policy_revision.lock().unwrap() = 5;
    assert_eq!(state(&fake).reason, Some(StaleReason::PolicyChanged));
    *fake.mode.lock().unwrap() = AccessMode::Disabled;
    assert_eq!(state(&fake).reason, Some(StaleReason::SourceRevoked));
    assert_eq!(state(&fake).state, ProposalState::Stale);
}

#[test]
fn fr_prop_02_closed_proposals_are_read_without_the_policy() {
    let fake = Fake::new();
    fake.with_stored(ProposalState::Executed);
    fake.policy_fails.store(true, Ordering::SeqCst);
    let record = fake.stored.lock().unwrap().clone().unwrap();

    let effective = service(&fake).effective(&record).unwrap();

    assert_eq!(effective.state, ProposalState::Executed);
    assert!(fake.calls().is_empty());
}

#[test]
fn fr_prop_02_expiry_is_exact_on_read() {
    let fake = Fake::new();
    fake.with_stored(ProposalState::Prepared);
    let record = fake.stored.lock().unwrap().clone().unwrap();
    let mut service = service(&fake);
    let clock = FixedClock::new(at("2026-12-17T09:59:59.999Z"));
    service.clock = &clock;

    assert_eq!(
        service.effective(&record).unwrap().state,
        ProposalState::Prepared
    );
    clock.advance(1).unwrap();
    assert_eq!(
        service.effective(&record).unwrap().state,
        ProposalState::Expired
    );
}

#[test]
fn fr_prop_02_approve_moves_a_prepared_proposal_with_one_audit_row() {
    let fake = Fake::new();
    fake.with_stored(ProposalState::Prepared);
    let approved = service(&fake).approve(ProposalId(rid(9)), 0).unwrap();

    assert_eq!(approved.state, ProposalState::Approved);
    let transitions = fake.transitions.lock().unwrap();
    assert_eq!(transitions.len(), 1);
    let (revision, change, audit) = &transitions[0];
    assert_eq!(
        (*revision, change.to, change.at),
        (0, ProposalState::Approved, created())
    );
    let audit = audit.as_ref().unwrap();
    assert_eq!(
        audit.action,
        AuditAction::Business(OperationId::ProposalApprove)
    );
    assert_eq!(audit.actor, AuditActor::Gui);
}

#[test]
fn fr_prop_02_reject_moves_a_prepared_proposal() {
    let fake = Fake::new();
    fake.with_stored(ProposalState::Prepared);
    let rejected = service(&fake).reject(ProposalId(rid(9)), 0).unwrap();

    assert_eq!(rejected.state, ProposalState::Rejected);
    let audit = fake.transitions.lock().unwrap()[0].2.clone().unwrap();
    assert_eq!(
        audit.action,
        AuditAction::Business(OperationId::ProposalReject)
    );
}

#[test]
fn fr_prop_02_decisions_refuse_closed_stale_and_outdated_proposals() {
    for closed in [
        ProposalState::Rejected,
        ProposalState::Executed,
        ProposalState::Stale,
    ] {
        let fake = Fake::new();
        fake.with_stored(closed);
        let error = service(&fake).approve(ProposalId(rid(9)), 0).unwrap_err();
        assert_eq!(
            error,
            BackendError::Rule(RuleViolation::InvalidTransition),
            "{closed:?}"
        );
        assert!(fake.transitions.lock().unwrap().is_empty());
    }

    let fake = Fake::new();
    fake.with_stored(ProposalState::Prepared);
    *fake.mode.lock().unwrap() = AccessMode::ReadOnly;
    let error = service(&fake).approve(ProposalId(rid(9)), 0).unwrap_err();
    assert_eq!(error, BackendError::Rule(RuleViolation::InvalidTransition));
    assert!(fake.transitions.lock().unwrap().is_empty());

    let fake = Fake::new();
    fake.with_stored(ProposalState::Prepared);
    let error = service(&fake).reject(ProposalId(rid(9)), 7).unwrap_err();
    assert_eq!(code(error), "REVISION_CONFLICT");
    assert!(fake.transitions.lock().unwrap().is_empty());
}
