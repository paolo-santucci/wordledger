//! The folder and file ports of a fake that keeps the template library itself.

macro_rules! unused_files {
    ($tx:ty) => {
        const _: () = {
            use wl_application::documents::RecordKey;
            use wl_application::files::{
                FileEntryTx, FolderTx, FsOperationTx, IncidentResolution, IncidentTx,
                StoredFileEntry, StoredFileVersion, StoredFolderTemplate, StoredFsOperation,
                StoredFsStep, StoredIncident, StoredRecordFolder, StoredSubject,
            };
            use wl_application::query::Keyset;
            use wl_backend_api::{
                FileEntryId, FileQuery, FolderKind, FsOperationId, IdempotencyKey, IncidentId,
                IncidentQuery, Result,
            };
            use wl_domain::UtcTimestamp;

            impl FolderTx for $tx {
                fn folder_template(
                    &mut self,
                    _kind: FolderKind,
                ) -> Result<Option<StoredFolderTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn save_folder_template(&mut self, _template: &StoredFolderTemplate) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn record_folder(
                    &mut self,
                    _owner: RecordKey,
                ) -> Result<Option<StoredRecordFolder>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn folder_by_fold_key(
                    &mut self,
                    _fold_key: &str,
                ) -> Result<Option<StoredRecordFolder>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn record_folders(&mut self) -> Result<Vec<StoredRecordFolder>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn save_record_folder(&mut self, _folder: &StoredRecordFolder) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl FileEntryTx for $tx {
                fn file_entry(&mut self, _id: FileEntryId) -> Result<Option<StoredFileEntry>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn list_file_entries(
                    &mut self,
                    _query: &FileQuery,
                    _after: Option<&Keyset>,
                    _limit: u16,
                ) -> Result<Vec<StoredFileEntry>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn live_file_entries(
                    &mut self,
                    _owner: Option<RecordKey>,
                ) -> Result<Vec<StoredFileEntry>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn entry_by_fold_key(
                    &mut self,
                    _fold_key: &str,
                ) -> Result<Option<StoredFileEntry>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_file_entry(&mut self, _entry: &StoredFileEntry) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_file_entry(&mut self, _entry: &StoredFileEntry) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn file_versions(&mut self, _entry: FileEntryId) -> Result<Vec<StoredFileVersion>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_file_version(
                    &mut self,
                    _entry: &StoredFileEntry,
                    _version: &StoredFileVersion,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl FsOperationTx for $tx {
                fn fs_operation(
                    &mut self,
                    _id: FsOperationId,
                ) -> Result<Option<StoredFsOperation>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn fs_operation_by_key(
                    &mut self,
                    _key: &IdempotencyKey,
                ) -> Result<Option<StoredFsOperation>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn pending_fs_operations(&mut self) -> Result<Vec<StoredFsOperation>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn fs_steps(&mut self, _id: FsOperationId) -> Result<Vec<StoredFsStep>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_fs_operation(
                    &mut self,
                    _operation: &StoredFsOperation,
                    _steps: &[StoredFsStep],
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_fs_operation(&mut self, _operation: &StoredFsOperation) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_fs_step(
                    &mut self,
                    _id: FsOperationId,
                    _step: &StoredFsStep,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl IncidentTx for $tx {
                fn list_incidents(
                    &mut self,
                    _query: &IncidentQuery,
                    _after: Option<&Keyset>,
                    _limit: u16,
                ) -> Result<Vec<StoredIncident>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn open_incident(
                    &mut self,
                    _subject: &StoredSubject,
                    _expected_sha256: &str,
                ) -> Result<Option<StoredIncident>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_incident(&mut self, _incident: &StoredIncident) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn resolve_incident(
                    &mut self,
                    _id: IncidentId,
                    _at: UtcTimestamp,
                    _resolution: IncidentResolution,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }
        };
    };
}

pub(crate) use unused_files;
