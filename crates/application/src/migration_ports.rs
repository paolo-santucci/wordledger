//! The ports of the TO3000 migration: runs and their source files, the map of
//! deterministic ids, opaque payloads, the skip log and the signoff.
//!
//! All are object-safe, so a service holds them as `&mut dyn` and the backend
//! composes the concrete stores. Each method is one statement of the store's
//! transaction: a service that stages rows, maps ids and moves the run to
//! `reconciled` does so on one transaction, so an interrupted run leaves either
//! the previous state or the next, never a half-written one. None of them
//! receives or returns a cell value: only names, codes, counts and digests.

use wl_backend_api::{MigrationRunId, Result, Signoff, SkipLine, SourceFileInfo};
use wl_domain::{RecordId, UtcTimestamp};

/// The state of a run, as `mig_run.state` stores it. Staged, then reconciled,
/// then signed off and activated; rejected and abandoned end a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MigrationRunState {
    Staged,
    Reconciled,
    SignedOff,
    Activated,
    Rejected,
    Abandoned,
}

impl MigrationRunState {
    pub const ALL: [Self; 6] = [
        Self::Staged,
        Self::Reconciled,
        Self::SignedOff,
        Self::Activated,
        Self::Rejected,
        Self::Abandoned,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Staged => "staged",
            Self::Reconciled => "reconciled",
            Self::SignedOff => "signed_off",
            Self::Activated => "activated",
            Self::Rejected => "rejected",
            Self::Abandoned => "abandoned",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.code() == code)
    }
}

/// What a run stores when it starts. The source set digest is unique: staging
/// the same files again finds the run it already made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMigrationRun {
    pub id: MigrationRunId,
    /// SHA-256 over the names and digests of the source files, in name order.
    pub source_set_sha256: String,
    pub mapping_version: String,
    pub mapping_sha256: String,
    pub tool_version: String,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMigrationRun {
    pub run: NewMigrationRun,
    pub state: MigrationRunState,
    /// The digest of the latest reconciliation report, once there is one.
    pub report_sha256: Option<String>,
    pub updated_at: UtcTimestamp,
}

/// Runs and their source files.
pub trait MigrationStaging {
    /// Stores the run and its files together, in the `staged` state.
    fn insert_run(&mut self, run: &NewMigrationRun, files: &[SourceFileInfo]) -> Result<()>;
    fn run(&mut self, id: MigrationRunId) -> Result<Option<StoredMigrationRun>>;
    /// The run staged from this source set, if any.
    fn run_for_source_set(&mut self, source_set_sha256: &str)
    -> Result<Option<StoredMigrationRun>>;
    fn source_files(&mut self, id: MigrationRunId) -> Result<Vec<SourceFileInfo>>;
    /// Moves a run from `from` to `to`, recording the report digest when there
    /// is one. A run that is not in `from` is an `INVALID_TRANSITION` rule
    /// violation; a missing run is `NOT_FOUND`.
    fn move_run(
        &mut self,
        id: MigrationRunId,
        from: MigrationRunState,
        to: MigrationRunState,
        report_sha256: Option<&str>,
        at: UtcTimestamp,
    ) -> Result<()>;
}

/// A source row and the record derived from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdMapping {
    pub source_table: String,
    pub source_key: String,
    /// The kind of record the id names, as the engine spells it.
    pub target_kind: String,
    pub target_id: RecordId,
}

/// The map of deterministic ids. An interrupted run retried derives the same
/// ids, so the map is keyed by source table and key alone.
pub trait MigrationIdMap {
    /// A repeat with the same target does nothing; another target for the same
    /// source row is `IDEMPOTENCY_KEY_REUSED`.
    fn put_id(&mut self, run: MigrationRunId, mapping: &IdMapping) -> Result<()>;
    fn target_of(&mut self, source_table: &str, source_key: &str) -> Result<Option<IdMapping>>;
}

/// A column the mapping does not interpret, kept byte-exact as a blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpaquePayload {
    pub source_table: String,
    pub source_key: String,
    pub column: String,
    pub blob_sha256: String,
}

/// The content store of opaque columns. The blob itself is written through the
/// content store; this port records which cell it belongs to.
pub trait MigrationPayloads {
    fn put_payload(&mut self, run: MigrationRunId, payload: &OpaquePayload) -> Result<()>;
    fn payloads(&mut self, run: MigrationRunId) -> Result<Vec<OpaquePayload>>;
}

/// Tables skipped by the denylist: table, reason code and count only.
pub trait MigrationSkipLog {
    fn record_skip(&mut self, run: MigrationRunId, line: &SkipLine) -> Result<()>;
    fn skipped(&mut self, run: MigrationRunId) -> Result<Vec<SkipLine>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSignoff {
    pub run: MigrationRunId,
    /// The report the owner decided on.
    pub report_sha256: String,
    pub decision: Signoff,
    pub signed_at: UtcTimestamp,
}

/// The owner's decision. Insert-only: a run is signed once.
pub trait MigrationSignoffs {
    /// A second signoff of the same run is an `INVALID_TRANSITION` rule
    /// violation.
    fn record_signoff(&mut self, signoff: &StoredSignoff) -> Result<()>;
    fn signoff(&mut self, run: MigrationRunId) -> Result<Option<StoredSignoff>>;
}
