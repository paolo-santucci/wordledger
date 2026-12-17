//! The ports of the proposal use cases. All are object-safe, so a service holds
//! them as `&dyn` and the backend composes the concrete stores.

use wl_backend_api::{
    AuditEventId, ErrorCode, IdempotencyKey, OperationId, Page, Plan, PlanToken, PolicyRecord,
    ProposalId, ProposalQuery, ProposalResult, ProposedAction, RecordRevision, Result,
};
use wl_domain::proposal::{ExpectedRevision, ProposalState, StaleReason};
use wl_domain::{ExternalInterface, UtcTimestamp};

use crate::{AuditEntry, BusinessTx};

/// What the prepare step stores. Canonical payload and plan are kept as the
/// exact text that was hashed, so a read returns the bytes that were digested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProposal {
    pub id: ProposalId,
    pub idempotency_key: IdempotencyKey,
    pub kind: OperationId,
    pub payload: String,
    pub payload_sha256: String,
    pub plan: String,
    pub plan_sha256: String,
    pub source: ExternalInterface,
    pub source_policy_revision: i64,
    /// Identifies the dataset the proposal was prepared against.
    pub origin_instance: String,
    pub note: Option<String>,
    pub created_at: UtcTimestamp,
    pub expires_at: UtcTimestamp,
    pub targets: Vec<RecordRevision>,
}

/// A stored proposal. `state` is the stored state: the effective state is
/// computed on read, never persisted here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRecord {
    pub prepared: NewProposal,
    pub state: ProposalState,
    pub reason: Option<StaleReason>,
    pub last_failure: Option<ErrorCode>,
    pub reviewed_at: Option<UtcTimestamp>,
    pub executed_at: Option<UtcTimestamp>,
    /// Canonical JSON of the [`ProposalResult`], once executed.
    pub result: Option<String>,
    pub audit_event: Option<AuditEventId>,
    pub revision: i64,
}

/// A move along the transition table of `wl_domain::proposal::transition`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateChange {
    pub to: ProposalState,
    /// Required when `to` is `Stale`.
    pub reason: Option<StaleReason>,
    pub at: UtcTimestamp,
}

/// Proposal persistence. Writes are revision-checked: a stale
/// `expected_revision` is `REVISION_CONFLICT`.
pub trait ProposalStore: Send + Sync {
    /// Stores the proposal, its targets and `audit` in one transaction. A key
    /// already stored is refused; the caller looks it up with
    /// [`ProposalStore::find_by_key`] first.
    fn insert(&self, new: &NewProposal, audit: AuditEntry) -> Result<ProposalRecord>;
    /// `NOT_FOUND` if there is no such proposal.
    fn get(&self, id: ProposalId) -> Result<ProposalRecord>;
    fn find_by_key(&self, key: &IdempotencyKey) -> Result<Option<ProposalRecord>>;
    /// Keyset-paged, in a stable order.
    fn list(&self, query: &ProposalQuery) -> Result<Page<ProposalRecord>>;
    /// Moves the state and bumps the revision; `audit` commits with it.
    fn transition(
        &self,
        id: ProposalId,
        expected_revision: i64,
        change: &StateChange,
        audit: Option<AuditEntry>,
    ) -> Result<ProposalRecord>;
    /// Keeps the state and stores why the last execution attempt failed.
    fn record_failure(
        &self,
        id: ProposalId,
        expected_revision: i64,
        failure: &ErrorCode,
    ) -> Result<ProposalRecord>;
    /// Runs `run` and the `executed` transition in one transaction: if either
    /// fails, neither is applied. The proposal must be `approved`.
    fn mark_executed_in_tx(
        &self,
        id: ProposalId,
        expected_revision: i64,
        executed_at: UtcTimestamp,
        run: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord>;
}

/// The access policy of each external interface.
pub trait PolicySource: Send + Sync {
    /// Mode and revision of `interface`; a failure is never read as "allowed".
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord>;
}

/// The facts a proposal is compared against when it is read or executed.
pub trait RevisionLookup: Send + Sync {
    fn dataset_instance(&self) -> Result<String>;
    /// The current revision of each record. A record that no longer exists is
    /// omitted, so it does not match what the proposal expected.
    fn revisions(&self, records: &[RecordRevision]) -> Result<Vec<ExpectedRevision>>;
}

/// A target operation's dry run: the plan and its digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryRun {
    pub plan: Plan,
    pub plan_sha256: String,
}

/// Runs the target's own dry run; nothing is written.
pub trait DryRunner: Send + Sync {
    fn dry_run(&self, action: &ProposedAction) -> Result<DryRun>;
}

/// What the owner's execution applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionOrder {
    pub action: ProposedAction,
    /// The token of the fresh dry run that equals the stored plan.
    pub plan: PlanToken,
    pub idempotency_key: IdempotencyKey,
}

/// Applies a target operation inside the transaction of
/// [`ProposalStore::mark_executed_in_tx`].
pub trait Executor: Send + Sync {
    fn execute(&self, order: &ExecutionOrder, tx: &mut dyn BusinessTx) -> Result<ProposalResult>;
}
