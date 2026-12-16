//! The document, template and file ports of a fake that keeps none of them.

/// The blob, issuer, facts, rendition and journal ports.
#[allow(unused_macros, reason = "a fake that keeps issuance uses none of it")]
macro_rules! no_issuance_store {
    ($tx:ty) => {
        const _: () = {
            use wl_application::documents::{
                BlobRef, BlobTx, FactsTx, IssueJournalTx, IssuerTx, RecordKey, RenditionTx,
                StoredFacts, StoredIssueJournal, StoredIssuer, StoredRendition,
            };
            use wl_application::query::Keyset;
            use wl_backend_api::{
                DocumentQuery, IdempotencyKey, RenditionId, Result, TemplateVersionId,
            };
            use wl_domain::{RecordId, UtcTimestamp};

            impl BlobTx for $tx {
                fn register_blob(&mut self, _blob: &BlobRef, _at: UtcTimestamp) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn blob(&mut self, _sha256: &str) -> Result<Option<BlobRef>> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl IssuerTx for $tx {
                fn issuer(&mut self) -> Result<Option<StoredIssuer>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn save_issuer(&mut self, _issuer: &StoredIssuer) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl FactsTx for $tx {
                fn facts(&mut self, _id: RecordId) -> Result<Option<StoredFacts>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn facts_of(&mut self, _record: RecordKey) -> Result<Option<StoredFacts>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_facts(&mut self, _facts: &StoredFacts) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl RenditionTx for $tx {
                fn rendition(&mut self, _id: RenditionId) -> Result<Option<StoredRendition>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn list_renditions(
                    &mut self,
                    _query: &DocumentQuery,
                    _after: Option<&Keyset>,
                    _limit: u16,
                ) -> Result<Vec<StoredRendition>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn original_of(&mut self, _record: RecordKey) -> Result<Option<StoredRendition>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn version_is_used(&mut self, _version: TemplateVersionId) -> Result<bool> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_rendition(&mut self, _rendition: &StoredRendition) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl IssueJournalTx for $tx {
                fn journal_by_key(
                    &mut self,
                    _key: &IdempotencyKey,
                ) -> Result<Option<StoredIssueJournal>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_journal(&mut self, _row: &StoredIssueJournal) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_journal(&mut self, _row: &StoredIssueJournal) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }
        };
    };
}

macro_rules! no_document_store {
    // Every port of documents, templates and files.
    ($tx:ty) => {
        no_documents::no_issuance_store!($tx);
        no_documents::no_document_store!(templates and files: $tx);
        no_documents::no_document_store!(incidents: $tx);
    };
    // For a fake that keeps the ports of issuance itself.
    (incidents: $tx:ty) => {
        const _: () = {
            use wl_application::files::{
                IncidentResolution, IncidentTx, StoredIncident, StoredSubject,
            };
            use wl_application::query::Keyset;
            use wl_backend_api::{IncidentId, IncidentQuery, Result};
            use wl_domain::UtcTimestamp;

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
    (templates and files: $tx:ty) => {
        const _: () = {
            #[allow(unused_imports)]
            use wl_application::documents::{
                BlobRef, BlobTx, FactsTx, IssueJournalTx, IssuerTx, RecordKey, RenditionTx,
                StoredFacts, StoredIssueJournal, StoredIssuer, StoredRendition,
            };
            #[allow(unused_imports)]
            use wl_application::files::{
                FileEntryTx, FolderTx, FsOperationTx,                 StoredFileEntry, StoredFileVersion, StoredFolderTemplate, StoredFsOperation,
                StoredFsStep, StoredIncident, StoredRecordFolder, StoredSubject,
            };
            #[allow(unused_imports)]
            use wl_application::query::Keyset;
            #[allow(unused_imports)]
            use wl_application::templates::{
                StoredDefault, StoredLegacySource, StoredTemplate, StoredTemplateFile,
                StoredTemplateVersion, TemplateTx,
            };
            #[allow(unused_imports)]
            use wl_backend_api::{
                DefaultScope, DocumentQuery, DocumentType, FileEntryId, FileQuery, FolderKind,
                FsOperationId, IdempotencyKey, IncidentId, IncidentQuery, LegacySourceId,
                RenditionId, Result, TemplateId, TemplateQuery, TemplateVersionId, VirtualPath,
            };
            #[allow(unused_imports)]
            use wl_domain::{RecordId, UtcTimestamp};

            impl TemplateTx for $tx {
                fn template(&mut self, _id: TemplateId) -> Result<Option<StoredTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn template_by_code(&mut self, _code: &str) -> Result<Option<StoredTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn list_templates(
                    &mut self,
                    _query: &TemplateQuery,
                    _after: Option<&Keyset>,
                    _limit: u16,
                ) -> Result<Vec<StoredTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_template(&mut self, _template: &StoredTemplate) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_template(&mut self, _template: &StoredTemplate) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn version(
                    &mut self,
                    id: TemplateVersionId,
                ) -> Result<Option<StoredTemplateVersion>> {
                    Ok(Some(StoredTemplateVersion {
                        id,
                        template: TemplateId(id.0),
                        version_no: 1,
                        state: wl_backend_api::VersionState::Published,
                        schema_major: 1,
                        languages: Vec::new(),
                        parent: None,
                        published_at: None,
                        created_at: UtcTimestamp::from_unix_millis(0).unwrap(),
                        revision: 0,
                    }))
                }
                fn versions_of(
                    &mut self,
                    _template: TemplateId,
                ) -> Result<Vec<StoredTemplateVersion>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_version(
                    &mut self,
                    _version: &StoredTemplateVersion,
                    _files: &[StoredTemplateFile],
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_version(&mut self, _version: &StoredTemplateVersion) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn delete_draft(&mut self, _id: TemplateVersionId) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn version_files(
                    &mut self,
                    _id: TemplateVersionId,
                ) -> Result<Vec<StoredTemplateFile>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn put_version_file(
                    &mut self,
                    _draft: TemplateVersionId,
                    _file: &StoredTemplateFile,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn remove_version_file(
                    &mut self,
                    _draft: TemplateVersionId,
                    _path: &VirtualPath,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn default_for(
                    &mut self,
                    _scope: DefaultScope,
                    _doc_type: DocumentType,
                ) -> Result<Option<StoredDefault>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn save_default(&mut self, _default: &StoredDefault) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn delete_default(
                    &mut self,
                    _scope: DefaultScope,
                    _doc_type: DocumentType,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn legacy_source(
                    &mut self,
                    _id: LegacySourceId,
                ) -> Result<Option<StoredLegacySource>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_legacy_source(&mut self, _source: &StoredLegacySource) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn set_legacy_mapping(
                    &mut self,
                    _id: LegacySourceId,
                    _template: TemplateId,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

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
        };
    };
}

pub(crate) use no_document_store;
#[allow(unused_imports, reason = "a fake that keeps issuance uses none of it")]
pub(crate) use no_issuance_store;
