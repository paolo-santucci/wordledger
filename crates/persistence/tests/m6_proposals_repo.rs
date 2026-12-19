//! The proposal repository of schema 7 through the application port only
//! (FR-08, FR-13, NFR-M6-09): round trip, revision-checked transitions, the
//! transactional execute hook and keyset paging.

use std::fs;

use wl_application::{
    Activation, AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, DatasetFiles,
    DatasetLocation, DatasetOrigin, NewDatasetInfo, ProfileCatalog,
    proposals::{NewProposal, ProposalStore, StateChange},
};
use wl_backend_api::{
    AuditEventId, BackendError, ErrorCode, IdempotencyKey, OperationId, PageRequest, ProposalId,
    ProposalQuery, ProposalResult, RecordKind, RecordRef, RecordRevision, Result, RuleViolation,
};
use wl_domain::proposal::{ProposalState, StaleReason};
use wl_domain::{ExternalInterface, RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn numbered(n: u32) -> RecordId {
    RecordId::from_bytes((u128::from(n) + 1).to_be_bytes())
}

fn at(second: u8) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(&format!("2027-03-01T10:00:{second:02}.000Z")).unwrap()
}

/// The audit event of audit row `seq`: the sequence number in the low eight bytes.
fn event(seq: AuditSeq) -> AuditEventId {
    let mut bytes = [0_u8; 16];
    bytes[8..].copy_from_slice(&u64::try_from(seq.0).unwrap().to_be_bytes());
    AuditEventId(RecordId::from_bytes(bytes))
}

struct Profile {
    root: tempfile::TempDir,
    store: SqliteBusinessStore,
}

impl Profile {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
        fs::create_dir_all(location.directory()).unwrap();
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: at(0),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location,
                lineage_id: id(200),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: at(0),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self { root, store }
    }

    /// A direct connection, for what the application cannot do.
    fn database(&self) -> rusqlite::Connection {
        let path = self
            .root
            .path()
            .join("datasets")
            .join(id(1).to_string())
            .join("business.sqlite");
        assert!(path.exists(), "{}", path.display());
        rusqlite::Connection::open(path).unwrap()
    }

    fn audit_rows(&self) -> i64 {
        self.database()
            .query_row("SELECT COUNT(*) FROM audit_event", [], |row| row.get(0))
            .unwrap()
    }
}

fn audit(proposal: RecordId) -> AuditEntry {
    AuditEntry {
        subject: Some(AuditSubject {
            kind: RecordKind::Proposal.code(),
            id: proposal,
        }),
        ..AuditEntry::succeeded(
            at(1),
            AuditActor::Cli,
            AuditAction::Business(OperationId::ProposalCreate),
        )
    }
}

fn new_proposal(n: u32) -> NewProposal {
    NewProposal {
        id: ProposalId(numbered(n)),
        idempotency_key: IdempotencyKey(format!("key-{n}")),
        kind: OperationId::InvoiceIssue,
        payload: r#"{"b":"2","a":"1.50"}"#.to_owned(),
        payload_sha256: format!("{n:064x}"),
        plan: r#"{"steps":[]}"#.to_owned(),
        plan_sha256: format!("{:064x}", n + 1_000),
        source: ExternalInterface::Cli,
        source_policy_revision: 3,
        origin_instance: id(1).to_string(),
        note: Some("for the owner".to_owned()),
        created_at: at(5),
        expires_at: at(59),
        targets: vec![
            RecordRevision {
                kind: RecordKind::Job,
                id: id(30),
                revision: 4,
            },
            RecordRevision {
                kind: RecordKind::Client,
                id: id(31),
                revision: 0,
            },
        ],
    }
}

fn insert(store: &SqliteBusinessStore, new: &NewProposal) {
    store.insert(new, audit(new.id.0)).unwrap();
}

fn change(to: ProposalState) -> StateChange {
    StateChange {
        to,
        reason: None,
        at: at(10),
    }
}

fn approve(store: &SqliteBusinessStore, proposal: &NewProposal) {
    store
        .transition(proposal.id, 1, &change(ProposalState::Approved), None)
        .unwrap();
}

fn result_of(event: AuditEventId) -> ProposalResult {
    ProposalResult {
        operation: OperationId::InvoiceIssue,
        records: vec![RecordRef {
            kind: RecordKind::Invoice,
            id: id(40),
            code: None,
            number: None,
        }],
        consequences: Vec::new(),
        audit_event: event,
    }
}

#[test]
fn fr_prop_02_repo_roundtrip() {
    let profile = Profile::new();
    let new = new_proposal(1);
    let before = profile.audit_rows();

    let stored = profile.store.insert(&new, audit(new.id.0)).unwrap();
    assert_eq!(stored.prepared, new);
    assert_eq!(stored.state, ProposalState::Prepared);
    assert_eq!(stored.revision, 1);

    let read = profile.store.get(new.id).unwrap();
    assert_eq!(read, stored);
    assert_eq!(read.prepared.payload.as_bytes(), new.payload.as_bytes());
    assert_eq!(read.prepared.payload_sha256, new.payload_sha256);
    assert_eq!(profile.audit_rows(), before + 1);

    let approved = profile
        .store
        .transition(new.id, 1, &change(ProposalState::Approved), None)
        .unwrap();
    assert_eq!(approved.state, ProposalState::Approved);
    assert_eq!(approved.revision, 2);
    assert_eq!(approved.reviewed_at, Some(at(10)));

    let stale_write = profile
        .store
        .transition(new.id, 1, &change(ProposalState::Rejected), None);
    assert_eq!(stale_write, Err(BackendError::Conflict));
    assert_eq!(
        profile.store.get(new.id).unwrap().state,
        ProposalState::Approved
    );
}

#[test]
fn what_was_prepared_cannot_be_changed_by_a_direct_update() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);

    let failure = profile
        .database()
        .execute("UPDATE act_proposal SET payload = '{}'", [])
        .unwrap_err()
        .to_string();

    assert!(failure.contains("immutable record"), "{failure}");
    assert_eq!(
        profile.store.get(new.id).unwrap().prepared.payload,
        new.payload
    );
}

#[test]
fn an_unknown_proposal_is_not_found_and_a_reused_key_is_refused() {
    let profile = Profile::new();
    let new = new_proposal(1);
    assert_eq!(profile.store.get(new.id), Err(BackendError::NotFound));
    assert_eq!(
        profile
            .store
            .transition(new.id, 1, &change(ProposalState::Approved), None),
        Err(BackendError::NotFound)
    );
    assert_eq!(profile.store.find_by_key(&new.idempotency_key), Ok(None));

    insert(&profile.store, &new);
    let found = profile.store.find_by_key(&new.idempotency_key).unwrap();
    assert_eq!(found.map(|record| record.prepared.id), Some(new.id));

    let mut again = new_proposal(2);
    again.idempotency_key = new.idempotency_key.clone();
    let rows = profile.audit_rows();
    assert_eq!(
        profile.store.insert(&again, audit(again.id.0)),
        Err(BackendError::IdempotencyMismatch)
    );
    assert_eq!(profile.audit_rows(), rows);
    assert_eq!(profile.store.get(again.id), Err(BackendError::NotFound));
}

#[test]
fn a_move_off_the_table_or_without_its_reason_is_refused() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);
    let invalid = Err(BackendError::Rule(RuleViolation::InvalidTransition));

    // Only the execute hook may reach `executed`.
    assert_eq!(
        profile
            .store
            .transition(new.id, 1, &change(ProposalState::Executed), None),
        invalid
    );
    let no_reason = change(ProposalState::Stale);
    assert_eq!(
        profile.store.transition(new.id, 1, &no_reason, None),
        Err(BackendError::InvalidValue)
    );

    let with_reason = StateChange {
        reason: Some(StaleReason::PolicyChanged),
        ..no_reason
    };
    let stale = profile
        .store
        .transition(new.id, 1, &with_reason, None)
        .unwrap();
    assert_eq!(stale.state, ProposalState::Stale);
    assert_eq!(stale.reason, Some(StaleReason::PolicyChanged));
    assert_eq!(
        profile
            .store
            .transition(new.id, 2, &change(ProposalState::Approved), None),
        invalid
    );
}

#[test]
fn a_transition_commits_its_audit_row_and_a_refused_one_leaves_none() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);
    let rows = profile.audit_rows();

    let refused = profile.store.transition(
        new.id,
        9,
        &change(ProposalState::Approved),
        Some(audit(new.id.0)),
    );
    assert_eq!(refused, Err(BackendError::Conflict));
    assert_eq!(profile.audit_rows(), rows);

    profile
        .store
        .transition(
            new.id,
            1,
            &change(ProposalState::Rejected),
            Some(audit(new.id.0)),
        )
        .unwrap();
    assert_eq!(profile.audit_rows(), rows + 1);
}

#[test]
fn a_recorded_failure_keeps_the_state_and_is_revision_checked() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);
    approve(&profile.store, &new);
    let failure = ErrorCode::of(BackendError::Busy);

    let recorded = profile.store.record_failure(new.id, 2, &failure).unwrap();
    assert_eq!(recorded.state, ProposalState::Approved);
    assert_eq!(recorded.last_failure, Some(failure.clone()));
    assert_eq!(recorded.revision, 3);
    assert_eq!(
        profile.store.record_failure(new.id, 2, &failure),
        Err(BackendError::Conflict)
    );
}

#[test]
fn a_failing_execution_leaves_the_proposal_approved_and_no_business_row() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);
    approve(&profile.store, &new);
    let rows = profile.audit_rows();

    let outcome = profile
        .store
        .mark_executed_in_tx(new.id, 2, at(20), &mut |tx| {
            tx.append_audit(audit(new.id.0))?;
            Err(BackendError::Cancelled)
        });

    assert_eq!(outcome, Err(BackendError::Cancelled));
    let kept = profile.store.get(new.id).unwrap();
    assert_eq!((kept.state, kept.revision), (ProposalState::Approved, 2));
    assert_eq!(profile.audit_rows(), rows);
}

#[test]
fn a_result_that_cannot_be_stored_takes_the_business_write_with_it() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);
    approve(&profile.store, &new);
    let rows = profile.audit_rows();

    // The result names an audit row that does not exist.
    let outcome = profile
        .store
        .mark_executed_in_tx(new.id, 2, at(20), &mut |tx| {
            tx.append_audit(audit(new.id.0))?;
            Ok(result_of(event(AuditSeq(9_999))))
        });

    assert!(outcome.is_err());
    assert_eq!(
        profile.store.get(new.id).unwrap().state,
        ProposalState::Approved
    );
    assert_eq!(profile.audit_rows(), rows);
}

#[test]
fn an_execution_stores_its_result_and_closes_the_proposal() {
    let profile = Profile::new();
    let new = new_proposal(1);
    insert(&profile.store, &new);

    let early = profile
        .store
        .mark_executed_in_tx(new.id, 1, at(20), &mut |_| {
            panic!("a proposal that is not approved never runs")
        });
    assert_eq!(
        early,
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    );

    approve(&profile.store, &new);
    let outdated = profile
        .store
        .mark_executed_in_tx(new.id, 1, at(20), &mut |_| panic!("never runs"));
    assert_eq!(outdated, Err(BackendError::Conflict));

    let mut expected = None;
    let done = profile
        .store
        .mark_executed_in_tx(new.id, 2, at(20), &mut |tx| {
            let seq = tx.append_audit(audit(new.id.0))?;
            let result = result_of(event(seq));
            expected = Some((seq, result.clone()));
            Ok(result)
        })
        .unwrap();

    let (seq, result) = expected.unwrap();
    assert_eq!(done.state, ProposalState::Executed);
    assert_eq!(done.revision, 3);
    assert_eq!(done.executed_at, Some(at(20)));
    assert_eq!(done.audit_event, Some(event(seq)));
    let stored: serde_json::Value = serde_json::from_str(&done.result.unwrap()).unwrap();
    assert_eq!(stored, serde_json::to_value(&result).unwrap());

    let again = profile
        .store
        .mark_executed_in_tx(new.id, 3, at(21), &mut |_| panic!("never runs"));
    assert_eq!(
        again,
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    );
}

fn page(
    store: &SqliteBusinessStore,
    query: &ProposalQuery,
) -> (Vec<ProposalId>, bool, ProposalQuery) {
    let page = store.list(query).unwrap();
    let ids = page.rows.iter().map(|record| record.prepared.id).collect();
    let next = ProposalQuery {
        page: PageRequest {
            limit: query.page.limit,
            cursor: page.next.clone(),
        },
        ..query.clone()
    };
    (ids, page.next.is_some(), next)
}

#[test]
fn a_list_of_120_pages_100_then_20_in_a_stable_order() {
    let profile = Profile::new();
    // Every row has the same creation time, so the order rests on the id.
    for n in 0..120 {
        insert(&profile.store, &new_proposal(n));
    }

    let first = ProposalQuery::default();
    let (head, more, next) = page(&profile.store, &first);
    assert_eq!((head.len(), more), (100, true));
    let (tail, more, _) = page(&profile.store, &next);
    assert_eq!((tail.len(), more), (20, false));

    let all: Vec<ProposalId> = head.into_iter().chain(tail).collect();
    let expected: Vec<ProposalId> = (0..120).map(|n| ProposalId(numbered(n))).collect();
    assert_eq!(all, expected);
    assert_eq!(page(&profile.store, &first).0, expected[..100]);
}

#[test]
fn a_list_filters_by_state_and_source_and_refuses_a_forged_cursor() {
    let profile = Profile::new();
    let mut from_mcp = new_proposal(2);
    from_mcp.source = ExternalInterface::Mcp;
    for proposal in [new_proposal(0), new_proposal(1), from_mcp] {
        insert(&profile.store, &proposal);
    }
    approve(&profile.store, &new_proposal(1));

    let approved = ProposalQuery {
        state: Some(ProposalState::Approved),
        ..ProposalQuery::default()
    };
    assert_eq!(page(&profile.store, &approved).0, [new_proposal(1).id]);
    let mcp = ProposalQuery {
        source: Some(ExternalInterface::Mcp),
        ..ProposalQuery::default()
    };
    assert_eq!(page(&profile.store, &mcp).0, [new_proposal(2).id]);

    let small = ProposalQuery {
        page: PageRequest {
            limit: Some(2),
            cursor: None,
        },
        ..ProposalQuery::default()
    };
    let (_, more, next) = page(&profile.store, &small);
    assert!(more);
    assert_eq!(page(&profile.store, &next).0, [new_proposal(2).id]);

    let forged = ProposalQuery {
        page: PageRequest {
            limit: None,
            cursor: Some(wl_backend_api::Cursor("00~x~y~z".to_owned())),
        },
        ..ProposalQuery::default()
    };
    assert!(profile.store.list(&forged).is_err());
    let _: Result<()> = Ok(());
}
