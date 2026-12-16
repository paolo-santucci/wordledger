//! Folders and files over the local profile (AD-06, AD-07): the graphical
//! composition only. A journaled operation holds the files lock of the profile
//! while it runs, and an interrupted one is recovered at start-up and before
//! the next files operation.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use wl_application::files::folders::{self, FilePorts};
use wl_application::files::{
    FsOperationTx, ProfileSettings, entries, integrity, operations, rescan,
};
use wl_application::{BusinessStore, LockKind, PathPolicy, ProfileCatalog, ProfileLock};
use wl_backend_api::{
    Associate, AssociateResult, BackendError, BulkRename, CancelToken, CleanupReport, DeleteReport,
    DesktopAction, DesktopOutcome, Execution, FileAdmin, FileBackend, FileEntryId, FileEntryRow,
    FileEntryView, FileQuery, FileResolution, FolderKind, FolderSettingsAdmin, FolderSettingsView,
    FolderTemplateInput, FolderTemplateView, FsOperationId, FsOperationKind, FsOperationReport,
    IdempotencyKey, IncidentQuery, IncidentView, Language, OperationId, Outcome, Page,
    PathRejection, ReconcileReport, RecordFolderView, RecordRef, RescanReport, RescanScope, Result,
    RootView, SweepReport, UserChosenPath, UserConfirmed,
};
use wl_domain::files::FolderLanguage;
use wl_platform::{FilesystemPathPolicy, PlatformFilesystem};

use super::documents::Adapters;
use super::{Runner, runner};
use crate::document_ports::JsonSnapshots;
use crate::{GuiBackend, LocalBackend};

const FILES_LOCK: &str = "files.lock";

type Ports<'a> = FilePorts<'a, PlatformFilesystem, JsonSnapshots>;

/// The Business root also stays out of every backup destination (EC-33).
struct RootPolicy {
    profile: FilesystemPathPolicy,
    destinations: Vec<PathBuf>,
}

impl RootPolicy {
    fn new(backend: &LocalBackend) -> Result<Self> {
        let destinations = backend.catalog().destinations()?;
        Ok(Self {
            profile: FilesystemPathPolicy::new(&backend.root)?,
            destinations: destinations
                .into_iter()
                .map(|one| one.path.canonicalize().unwrap_or(one.path))
                .collect(),
        })
    }
}

impl PathPolicy for RootPolicy {
    fn check_destination(&self, path: &Path) -> std::result::Result<PathBuf, PathRejection> {
        let folder = self.profile.check_destination(path)?;
        if self.destinations.iter().any(|one| folder.starts_with(one)) {
            return Err(PathRejection::InsideDestination);
        }
        Ok(folder)
    }

    fn check_identity_location(
        &self,
        path: &Path,
        destinations: &[PathBuf],
    ) -> std::result::Result<PathBuf, PathRejection> {
        self.profile.check_identity_location(path, destinations)
    }
}

/// Composes `work` for a caller that may run `op`.
fn composed<T>(
    backend: &LocalBackend,
    op: OperationId,
    work: impl FnOnce(&Runner, &Ports<'_>) -> Result<T>,
) -> Result<T> {
    let run = runner(backend, op)?;
    let adapters = Adapters::open(backend, &run, op)?;
    let policy = RootPolicy::new(backend)?;
    let catalog = backend.catalog();
    let ports = FilePorts {
        filesystem: &adapters.files,
        desktop: adapters.desktop.as_ref(),
        settings: &catalog,
        blobs: &adapters.blobs,
        policy: &policy,
        codec: &JsonSnapshots,
        language: match catalog.language()? {
            Language::It => FolderLanguage::It,
            Language::En => FolderLanguage::En,
        },
    };
    work(&run, &ports)
}

/// The files lock, or `None` while another holder has it.
fn files_lock(backend: &LocalBackend) -> Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(backend.root.join(FILES_LOCK))
        .map_err(|_| BackendError::Storage)?;
    Ok(file.try_lock().is_ok().then_some(file))
}

fn interrupted(backend: &LocalBackend) -> Result<bool> {
    let pending = backend.store().read(|tx| tx.pending_fs_operations())?;
    Ok(pending
        .iter()
        .any(|one| one.kind != FsOperationKind::Cleanup))
}

/// Finishes or takes back what an interrupted process left journaled. Nothing
/// happens while the lock is held: that operation may still be running.
pub(crate) fn recover_files(backend: &LocalBackend) -> Result<()> {
    if !interrupted(backend)? {
        return Ok(());
    }
    let Some(_held) = files_lock(backend)? else {
        return Ok(());
    };
    composed(backend, OperationId::FilesRecover, operations::recover).map(drop)
}

/// [`composed`], after recovery. A recovery that fails does not stop a read: the
/// operation stays journaled, so every change is still refused as pending, and
/// `files_recover` reports the failure.
fn settled<T>(
    backend: &LocalBackend,
    op: OperationId,
    work: impl FnOnce(&Runner, &Ports<'_>) -> Result<T>,
) -> Result<T> {
    backend.precheck(op)?;
    let _ = recover_files(backend);
    composed(backend, op, work)
}

/// [`settled`], holding the files lock for an operation that journals.
fn journaled<T>(
    backend: &LocalBackend,
    op: OperationId,
    work: impl FnOnce(&Runner, &Ports<'_>) -> Result<T>,
) -> Result<T> {
    backend.precheck(op)?;
    let _ = recover_files(backend);
    let _held = files_lock(backend)?.ok_or(BackendError::FsOperationPending)?;
    composed(backend, op, work)
}

impl FolderSettingsAdmin for GuiBackend {
    fn folder_settings(&self) -> Result<FolderSettingsView> {
        let catalog = self.local().catalog();
        let root = catalog.business_root()?.map(|path| RootView {
            available: path.is_dir(),
            path_display: path.display().to_string(),
        });
        Ok(FolderSettingsView {
            root,
            create_on_record_creation: catalog.create_folders_on_record_creation()?,
        })
    }

    fn set_create_folders_on_record_creation(&self, create: bool) -> Result<()> {
        let backend = self.local();
        let _held = backend.locks()?.acquire(LockKind::MaintenanceExclusive)?;
        backend
            .catalog()
            .set_create_folders_on_record_creation(create)
    }
}

impl FileBackend for GuiBackend {
    fn files_list(&self, q: &FileQuery) -> Result<Page<FileEntryRow>> {
        settled(self.local(), OperationId::FilesList, |run, _| {
            entries::list(run, q)
        })
    }

    fn file_get(&self, id: FileEntryId) -> Result<FileEntryView> {
        settled(self.local(), OperationId::FileGet, |run, _| {
            entries::get(run, id)
        })
    }

    fn folders_get(&self, record: RecordRef) -> Result<RecordFolderView> {
        settled(self.local(), OperationId::FoldersGet, |run, _| {
            folders::get(run, record)
        })
    }

    fn folder_templates(&self) -> Result<Vec<FolderTemplateView>> {
        let op = OperationId::FolderTemplateList;
        settled(self.local(), op, |run, ports| {
            folders::folder_templates(run, ports.language)
        })
    }

    fn file_incidents(&self, q: &IncidentQuery) -> Result<Page<IncidentView>> {
        let op = OperationId::FileIncidentList;
        settled(self.local(), op, |run, _| integrity::incidents(run, q))
    }
}

impl FileAdmin for GuiBackend {
    fn business_root_set(&self, path: &UserChosenPath) -> Result<RootView> {
        let op = OperationId::BusinessRootSet;
        settled(self.local(), op, |run, ports| {
            folders::set_business_root(run, ports, path)
        })
    }

    fn folder_template_save(
        &self,
        kind: FolderKind,
        expected_revision: Option<i64>,
        t: &FolderTemplateInput,
    ) -> Result<FolderTemplateView> {
        let op = OperationId::FolderTemplateSave;
        settled(self.local(), op, |run, _| {
            folders::save_folder_template(run, kind, expected_revision, t)
        })
    }

    fn folders_ensure(&self, record: RecordRef) -> Result<RecordFolderView> {
        settled(self.local(), OperationId::FoldersEnsure, |run, ports| {
            folders::ensure(run, ports, record)
        })
    }

    fn folder_adopt(&self, record: RecordRef, folder: &UserChosenPath) -> Result<RecordFolderView> {
        settled(self.local(), OperationId::FolderAdopt, |run, ports| {
            folders::adopt(run, ports, record, folder)
        })
    }

    fn files_associate(&self, r: &Associate) -> Result<AssociateResult> {
        settled(self.local(), OperationId::FilesAssociate, |run, ports| {
            entries::associate(run, ports, r)
        })
    }

    fn files_rescan(&self, scope: RescanScope, cancel: &CancelToken) -> Result<RescanReport> {
        settled(self.local(), OperationId::FilesRescan, |run, ports| {
            rescan::rescan(run, ports, scope, cancel)
        })
    }

    fn files_reconcile(&self, resolutions: &[FileResolution]) -> Result<ReconcileReport> {
        let op = OperationId::FilesReconcile;
        settled(self.local(), op, |run, ports| {
            rescan::reconcile(run, ports, resolutions)
        })
    }

    fn file_remove_reference(&self, id: FileEntryId, expected_revision: i64) -> Result<()> {
        let op = OperationId::FileRemoveReference;
        settled(self.local(), op, |run, _| {
            entries::remove_reference(run, id, expected_revision)
        })
    }

    fn file_delete(
        &self,
        id: FileEntryId,
        expected_revision: i64,
        permanent: Option<UserConfirmed>,
        exec: Execution,
    ) -> Result<Outcome<DeleteReport>> {
        settled(self.local(), OperationId::FileDelete, |run, ports| {
            entries::delete(run, ports, id, expected_revision, permanent, exec)
        })
    }

    fn file_set_backup_inclusion(
        &self,
        id: FileEntryId,
        expected_revision: i64,
        include: bool,
    ) -> Result<FileEntryView> {
        let op = OperationId::FileSetBackupInclusion;
        settled(self.local(), op, |run, ports| {
            entries::set_backup_inclusion(run, ports, id, expected_revision, include)
        })
    }

    fn file_restore_working_copy(
        &self,
        id: FileEntryId,
        expected_revision: i64,
    ) -> Result<FileEntryView> {
        let op = OperationId::FileRestoreWorkingCopy;
        settled(self.local(), op, |run, ports| {
            entries::restore_working_copy(run, ports, id, expected_revision)
        })
    }

    fn file_open(&self, id: FileEntryId, action: DesktopAction) -> Result<DesktopOutcome> {
        settled(self.local(), OperationId::FileOpen, |run, ports| {
            entries::open(run, ports, id, action)
        })
    }

    fn relocation_run(
        &self,
        target: &UserChosenPath,
        exec: Execution,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<Outcome<FsOperationReport>> {
        journaled(self.local(), OperationId::RelocationRun, |run, ports| {
            operations::relocate(run, ports, target, exec, key, cancel)
        })
    }

    fn folders_bulk_rename(
        &self,
        r: &BulkRename,
        exec: Execution,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<Outcome<FsOperationReport>> {
        journaled(
            self.local(),
            OperationId::FoldersBulkRename,
            |run, ports| operations::bulk_rename(run, ports, r, exec, key, cancel),
        )
    }

    fn relocation_cleanup(
        &self,
        relocation: FsOperationId,
        exec: Execution,
    ) -> Result<Outcome<CleanupReport>> {
        journaled(
            self.local(),
            OperationId::RelocationCleanup,
            |run, ports| operations::cleanup(run, ports, relocation, exec),
        )
    }

    fn files_recover(&self) -> Result<Vec<FsOperationReport>> {
        let backend = self.local();
        let op = OperationId::FilesRecover;
        backend.precheck(op)?;
        let _held = files_lock(backend)?.ok_or(BackendError::FsOperationPending)?;
        composed(backend, op, operations::recover)
    }

    fn files_sweep_orphans(&self) -> Result<SweepReport> {
        let op = OperationId::FilesSweepOrphans;
        settled(self.local(), op, |run, ports| {
            integrity::sweep_orphans(run, ports)
        })
    }
}
