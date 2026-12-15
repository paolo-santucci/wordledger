//! The ports of the folder and file use cases (SP-spec M5 5.1.7): the managed
//! filesystem, the desktop, the profile settings, and one transaction port per
//! aggregate. Stored paths are relative to the Business root; the only absolute
//! paths are those of linked folders and entries.

use std::path::{Path, PathBuf};

use wl_backend_api::{
    ConflictResolution, DesktopOutcome, FileEntryId, FileMode, FileQuery, FileState, FolderKind,
    FsOperationId, FsOperationKind, FsOperationState, IdempotencyKey, IncidentId, IncidentQuery,
    Result, UserChosenPath,
};
use wl_domain::files::RelPath;
use wl_domain::{RecordId, UtcTimestamp};

use crate::documents::{BlobRef, RecordKey};
use crate::query::Keyset;

// Filesystem.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStat {
    pub is_dir: bool,
    pub len: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEntry {
    pub path: RelPath,
    pub stat: FileStat,
}

/// What publishing a file under the root did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// The path written, which differs from the one asked for with `KeepBoth`.
    Placed(RelPath),
    /// The target exists and nothing was chosen; it is unchanged.
    Conflict,
    Skipped,
}

/// One Business root. No link is followed and nothing is overwritten; a refused
/// path changes nothing (AD-05).
pub trait ManagedFs: Send + Sync {
    /// The absolute path of a target that is safe to hand to the desktop.
    fn resolve(&self, path: &RelPath) -> Result<PathBuf>;
    /// `absolute` relative to this root; `None` outside it.
    fn relative(&self, absolute: &Path) -> Result<Option<RelPath>>;
    /// Creates the directory and its parents; an existing one is accepted.
    fn ensure_dir(&self, path: &RelPath) -> Result<()>;
    /// Publishes `bytes` as a new file.
    fn place(
        &self,
        bytes: &[u8],
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<Placement>;
    /// Moves an external file under the root, removing the source only after the
    /// copy is verified.
    fn move_in(
        &self,
        source: &UserChosenPath,
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<Placement>;
    /// `None` when nothing is there.
    fn stat(&self, path: &RelPath) -> Result<Option<FileStat>>;
    fn read(&self, path: &RelPath) -> Result<Vec<u8>>;
    /// The SHA-256 of the content, in lowercase hex.
    fn hash(&self, path: &RelPath) -> Result<String>;
    /// The entries directly in `directory`, or in the root for `None`.
    fn list(&self, directory: Option<&RelPath>) -> Result<Vec<ListedEntry>>;
    fn rename_no_replace(&self, from: &RelPath, to: &RelPath) -> Result<()>;
    /// An unavailable trash is reported; nothing is deleted instead.
    fn trash(&self, path: &RelPath) -> Result<DesktopOutcome>;
    /// Only after the owner confirmed a permanent deletion.
    fn delete_permanently(&self, path: &RelPath) -> Result<()>;
    /// Removes a file a journal created, if it still hashes to `sha256`.
    fn remove_created(&self, path: &RelPath, sha256: &str) -> Result<bool>;
}

/// Opens the roots and reads the linked sources outside them.
pub trait Filesystem: Send + Sync {
    type Root: ManagedFs;

    /// `BusinessRootUnavailable` if `root` is not a usable directory.
    fn open_root(&self, root: &Path) -> Result<Self::Root>;
    /// A chosen or linked file; `None` when nothing is there.
    fn stat_external(&self, path: &Path) -> Result<Option<FileStat>>;
    /// `FileMissing` when nothing is there.
    fn read_external(&self, path: &Path) -> Result<Vec<u8>>;
}

/// Facilities of the operating system (AD-17).
pub trait DesktopPort: Send + Sync {
    fn open(&self, path: &Path) -> Result<DesktopOutcome>;
    fn print(&self, path: &Path) -> Result<DesktopOutcome>;
    fn trash(&self, path: &Path) -> Result<DesktopOutcome>;
    fn reveal(&self, path: &Path) -> Result<DesktopOutcome>;
    /// `None` when the owner cancelled.
    fn choose_file(&self) -> Result<Option<UserChosenPath>>;
    /// `None` when the owner cancelled.
    fn choose_folder(&self) -> Result<Option<UserChosenPath>>;
    /// An owner-only, read-only copy of stored bytes, so that no viewer is ever
    /// given the blob itself.
    fn viewer_copy(&self, file_name: &str, bytes: &[u8]) -> Result<PathBuf>;
}

/// The profile settings of documents and files. They are not archived.
pub trait ProfileSettings: Send + Sync {
    fn business_root(&self) -> Result<Option<PathBuf>>;
    fn set_business_root(&self, root: &Path) -> Result<()>;
    fn validator_path(&self) -> Result<Option<PathBuf>>;
    fn set_validator_path(&self, executable: Option<&Path>) -> Result<()>;
    fn create_folders_on_record_creation(&self) -> Result<bool>;
    fn set_create_folders_on_record_creation(&self, create: bool) -> Result<()>;
}

// Transaction ports.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFolderTemplate {
    pub kind: FolderKind,
    /// Empty for the root, which has no name of its own.
    pub name_pattern: String,
    pub subfolders: Vec<RelPath>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// Where a folder or a file is: under the Business root, or linked outside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredLocation {
    Managed(RelPath),
    Linked(PathBuf),
}

impl StoredLocation {
    pub fn mode(&self) -> FileMode {
        match self {
            Self::Managed(_) => FileMode::Managed,
            Self::Linked(_) => FileMode::Linked,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderOrigin {
    Created,
    Adopted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRecordFolder {
    pub owner: RecordKey,
    pub location: StoredLocation,
    pub origin: FolderOrigin,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

pub trait FolderTx {
    fn folder_template(&mut self, kind: FolderKind) -> Result<Option<StoredFolderTemplate>>;
    /// Creates or replaces the template of its kind.
    fn save_folder_template(&mut self, template: &StoredFolderTemplate) -> Result<()>;
    fn record_folder(&mut self, owner: RecordKey) -> Result<Option<StoredRecordFolder>>;
    /// The managed folder whose path has this fold key.
    fn folder_by_fold_key(&mut self, fold_key: &str) -> Result<Option<StoredRecordFolder>>;
    fn record_folders(&mut self) -> Result<Vec<StoredRecordFolder>>;
    /// Creates or replaces the folder of its owner.
    fn save_record_folder(&mut self, folder: &StoredRecordFolder) -> Result<()>;
}

/// What the filesystem showed when an entry was last read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Observed {
    pub len: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFileEntry {
    pub id: FileEntryId,
    pub owner: RecordKey,
    pub location: StoredLocation,
    /// The `file` row of the current captured version.
    pub current_version: Option<RecordId>,
    pub state: FileState,
    /// Linked entries only.
    pub include_content: bool,
    pub protected: bool,
    pub rendition: Option<wl_backend_api::RenditionId>,
    pub observed: Option<Observed>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// One captured content of an entry, a row of `file`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFileVersion {
    pub id: RecordId,
    pub blob: BlobRef,
    pub media_type: String,
    pub original_name: String,
    pub captured_at: UtcTimestamp,
}

pub trait FileEntryTx {
    fn file_entry(&mut self, id: FileEntryId) -> Result<Option<StoredFileEntry>>;
    /// Up to `limit` entries of `query` after `after`.
    fn list_file_entries(
        &mut self,
        query: &FileQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredFileEntry>>;
    /// Every entry that is not removed, of one record or of all.
    fn live_file_entries(&mut self, owner: Option<RecordKey>) -> Result<Vec<StoredFileEntry>>;
    /// The managed entry, not removed, whose path has this fold key.
    fn entry_by_fold_key(&mut self, fold_key: &str) -> Result<Option<StoredFileEntry>>;
    fn insert_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()>;
    /// A protected entry keeps its path, version and rendition and is never
    /// removed: `FileProtected`.
    fn update_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()>;
    /// Oldest first.
    fn file_versions(&mut self, entry: FileEntryId) -> Result<Vec<StoredFileVersion>>;
    /// Records a captured version of `entry`; its blob is already registered.
    fn insert_file_version(
        &mut self,
        entry: &StoredFileEntry,
        version: &StoredFileVersion,
    ) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFsOperation {
    pub id: FsOperationId,
    pub kind: FsOperationKind,
    pub state: FsOperationState,
    /// JSON owned by the operation; `None` once the state is terminal.
    pub params: Option<String>,
    pub key: IdempotencyKey,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepAction {
    Copy,
    Rename,
    Trash,
}

/// Intent is committed before the filesystem action and the result after it
/// (AD-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending,
    Intent,
    Done,
    Verified,
    Reverted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFsStep {
    pub seq: u32,
    pub action: StepAction,
    pub from: RelPath,
    pub to: RelPath,
    pub sha256: Option<String>,
    pub state: StepState,
    pub updated_at: UtcTimestamp,
}

pub trait FsOperationTx {
    fn fs_operation(&mut self, id: FsOperationId) -> Result<Option<StoredFsOperation>>;
    fn fs_operation_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredFsOperation>>;
    /// Planned and running operations, oldest first.
    fn pending_fs_operations(&mut self) -> Result<Vec<StoredFsOperation>>;
    /// By sequence number.
    fn fs_steps(&mut self, id: FsOperationId) -> Result<Vec<StoredFsStep>>;
    fn insert_fs_operation(
        &mut self,
        operation: &StoredFsOperation,
        steps: &[StoredFsStep],
    ) -> Result<()>;
    fn update_fs_operation(&mut self, operation: &StoredFsOperation) -> Result<()>;
    fn update_fs_step(&mut self, id: FsOperationId, step: &StoredFsStep) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredSubject {
    /// The blob named by its expected hash.
    Blob,
    FileEntry(FileEntryId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncidentResolution {
    Restored,
    Acknowledged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIncident {
    pub id: IncidentId,
    pub subject: StoredSubject,
    pub expected_sha256: String,
    /// `None`: the content is missing.
    pub observed_sha256: Option<String>,
    pub detected_at: UtcTimestamp,
    pub resolved: Option<(UtcTimestamp, IncidentResolution)>,
}

pub trait IncidentTx {
    /// Up to `limit` incidents of `query` after `after`, newest first.
    fn list_incidents(
        &mut self,
        query: &IncidentQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredIncident>>;
    /// The unresolved incident of a subject and expected content.
    fn open_incident(
        &mut self,
        subject: &StoredSubject,
        expected_sha256: &str,
    ) -> Result<Option<StoredIncident>>;
    fn insert_incident(&mut self, incident: &StoredIncident) -> Result<()>;
    fn resolve_incident(
        &mut self,
        id: IncidentId,
        at: UtcTimestamp,
        resolution: IncidentResolution,
    ) -> Result<()>;
}
