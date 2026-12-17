//! Ports for the dataset files, the profile registry and the profile layout.
//! Paths come from [`DatasetLayout`]; no connection crosses a port.

use std::path::{Path, PathBuf};

use wl_backend_api::{
    BackendError, BackupSettingsView, CopyAsideReport, DatasetState, DestinationId, Language,
    ProtectionInfo, Result, StagedRestoreId,
};
use wl_domain::{DatasetSummary, FileSummary, RecordId, UtcTimestamp};

use crate::{
    AuditAction, AuditActor, AuditEntry, AuditSeq, CopyRecord, DestinationRecord, MaintenanceEntry,
    NewDestination, RunRecord, SettingsChange,
};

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

/// What an export says about the snapshot it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportReport {
    pub summary: DatasetSummary,
    pub lineage_id: RecordId,
    pub synthetic: bool,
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
    /// Writes the JSON and CSV exports, the schema and the data dictionary of a
    /// snapshot of `schema` under `out_dir`, overwriting nothing. A snapshot that
    /// is not exactly that version is refused.
    fn export(&self, _snapshot: &Path, _out_dir: &Path, _schema: u32) -> Result<ExportReport> {
        Err(BackendError::Storage)
    }
    /// Checks a restored store of `schema` before activation and leaves it in one
    /// file, whose digest is returned. A store that fails is `ARCHIVE_REJECTED`.
    fn verify_staged(
        &self,
        _staged: &DatasetLocation,
        _expected: &DatasetSummary,
        _schema: u32,
    ) -> Result<SnapshotInfo> {
        Err(BackendError::Storage)
    }
    /// The lineage and synthetic marker a staged store records about itself.
    /// Leaves the store in one file.
    fn staged_identity(&self, _staged: &DatasetLocation) -> Result<(RecordId, bool)> {
        Err(BackendError::Storage)
    }
    /// Digest of a staged database, `ARCHIVE_REJECTED` when it is missing or a
    /// journal beside it would change what it holds. SQLite does not open it.
    fn staged_digest(&self, _staged: &DatasetLocation) -> Result<String> {
        Err(BackendError::Storage)
    }
    /// Appends one audit row to a registered store that is ready. The caller
    /// holds a dataset lock.
    fn append_audit(&self, _location: &DatasetLocation, _entry: AuditEntry) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Appends one audit row to a staged store and leaves it in one file.
    fn append_staged_audit(&self, _staged: &DatasetLocation, _entry: AuditEntry) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Whether a business audit row was appended after `seq`.
    fn business_write_after(&self, _source: &DatasetLocation, _seq: AuditSeq) -> Result<bool> {
        Err(BackendError::Storage)
    }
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
    /// Staged from a TO3000 source set and activated after the owner's signoff.
    Imported,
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
    /// The staged restore this activation completes, marked activated in the
    /// same transaction.
    pub staged_restore: Option<StagedRestoreId>,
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

/// A restore that was verified in staging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedRestoreRecord {
    pub id: StagedRestoreId,
    pub created_at: UtcTimestamp,
    /// The manifest digest of the managed files.
    pub files_digest: String,
    pub schema_version: u32,
    pub synthetic: bool,
    /// Digest of the staged database as verified.
    pub database_sha256: String,
}

/// How a staged restore ended. Until then it is verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedRestoreState {
    Activated,
    Discarded,
    Failed,
}

/// The dataset registry, preferences and backup records (implemented by
/// `wl-persistence`).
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

    // Backup records. Each fails closed unless the adapter keeps them.

    fn settings(&self) -> Result<BackupSettingsView> {
        Err(BackendError::Storage)
    }
    /// `REVISION_CONFLICT` unless `expected_revision` is the current one.
    fn update_settings(
        &self,
        _change: SettingsChange,
        _expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        Err(BackendError::Storage)
    }
    /// The destinations not removed, oldest first.
    fn destinations(&self) -> Result<Vec<DestinationRecord>> {
        Err(BackendError::Storage)
    }
    /// Refuses the path of another destination that is not removed.
    fn add_destination(&self, _destination: NewDestination) -> Result<DestinationRecord> {
        Err(BackendError::Storage)
    }
    /// Keeps the copy history and frees the path.
    fn remove_destination(
        &self,
        _id: DestinationId,
        _expected_revision: i64,
        _removed_at: UtcTimestamp,
    ) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Inserts or updates the run and the copies it names, in one transaction.
    fn record_run(&self, _run: &RunRecord) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Every run with its copies, in the order first recorded.
    fn runs(&self) -> Result<Vec<RunRecord>> {
        Err(BackendError::Storage)
    }
    /// Every copy ever recorded for a destination, oldest run first.
    fn copies(&self, _destination: DestinationId) -> Result<Vec<CopyRecord>> {
        Err(BackendError::Storage)
    }
    fn log(&self, _entry: MaintenanceEntry) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Records a staged restore as verified.
    fn record_staged_restore(&self, _staged: &StagedRestoreRecord) -> Result<()> {
        Err(BackendError::Storage)
    }
    /// Ends a verified staged restore. Another id, or one already ended, is
    /// left alone.
    fn end_staged_restore(&self, _id: StagedRestoreId, _state: StagedRestoreState) -> Result<()> {
        Err(BackendError::Storage)
    }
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
