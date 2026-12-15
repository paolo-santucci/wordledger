//! Managed folders and files (SP-spec M5 5.1.5): views, requests and the
//! [`FileBackend`] and [`FileAdmin`] traits. Both are offered to the graphical
//! composition only, so a linked absolute path never leaves it.

use serde::{Deserialize, Serialize};
use wl_domain::UtcTimestamp;
pub use wl_domain::files::FolderKind;

use crate::{
    CancelToken, DesktopAction, DesktopOutcome, Execution, FileEntryId, FsOperationId,
    IdempotencyKey, IncidentId, Outcome, Page, PageRequest, RecordRef, Result, SettingState,
    UserChosenPath, UserConfirmed,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileMode {
    Managed,
    Linked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    Present,
    Modified,
    Missing,
    Incident,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOwnership {
    Managed,
    Linked,
    LinkedWithContent,
    Protected,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FileQuery {
    pub record: Option<RecordRef>,
    pub mode: Option<FileMode>,
    pub state: Option<FileState>,
    pub page: PageRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEntryRow {
    pub id: FileEntryId,
    pub record: RecordRef,
    pub mode: FileMode,
    pub state: FileState,
    pub ownership: FileOwnership,
    pub name: String,
    /// Relative to the Business root; `None` for a linked entry.
    pub relative_path: Option<String>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileVersionView {
    pub sha256: String,
    pub byte_len: u64,
    pub captured_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEntryView {
    pub row: FileEntryRow,
    pub versions: Vec<FileVersionView>,
    pub protected: bool,
    pub include_content: bool,
    pub external_path_display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecordFolderView {
    pub record: RecordRef,
    /// `None` while the record has no folder.
    pub mode: Option<FileMode>,
    pub relative_path: Option<String>,
    pub external_path_display: Option<String>,
    pub revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderTemplateView {
    pub kind: FolderKind,
    pub state: SettingState,
    pub name_pattern: String,
    pub subfolders: Vec<String>,
    pub revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderTemplateInput {
    pub name_pattern: String,
    pub subfolders: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct IncidentQuery {
    pub open_only: bool,
    pub page: PageRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentSubject {
    Blob,
    FileEntry(FileEntryId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryRoute {
    RestoreArchive,
    RestoreWorkingCopy,
    Relink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IncidentView {
    pub id: IncidentId,
    pub subject: IncidentSubject,
    pub expected_sha256: String,
    /// `None`: the content is missing.
    pub observed_sha256: Option<String>,
    pub detected_at: UtcTimestamp,
    pub resolved_at: Option<UtcTimestamp>,
    pub recovery: RecoveryRoute,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RootView {
    pub path_display: String,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AssociateMode {
    #[default]
    Copy,
    Move,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// Adds a ` (2)` suffix.
    KeepBoth,
    Skip,
    ReplaceMovingExistingToTrash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Associate {
    pub record: RecordRef,
    /// 1 to 100.
    pub sources: Vec<UserChosenPath>,
    pub mode: AssociateMode,
    /// `Link` only.
    pub include_content: bool,
    /// Relative path under the record folder.
    pub subfolder: Option<String>,
    pub on_conflict: Option<ConflictResolution>,
}

/// Any conflict leaves `applied` empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssociateResult {
    pub applied: Vec<FileEntryView>,
    pub conflicts: Vec<FileConflictView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileConflictView {
    pub source_name: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescanScope {
    All,
    Record(RecordRef),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundFile {
    pub relative_path: String,
    pub record: Option<RecordRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PossibleMove {
    pub missing: FileEntryId,
    pub found: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RescanReport {
    pub new: Vec<FoundFile>,
    pub modified: Vec<FileEntryId>,
    pub missing: Vec<FileEntryId>,
    pub moved: Vec<PossibleMove>,
}

/// The owner's answer to one finding of a rescan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileResolution {
    AcceptMove {
        missing: FileEntryId,
        found: String,
    },
    Relink {
        entry: FileEntryId,
        path: UserChosenPath,
    },
    Adopt {
        found: String,
        record: RecordRef,
    },
    KeepMissing(FileEntryId),
    RestoreFromStore(FileEntryId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReconcileReport {
    pub applied: u32,
    pub refused: Vec<FileEntryId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteReport {
    pub entry: FileEntryId,
    /// False after a confirmed permanent deletion.
    pub trashed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkRename {
    pub kind: FolderKind,
    pub name_pattern: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FsOperationKind {
    Relocate,
    BulkRename,
    Cleanup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FsOperationState {
    Planned,
    Running,
    Done,
    RolledBack,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FsOperationReport {
    pub id: FsOperationId,
    pub kind: FsOperationKind,
    pub state: FsOperationState,
    pub total_steps: u32,
    pub done_steps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanupReport {
    pub removed: u32,
    pub kept: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SweepReport {
    pub removed: u32,
    pub bytes: u64,
}

/// The folder settings of the profile as the owner sees them (V35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderSettingsView {
    /// `None` until the owner chooses the Business root.
    pub root: Option<RootView>,
    pub create_on_record_creation: bool,
}

/// Profile preferences of folders, offered to the graphical composition only.
/// Like the language preference they are not operations of the registry.
pub trait FolderSettingsAdmin {
    fn folder_settings(&self) -> Result<FolderSettingsView>;
    fn set_create_folders_on_record_creation(&self, create: bool) -> Result<()>;
}

/// Reads of folders, files and incidents.
pub trait FileBackend {
    /// `OperationId::FilesList`
    fn files_list(&self, q: &FileQuery) -> Result<Page<FileEntryRow>>;
    /// `OperationId::FileGet`
    fn file_get(&self, id: FileEntryId) -> Result<FileEntryView>;
    /// `OperationId::FoldersGet`
    fn folders_get(&self, record: RecordRef) -> Result<RecordFolderView>;
    /// `OperationId::FolderTemplateList`
    fn folder_templates(&self) -> Result<Vec<FolderTemplateView>>;
    /// `OperationId::FileIncidentList`
    fn file_incidents(&self, q: &IncidentQuery) -> Result<Page<IncidentView>>;
}

/// Changes to folders and files; the graphical composition only.
pub trait FileAdmin {
    /// `OperationId::BusinessRootSet`
    fn business_root_set(&self, path: &UserChosenPath) -> Result<RootView>;
    /// `OperationId::FolderTemplateSave`
    fn folder_template_save(
        &self,
        kind: FolderKind,
        expected_revision: Option<i64>,
        t: &FolderTemplateInput,
    ) -> Result<FolderTemplateView>;
    /// `OperationId::FoldersEnsure`
    fn folders_ensure(&self, record: RecordRef) -> Result<RecordFolderView>;
    /// `OperationId::FolderAdopt`
    fn folder_adopt(&self, record: RecordRef, folder: &UserChosenPath) -> Result<RecordFolderView>;
    /// `OperationId::FilesAssociate`
    fn files_associate(&self, r: &Associate) -> Result<AssociateResult>;
    /// `OperationId::FilesRescan`
    fn files_rescan(&self, scope: RescanScope, cancel: &CancelToken) -> Result<RescanReport>;
    /// `OperationId::FilesReconcile`
    fn files_reconcile(&self, resolutions: &[FileResolution]) -> Result<ReconcileReport>;
    /// `OperationId::FileRemoveReference`
    fn file_remove_reference(&self, id: FileEntryId, expected_revision: i64) -> Result<()>;
    /// `OperationId::FileDelete`
    fn file_delete(
        &self,
        id: FileEntryId,
        expected_revision: i64,
        permanent: Option<UserConfirmed>,
        exec: Execution,
    ) -> Result<Outcome<DeleteReport>>;
    /// `OperationId::FileSetBackupInclusion`
    fn file_set_backup_inclusion(
        &self,
        id: FileEntryId,
        expected_revision: i64,
        include: bool,
    ) -> Result<FileEntryView>;
    /// `OperationId::FileRestoreWorkingCopy`
    fn file_restore_working_copy(
        &self,
        id: FileEntryId,
        expected_revision: i64,
    ) -> Result<FileEntryView>;
    /// `OperationId::FileOpen`
    fn file_open(&self, id: FileEntryId, action: DesktopAction) -> Result<DesktopOutcome>;
    /// `OperationId::RelocationRun`
    fn relocation_run(
        &self,
        target: &UserChosenPath,
        exec: Execution,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<Outcome<FsOperationReport>>;
    /// `OperationId::FoldersBulkRename`
    fn folders_bulk_rename(
        &self,
        r: &BulkRename,
        exec: Execution,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<Outcome<FsOperationReport>>;
    /// `OperationId::RelocationCleanup`
    fn relocation_cleanup(
        &self,
        op: FsOperationId,
        exec: Execution,
    ) -> Result<Outcome<CleanupReport>>;
    /// `OperationId::FilesRecover`
    fn files_recover(&self) -> Result<Vec<FsOperationReport>>;
    /// `OperationId::FilesSweepOrphans`
    fn files_sweep_orphans(&self) -> Result<SweepReport>;
}
