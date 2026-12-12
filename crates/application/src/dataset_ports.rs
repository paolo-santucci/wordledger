//! Ports for the dataset files, the profile registry and the profile layout.
//! Paths come from [`DatasetLayout`]; no connection crosses a port.

use std::path::{Path, PathBuf};

use wl_backend_api::{
    BackendError, CopyAsideReport, DatasetState, Language, ProtectionInfo, Result,
};
use wl_domain::{FileSummary, RecordId, UtcTimestamp};

use crate::{AuditAction, AuditActor, AuditEntry, AuditSeq};

const DATABASE_FILE: &str = "business.sqlite";

/// The directory that holds one business store and its sidecar files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatasetLocation {
    directory: PathBuf,
}

impl DatasetLocation {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn database(&self) -> PathBuf {
        self.directory.join(DATABASE_FILE)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectDepth {
    /// The cheap checks run before every operation.
    Ordinary,
    /// Adds the integrity and schema fingerprint checks.
    Startup,
}

/// Identity written into a new store, with the actor of its first audit row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDatasetInfo {
    pub lineage_id: RecordId,
    pub synthetic: bool,
    pub created_at: UtcTimestamp,
    pub created_by_version: String,
    pub actor: AuditActor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationOutcome {
    pub from: u32,
    pub to: u32,
}

/// What a database snapshot holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotInfo {
    pub schema_version: u32,
    /// Lowercase hex digest of the snapshot file.
    pub sha256: String,
    /// Latest audit row in the snapshot, when its schema has an audit table.
    pub audit_seq: Option<AuditSeq>,
}

/// The business database files (implemented by `wl-persistence`).
pub trait DatasetFiles: Send + Sync {
    /// Classifies the store without creating or modifying a business file.
    fn inspect(&self, location: &DatasetLocation, depth: InspectDepth) -> Result<DatasetState>;
    /// Fails if the database file already exists.
    fn create(&self, location: &DatasetLocation, info: NewDatasetInfo) -> Result<()>;
    /// Applies every pending step and `audit` in one transaction.
    fn migrate(&self, location: &DatasetLocation, audit: AuditEntry) -> Result<MigrationOutcome>;
    /// Consistent copy of the database into `target` through the Backup API.
    fn snapshot(&self, source: &DatasetLocation, target: &Path) -> Result<SnapshotInfo>;
    /// Reopens a snapshot read-only and checks its integrity.
    fn verify_snapshot(&self, snapshot: &Path) -> Result<SnapshotInfo>;
    /// Byte copy of a damaged store's files into `target`, originals untouched.
    fn copy_aside(&self, source: &DatasetLocation, target: &Path) -> Result<CopyAsideReport>;
    /// True only when a completed copy under `quarantine` matches the current
    /// files of `source`.
    fn copied_aside(&self, source: &DatasetLocation, quarantine: &Path) -> Result<bool>;
    /// The lineage a migrated store records about itself. Fails closed unless
    /// the adapter can read it: a registry row must never name another one.
    fn lineage_id(&self, _location: &DatasetLocation) -> Result<RecordId> {
        Err(BackendError::Storage)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveDataset {
    pub instance: RecordId,
    pub location: DatasetLocation,
    pub epoch: u32,
    pub synthetic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatasetOrigin {
    Created,
    Adopted,
    Restored,
    Fixture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacedState {
    Retained,
    Damaged,
}

/// The store an activation takes over from. It is registered if it has no row
/// yet, as for a legacy store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedDataset {
    pub instance: RecordId,
    pub location: DatasetLocation,
    pub state: ReplacedState,
}

/// A dataset to register and make the active one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activation {
    pub instance: RecordId,
    pub location: DatasetLocation,
    pub lineage_id: RecordId,
    pub synthetic: bool,
    pub origin: DatasetOrigin,
    pub epoch: u32,
    pub activated_at: UtcTimestamp,
    pub replaced: Option<ReplacedDataset>,
}

/// A verified local snapshot taken before an operation that may replace data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectionRecord {
    pub id: RecordId,
    pub location: PathBuf,
    pub instance: RecordId,
    pub operation: AuditAction,
    pub snapshot: SnapshotInfo,
    pub created_at: UtcTimestamp,
}

/// The dataset registry and preferences (implemented by `wl-persistence`).
/// Reads never create the registry.
pub trait ProfileCatalog: Send + Sync {
    /// Creates the registry if absent, without any dataset row. It must exist
    /// before the first dataset directory does.
    fn prepare(&self) -> Result<()>;
    fn active(&self) -> Result<Option<ActiveDataset>>;
    /// Registers and activates in one transaction.
    fn register_and_activate(&self, change: Activation) -> Result<ActiveDataset>;
    fn record_protection_snapshot(&self, record: ProtectionRecord) -> Result<()>;
    fn latest_protection_snapshot(&self) -> Result<Option<ProtectionInfo>>;
    /// Records the lineage a registered dataset took from the data loaded into
    /// it. Fails closed unless the adapter can write it.
    fn record_lineage(&self, _instance: RecordId, _lineage_id: RecordId) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Every instance that has a row, whatever its state. Fails closed unless
    /// the adapter can list them: an incomplete list would orphan real data.
    fn registered_instances(&self) -> Result<Vec<RecordId>> {
        Err(BackendError::Storage)
    }
    fn language(&self) -> Result<Language>;
    fn set_language(&self, language: Language) -> Result<()>;
}

/// The parts of a synthetic dataset that live outside its database: managed
/// files stored by content, and the fixture manifest beside the database.
pub trait FixtureArtifacts: Send + Sync {
    /// Removes the manifest and every content file. Only for a dataset whose
    /// database refers to none.
    fn clear(&self, location: &DatasetLocation) -> Result<()>;
    /// Stores `bytes` under their digest `sha256`.
    fn write_content(&self, location: &DatasetLocation, sha256: &str, bytes: &[u8]) -> Result<()>;
    /// What the stored files are now, from their bytes and not from their names.
    fn content_summary(&self, location: &DatasetLocation) -> Result<FileSummary>;
    /// Returns the SHA-256 of the manifest written.
    fn write_manifest(&self, location: &DatasetLocation, bytes: &[u8]) -> Result<String>;
    /// `None` when the dataset has no manifest.
    fn read_manifest(&self, location: &DatasetLocation) -> Result<Option<Vec<u8>>>;
}

/// Where the profile keeps things (implemented by `wl-platform`). The `new_`
/// methods create the owner-only directory they return.
pub trait DatasetLayout: Send + Sync {
    /// The profile root, where a version-1 store lives.
    fn legacy(&self) -> DatasetLocation;
    fn new_dataset(&self, instance: RecordId) -> Result<DatasetLocation>;
    /// Path of the snapshot database to write.
    fn new_protection_snapshot(&self, id: RecordId) -> Result<PathBuf>;
    /// Directory holding every copied-aside store.
    fn quarantine(&self) -> PathBuf;
    fn new_quarantine(&self, id: RecordId) -> Result<PathBuf>;
}
