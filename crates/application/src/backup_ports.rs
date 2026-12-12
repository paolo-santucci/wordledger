//! Ports for building, publishing and placing archives, and the backup records
//! the profile registry keeps.

use std::path::{Path, PathBuf};

use wl_backend_api::{
    BackupRunId, BackupTrigger, CopyFailure, DestinationId, DestinationKind, OnboardingState,
    PathRejection, Result, RunOutcome,
};
use wl_domain::{DatasetSummary, RecordId, UtcTimestamp};

use crate::{AuditOutcome, AuditSeq};

/// What an archive says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveManifest {
    pub created_at: UtcTimestamp,
    pub app_version: String,
    pub schema_version: u32,
    pub lineage_id: RecordId,
    pub synthetic: bool,
    pub audit_seq: AuditSeq,
    /// The files the archive holds. [`ArchiveCodec::build`] takes them from the
    /// staging tree and ignores what is passed in.
    pub entries: Vec<ManifestEntry>,
    pub summary: DatasetSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestEntry {
    pub path: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// An unencrypted archive file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainArchive {
    pub path: PathBuf,
    pub bytes: u64,
    /// Lowercase hex digest of the file.
    pub sha256: String,
    /// From the manifest.
    pub created_at: UtcTimestamp,
}

/// The file to publish: encrypted, or the plain archive when the owner chose
/// plaintext.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedArchive {
    pub path: PathBuf,
    pub bytes: u64,
    /// Lowercase hex digest of the file.
    pub sha256: String,
    pub created_at: UtcTimestamp,
    pub encrypted: bool,
}

/// What an archive may ask extraction to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractLimits {
    /// Entries in the archive, its manifest and sums included.
    pub max_entries: u64,
    /// Bytes of all the entries the manifest declares.
    pub max_total_bytes: u64,
}

impl Default for ExtractLimits {
    fn default() -> Self {
        Self {
            max_entries: 2_000_000,
            max_total_bytes: 32 << 30,
        }
    }
}

/// The archive format (implemented by `wl-backup`).
pub trait ArchiveCodec: Send + Sync {
    /// Packs the staging tree. The same input gives the same bytes.
    fn build(&self, staging: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive>;
    /// Reopens an archive and checks every entry against its manifest.
    fn verify(&self, plain: &PlainArchive) -> Result<ArchiveManifest>;
    fn seal(&self, plain: &PlainArchive, recipients: &[String]) -> Result<SealedArchive>;
    /// Opens a published archive, decrypting into `staging` with the identity
    /// file when it is encrypted.
    fn open(&self, archive: &Path, identity: Option<&Path>, staging: &Path)
    -> Result<PlainArchive>;
    /// Verifies the archive, then writes its database, managed files and
    /// fixture manifest into `dataset_dir`, laid out as a dataset directory.
    /// The directory must not exist. A rejected archive writes nothing, and a
    /// failure while writing removes the directory. The database itself is not
    /// checked: that is `DatasetFiles::verify_staged`.
    fn extract(
        &self,
        plain: &PlainArchive,
        limits: &ExtractLimits,
        dataset_dir: &Path,
    ) -> Result<ArchiveManifest>;
    /// Writes a new identity file, which must not exist, and returns its
    /// recipient.
    fn generate_identity(&self, save_to: &Path) -> Result<String>;
}

/// Puts copies into destinations (implemented by `wl-backup`).
pub trait Publisher: Send + Sync {
    /// Never overwrites. A failure of this destination is a returned record in
    /// the [`CopyState::Failed`] state, not an error.
    fn publish(
        &self,
        archive: &SealedArchive,
        destination: &Path,
        run: BackupRunId,
    ) -> Result<CopyRecord>;

    /// Deletes nothing unless `current` still matches its record, and then only
    /// the files that match theirs. Returns the records whose state changed.
    fn prune(
        &self,
        destination: &Path,
        current: &CopyRecord,
        delete: &[CopyRecord],
    ) -> Result<Vec<CopyRecord>>;
}

/// Rules for paths the owner chooses (implemented by `wl-platform`). Each
/// returns the canonical path.
pub trait PathPolicy: Send + Sync {
    fn check_destination(&self, path: &Path) -> std::result::Result<PathBuf, PathRejection>;
    fn check_identity_location(
        &self,
        path: &Path,
        destinations: &[PathBuf],
    ) -> std::result::Result<PathBuf, PathRejection>;
}

/// One change to the backup settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsChange {
    /// Encrypt to this public recipient.
    Recipient(String),
    /// Publish without encryption, as the owner acknowledged.
    Plaintext {
        acknowledged_at: UtcTimestamp,
    },
    /// From 1 to 168.
    IntervalHours(u16),
    Onboarding(OnboardingState),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDestination {
    pub id: DestinationId,
    pub label: String,
    /// Canonical and UTF-8.
    pub path: PathBuf,
    pub kind: DestinationKind,
    pub added_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationRecord {
    pub id: DestinationId,
    pub label: String,
    pub path: PathBuf,
    pub kind: DestinationKind,
    pub added_at: UtcTimestamp,
    pub revision: i64,
}

/// A copy is identified, within its destination, by the run that made it.
pub type CopyId = BackupRunId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyState {
    Pending,
    LocallyVerified,
    Failed(CopyFailure),
    /// Deleted by retention.
    Pruned,
    /// Found absent or altered when retention looked for it.
    MissingOrChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRecord {
    pub run: CopyId,
    pub file_name: String,
    pub state: CopyState,
    pub bytes: Option<u64>,
    pub sha256: Option<String>,
    pub verified_at: Option<UtcTimestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    Finished {
        at: UtcTimestamp,
        outcome: RunOutcome,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    pub id: BackupRunId,
    pub trigger: BackupTrigger,
    pub started_at: UtcTimestamp,
    pub state: RunState,
    pub instance: RecordId,
    pub audit_seq: Option<AuditSeq>,
    pub plaintext_sha256: Option<String>,
    pub ciphertext_sha256: Option<String>,
    pub reason_code: Option<String>,
    /// Copies to write, each under its own run: this one, or an earlier one
    /// that retention changed.
    pub copies: Vec<(DestinationId, CopyRecord)>,
}

/// One line of the maintenance log. Codes only: no path or secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaintenanceEntry {
    pub occurred_at: UtcTimestamp,
    pub operation: &'static str,
    pub outcome: AuditOutcome,
    pub instance: Option<RecordId>,
    pub detail_code: Option<&'static str>,
}
