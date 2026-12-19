//! Action proposals over the local profile (AD-25, AD-26).
//!
//! An external caller prepares a proposal under its own policy; only the owner,
//! through `GuiBackend`, reviews, decides and executes. Every read computes the
//! effective state afresh, so nothing here needs a policy change to be written
//! down for a proposal to stop being executable.
//!
//! The caller's gate covers the proposal operation and its own fields. The
//! request nested in the proposal is not checked against the caller's allowlist:
//! it is judged by the target operation's own dry run, run with the owner's
//! authority, which is also what the owner later confirms.

mod execution;
mod ports;
mod view;

#[cfg(test)]
mod tests;

use wl_application::proposals::execute::{Module, dispatch, execute_finance, execute_other};
use wl_application::proposals::{
    DryRunner, ProposalRecord, ProposalService, ProposalStore, decode_payload,
};
use wl_application::{AccessGate, LockKind, ProfileLock};
use wl_backend_api::{
    BackendError, CancelToken, CreateProposal, ErrorCode, FieldId, OperationId, Page, Plan,
    ProgressSink, ProposalId, ProposalOutcome, ProposalQuery, ProposalReview, ProposalState,
    ProposalView, ProposedAction, Result,
};
use wl_persistence::{Sha256Fingerprinter, SqliteBusinessStore};
use wl_platform::RandomIdSource;

use self::execution::{ExecutingStore, OwnerActions};
use self::ports::{OwnerDryRun, ProfilePolicy, ProfileRevisions};
use self::view::view_of;
use crate::{Caller, LocalBackend, SharedClock};

/// The ports of one request, over the active dataset.
struct Ports {
    owner: LocalBackend,
    store: SqliteBusinessStore,
    policy: ProfilePolicy,
    revisions: ProfileRevisions,
    dry_runner: OwnerDryRun,
    clock: SharedClock,
    ids: RandomIdSource,
}

impl Ports {
    fn new(local: &LocalBackend) -> Self {
        let mut owner = local.clone();
        owner.caller = Caller::Gui;
        Self {
            store: local.store(),
            policy: ProfilePolicy {
                path: local.policy_path(),
            },
            revisions: ProfileRevisions {
                store: local.store(),
                catalog: local.catalog(),
            },
            dry_runner: OwnerDryRun {
                owner: owner.clone(),
            },
            clock: SharedClock(std::sync::Arc::clone(&local.clock)),
            ids: RandomIdSource,
            owner,
        }
    }

    /// The use cases, writing proposals through `store`.
    fn service<'a>(
        &'a self,
        store: &'a dyn ProposalStore,
    ) -> ProposalService<'a, Sha256Fingerprinter> {
        ProposalService {
            store,
            policy: &self.policy,
            revisions: &self.revisions,
            dry_runner: &self.dry_runner,
            clock: &self.clock,
            ids: &self.ids,
            fingerprinter: &Sha256Fingerprinter,
        }
    }

    fn view(&self, record: &ProposalRecord) -> Result<ProposalView> {
        let effective = self.service(&self.store).effective(record)?;
        view_of(record, effective)
    }
}

/// Review, decision and execution belong to the owner's graphical interface.
fn require_owner(local: &LocalBackend) -> Result<()> {
    match local.caller {
        Caller::Gui => Ok(()),
        Caller::Diagnostics | Caller::External(_) => Err(BackendError::AccessDenied),
    }
}

/// Runs `action` as `op`: the caller is admitted, the dataset is held shared and
/// the policy cannot change until `action` returns.
fn admitted<T>(
    local: &LocalBackend,
    op: OperationId,
    fields: &[FieldId],
    action: impl FnOnce() -> Result<T>,
) -> Result<T> {
    local.precheck(op)?;
    let _held = local.locks()?.acquire(LockKind::DatasetShared)?;
    local.gate().guarded(op, fields, |_| action())
}

/// The owner acts under no policy, but the dataset is held shared all the same.
fn owned<T>(local: &LocalBackend, action: impl FnOnce() -> Result<T>) -> Result<T> {
    require_owner(local)?;
    let _held = local.locks()?.acquire(LockKind::DatasetShared)?;
    action()
}

/// A target that the CLI does not confirm, or that MCP is offered, would let a
/// proposal reach an operation the registry keeps from the caller.
fn checked(req: &CreateProposal) -> Result<()> {
    req.validate()?;
    match ProposedAction::exposure_violation(&[req.action.target()]) {
        Some(_) => Err(BackendError::Unsupported),
        None => Ok(()),
    }
}

fn create_fields(req: &CreateProposal) -> Vec<FieldId> {
    let mut fields = vec![FieldId::ProposalKind, FieldId::ProposalPayload];
    if req.note.is_some() {
        fields.push(FieldId::ProposalNote);
    }
    fields
}

pub(super) fn simulate_proposal(local: &LocalBackend, req: &CreateProposal) -> Result<Plan> {
    admitted(local, OperationId::ProposalSimulate, &[], || {
        checked(req)?;
        Ok(Ports::new(local).dry_runner.dry_run(&req.action)?.plan)
    })
}

pub(super) fn create_proposal(local: &LocalBackend, req: &CreateProposal) -> Result<ProposalView> {
    // A proposal is prepared for an external interface, whose policy it is later
    // compared with. The owner has none, so the owner prepares nothing.
    let Caller::External(source) = local.caller else {
        checked(req)?;
        return Err(BackendError::AccessDenied);
    };
    admitted(
        local,
        OperationId::ProposalCreate,
        &create_fields(req),
        || {
            checked(req)?;
            let ports = Ports::new(local);
            let record = ports.service(&ports.store).prepare(req, source)?;
            ports.view(&record)
        },
    )
}

pub(super) fn list_proposals(
    local: &LocalBackend,
    query: &ProposalQuery,
) -> Result<Page<ProposalView>> {
    admitted(local, OperationId::ProposalList, &[], || {
        let ports = Ports::new(local);
        let page = ports.store.list(query)?;
        let rows = page
            .rows
            .iter()
            .map(|record| ports.view(record))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next: page.next,
            total: None,
        })
    })
}

pub(super) fn get_proposal(local: &LocalBackend, id: ProposalId) -> Result<ProposalView> {
    admitted(local, OperationId::ProposalGet, &[], || {
        let ports = Ports::new(local);
        ports.view(&ports.store.get(id)?)
    })
}

/// The stored proposal beside a fresh dry run of its payload. Nothing is read
/// from, or written to, the caller's policy.
pub(super) fn review_proposal(local: &LocalBackend, id: ProposalId) -> Result<ProposalReview> {
    owned(local, || {
        let ports = Ports::new(local);
        let record = ports.store.get(id)?;
        let proposal = ports.view(&record)?;
        let fresh = decode_payload(&record.prepared.payload)
            .and_then(|action| ports.dry_runner.dry_run(&action));
        let executable = proposal.state == ProposalState::Approved
            && fresh
                .as_ref()
                .is_ok_and(|dry| dry.plan_sha256 == record.prepared.plan_sha256);
        Ok(ProposalReview {
            proposal,
            current: fresh.map(|dry| dry.plan).map_err(ErrorCode::of),
            executable,
        })
    })
}

pub(super) fn approve_proposal(
    local: &LocalBackend,
    id: ProposalId,
    expected_revision: i64,
) -> Result<ProposalView> {
    owned(local, || {
        let ports = Ports::new(local);
        let record = ports.service(&ports.store).approve(id, expected_revision)?;
        ports.view(&record)
    })
}

pub(super) fn reject_proposal(
    local: &LocalBackend,
    id: ProposalId,
    expected_revision: i64,
) -> Result<ProposalView> {
    owned(local, || {
        let ports = Ports::new(local);
        let record = ports.service(&ports.store).reject(id, expected_revision)?;
        ports.view(&record)
    })
}

/// There is no stage of an execution to report: the target operation runs as it
/// does from the graphical interface, and its own stages are not surfaced.
pub(super) fn execute_proposal(
    local: &LocalBackend,
    id: ProposalId,
    expected_revision: i64,
    cancel: &CancelToken,
    _progress: &dyn ProgressSink,
) -> Result<ProposalOutcome> {
    owned(local, || {
        let ports = Ports::new(local);
        execute_with(&ports, &ports.store, id, expected_revision, cancel)
    })
}

/// Executes through `store`, which a test may replace.
fn execute_with(
    ports: &Ports,
    store: &dyn ProposalStore,
    id: ProposalId,
    expected_revision: i64,
    cancel: &CancelToken,
) -> Result<ProposalOutcome> {
    let executing = ExecutingStore { inner: store };
    let service = ports.service(&executing);
    let action = decode_payload(&store.get(id)?.prepared.payload)?;
    let actions = OwnerActions {
        owner: &ports.owner,
        cancel,
        audit: &ports.store,
        clock: &ports.clock,
        proposal: id,
    };
    match dispatch(&action).module {
        Module::Finance => execute_finance(&service, &actions, id, expected_revision),
        Module::Other => execute_other(&service, &actions, id, expected_revision),
    }
}
