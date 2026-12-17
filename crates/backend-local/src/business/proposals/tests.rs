//! The composition with its time and its stores under the test's control: the
//! expiry boundary, a policy commit that nothing follows (EC-12) and a failed
//! final write. Every clock here is a `FixedClock`.

use std::sync::Arc;

use tempfile::TempDir;
use wl_application::proposals::{NewProposal, ProposalRecord, ProposalStore, StateChange};
use wl_application::{AuditEntry, BusinessTx};
use wl_backend_api::{
    AccessMode, BackendError, CancelToken, ClientId, CreateProposal, CrmBackend, DatasetAdmin,
    ErrorCode, ExternalInterface, IdempotencyKey, NewClient, OperationStage, Page, PartyKind,
    PolicyAdmin, ProgressSink, ProposalAdmin, ProposalBackend, ProposalId, ProposalOutcome,
    ProposalQuery, ProposalResult, ProposalState, ProposalView, ProposedAction, RecordTarget,
    Result, StaleReason, UserConfirmed,
};
use wl_domain::{FixedClock, UtcTimestamp};

use super::{Ports, execute_with};
use crate::{GuiBackend, LocalBackend};

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

struct World {
    _dir: TempDir,
    clock: Arc<FixedClock>,
    gui: GuiBackend,
    mcp: LocalBackend,
}

fn start() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-03-02T09:00:00.000Z").unwrap()
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(FixedClock::new(start()));
    let gui = GuiBackend::initialize(dir.path(), clock.clone()).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    let revision = gui.policy(ExternalInterface::Mcp).unwrap().revision;
    gui.set_policy(
        ExternalInterface::Mcp,
        AccessMode::ReadWrite,
        revision,
        true,
    )
    .unwrap();
    let mut mcp = LocalBackend::external(dir.path().into(), ExternalInterface::Mcp);
    mcp.clock = clock.clone();
    World {
        _dir: dir,
        clock,
        gui,
        mcp,
    }
}

fn client(gui: &GuiBackend) -> (ClientId, i64) {
    let request = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic client".into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    let view = gui.create_client(&request, None).unwrap();
    (view.id, view.revision)
}

/// An approved proposal to archive a new client.
fn approved(world: &World) -> (ClientId, ProposalView) {
    let (client, revision) = client(&world.gui);
    let prepared = world
        .mcp
        .create_proposal(&CreateProposal {
            action: ProposedAction::ClientArchive(RecordTarget {
                id: client,
                expected_revision: revision,
            }),
            note: None,
            idempotency_key: IdempotencyKey("tests-1".into()),
        })
        .unwrap();
    let view = world
        .gui
        .approve_proposal(prepared.id, prepared.revision)
        .unwrap();
    (client, view)
}

fn archived(world: &World, client: ClientId) -> bool {
    world.gui.client(client).unwrap().archived_at.is_some()
}

#[test]
fn fr_prop_02_a_proposal_expires_at_its_expiry_and_not_before() {
    let world = world();
    let (client, view) = approved(&world);
    let before = view.expires_at.checked_add_millis(-1).unwrap();
    world.clock.set(before);
    assert_eq!(
        world.gui.get_proposal(view.id).unwrap().state,
        ProposalState::Approved
    );

    world.clock.set(view.expires_at);
    let seen = world.gui.get_proposal(view.id).unwrap();
    assert_eq!((seen.state, seen.reason), (ProposalState::Expired, None));
    let outcome =
        world
            .gui
            .execute_proposal(view.id, view.revision, &CancelToken::default(), &Quiet);
    assert_eq!(outcome, Ok(ProposalOutcome::Expired));
    assert!(!archived(&world, client));
}

/// Fails what writes a proposal, and everything after the policy commit that a
/// crash would have lost; reads go through.
struct Faulty<'a> {
    inner: &'a dyn ProposalStore,
    writes: bool,
    final_commit: bool,
}

impl ProposalStore for Faulty<'_> {
    fn insert(&self, new: &NewProposal, audit: AuditEntry) -> Result<ProposalRecord> {
        match self.writes {
            true => Err(BackendError::Storage),
            false => self.inner.insert(new, audit),
        }
    }

    fn get(&self, id: ProposalId) -> Result<ProposalRecord> {
        self.inner.get(id)
    }

    fn find_by_key(&self, key: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
        self.inner.find_by_key(key)
    }

    fn list(&self, query: &ProposalQuery) -> Result<Page<ProposalRecord>> {
        self.inner.list(query)
    }

    fn transition(
        &self,
        id: ProposalId,
        expected_revision: i64,
        change: &StateChange,
        audit: Option<AuditEntry>,
    ) -> Result<ProposalRecord> {
        match self.writes {
            true => Err(BackendError::Storage),
            false => self.inner.transition(id, expected_revision, change, audit),
        }
    }

    fn record_failure(
        &self,
        id: ProposalId,
        expected_revision: i64,
        failure: &ErrorCode,
    ) -> Result<ProposalRecord> {
        match self.writes {
            true => Err(BackendError::Storage),
            false => self.inner.record_failure(id, expected_revision, failure),
        }
    }

    fn mark_executed_in_tx(
        &self,
        id: ProposalId,
        expected_revision: i64,
        executed_at: UtcTimestamp,
        run: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        match self.writes || self.final_commit {
            true => Err(BackendError::Storage),
            false => self
                .inner
                .mark_executed_in_tx(id, expected_revision, executed_at, run),
        }
    }
}

/// EC-12: the policy commit succeeded, and the update that would have recorded
/// it fails. The proposal is stale on read all the same, and executing it
/// performs nothing and needs to write nothing.
#[test]
fn ec_12_a_failed_update_after_a_policy_commit_still_blocks_execution() {
    let world = world();
    let (client, view) = approved(&world);
    let revision = world.gui.policy(ExternalInterface::Mcp).unwrap().revision;
    world
        .gui
        .set_policy(ExternalInterface::Mcp, AccessMode::Disabled, revision, true)
        .unwrap();

    let ports = Ports::new(world.gui.local());
    let dead = Faulty {
        inner: &ports.store,
        writes: true,
        final_commit: true,
    };
    let outcome = execute_with(
        &ports,
        &dead,
        view.id,
        view.revision,
        &CancelToken::default(),
    );
    assert_eq!(
        outcome,
        Ok(ProposalOutcome::Stale(StaleReason::SourceRevoked))
    );
    assert!(!archived(&world, client));
    let seen = world.gui.get_proposal(view.id).unwrap();
    assert_eq!(seen.state, ProposalState::Stale);
    assert_eq!(seen.reason, Some(StaleReason::SourceRevoked));
}

/// The use case commits and the final write fails: the effect stands once, the
/// proposal is no longer executable, and trying again performs nothing.
#[test]
fn a_failed_mark_does_not_run_twice() {
    let world = world();
    let (client, view) = approved(&world);
    let ports = Ports::new(world.gui.local());
    let failing = Faulty {
        inner: &ports.store,
        writes: false,
        final_commit: true,
    };

    let first = execute_with(
        &ports,
        &failing,
        view.id,
        view.revision,
        &CancelToken::default(),
    );
    assert_eq!(first, Err(BackendError::Storage));
    assert!(archived(&world, client), "the archive was applied");
    let archived_once = world.gui.client(client).unwrap();
    let seen = world.gui.get_proposal(view.id).unwrap();
    assert_eq!(seen.state, ProposalState::Stale);
    assert_eq!(seen.reason, Some(StaleReason::RevisionChanged));

    let again = world
        .gui
        .execute_proposal(view.id, view.revision, &CancelToken::default(), &Quiet);
    assert_eq!(
        again,
        Ok(ProposalOutcome::Stale(StaleReason::RevisionChanged))
    );
    assert_eq!(world.gui.client(client).unwrap(), archived_once);
}
