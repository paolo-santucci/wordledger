//! The scripted folder and file operations of the mock.

use super::*;

impl FolderSettingsAdmin for MockBackend {
    scripted! {
        fn folder_settings() -> FolderSettingsView;
        fn set_create_folders_on_record_creation(create: bool) -> ();
    }
}

impl FileBackend for MockBackend {
    fn files_list(&self, q: &FileQuery) -> Result<Page<FileEntryRow>> {
        self.scripted_page("files_list", &q.page, &(q,))
    }

    fn file_incidents(&self, q: &IncidentQuery) -> Result<Page<IncidentView>> {
        self.scripted_page("file_incidents", &q.page, &(q,))
    }

    scripted! {
        fn file_get(id: FileEntryId) -> FileEntryView;
        fn folders_get(record: RecordRef) -> RecordFolderView;
        fn folder_templates() -> Vec<FolderTemplateView>;
    }
}

impl FileAdmin for MockBackend {
    scripted! {
        fn business_root_set(path: &UserChosenPath) -> RootView;
        fn folder_template_save(kind: FolderKind, expected_revision: Option<i64>, t: &FolderTemplateInput) -> FolderTemplateView;
        fn folders_ensure(record: RecordRef) -> RecordFolderView;
        fn folder_adopt(record: RecordRef, folder: &UserChosenPath) -> RecordFolderView;
        fn files_associate(r: &Associate) -> AssociateResult;
        fn files_rescan(scope: RescanScope, cancel: &CancelToken) -> RescanReport;
        fn files_reconcile(resolutions: &[FileResolution]) -> ReconcileReport;
        fn file_remove_reference(id: FileEntryId, expected_revision: i64) -> ();
        fn file_delete(id: FileEntryId, expected_revision: i64, permanent: Option<UserConfirmed>, exec: Execution) -> Outcome<DeleteReport>;
        fn file_set_backup_inclusion(id: FileEntryId, expected_revision: i64, include: bool) -> FileEntryView;
        fn file_restore_working_copy(id: FileEntryId, expected_revision: i64) -> FileEntryView;
        fn file_open(id: FileEntryId, action: DesktopAction) -> DesktopOutcome;
        fn relocation_run(target: &UserChosenPath, exec: Execution, key: &IdempotencyKey, cancel: &CancelToken) -> Outcome<FsOperationReport>;
        fn folders_bulk_rename(r: &BulkRename, exec: Execution, key: &IdempotencyKey, cancel: &CancelToken) -> Outcome<FsOperationReport>;
        fn relocation_cleanup(op: FsOperationId, exec: Execution) -> Outcome<CleanupReport>;
        fn files_recover() -> Vec<FsOperationReport>;
        fn files_sweep_orphans() -> SweepReport;
    }
}
