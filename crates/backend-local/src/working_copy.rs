//! The copy of an issued PDF in the client's folder of the Business root
//! (AD-12 step 4). It is a convenience: the stored original is the document,
//! so every failure here is a reason to skip, never to refuse the issue.

use wl_application::documents::issuance::{IssuedCopy, WorkingCopies};
use wl_application::documents::{BlobRef, BlobTx, RecordKey};
use wl_application::files::folders::{self, FilePorts};
use wl_application::files::{
    FileEntryTx, Filesystem, FolderTx, ManagedFs, Observed, Placement, ProfileSettings,
    StoredFileEntry, StoredFileVersion, StoredLocation,
};
use wl_application::{BusinessStore, CreditTx, InvoiceTx, ProfileCatalog};
use wl_backend_api::{
    BackendError, ConflictResolution, CreditNoteId, FileEntryId, FileState, FolderKind, InvoiceId,
    Language, RecordKind, RecordRef, RenditionId, Result, SkipReason,
};
use wl_domain::files::{FolderLanguage, RelPath, default_subfolders};
use wl_domain::{IdSource, UtcTimestamp};
use wl_persistence::JsonFinanceCodec;
use wl_platform::{FilesystemPathPolicy, PlatformFilesystem};

use crate::LocalBackend;
use crate::blobs::DatasetBlobs;
use crate::business::Runner;

/// Where the default client layout keeps each kind of document.
const INVOICES: usize = 2;
const CREDIT_NOTES: usize = 3;

pub(crate) struct ClientFolderCopies<'a> {
    pub backend: &'a LocalBackend,
    /// Creates the client's folder as part of the issue already authorized.
    pub folders: Runner,
    pub files: &'a PlatformFilesystem,
    pub desktop: &'a dyn wl_application::files::DesktopPort,
    pub blobs: &'a DatasetBlobs,
}

/// A file written and not yet recorded.
pub(crate) struct Written {
    owner: RecordKey,
    rendition: RenditionId,
    path: RelPath,
    observed: Observed,
    sha256: String,
}

impl ClientFolderCopies<'_> {
    /// The record's client folder, created if it is missing.
    fn client_folder(&self, record: RecordKey) -> Result<Option<RelPath>> {
        let client = self.backend.store().read(|tx| {
            Ok(match record.kind {
                RecordKind::Invoice => tx.invoice(InvoiceId(record.id))?.map(|row| row.client),
                RecordKind::CreditNote => tx
                    .credit_note(CreditNoteId(record.id))?
                    .map(|row| row.client),
                _ => None,
            })
        })?;
        let client = client.ok_or(BackendError::NotFound)?;
        let policy = FilesystemPathPolicy::new(&self.backend.root)?;
        let ports = FilePorts {
            filesystem: self.files,
            desktop: self.desktop,
            settings: &self.backend.catalog(),
            blobs: self.blobs,
            policy: &policy,
            codec: &JsonFinanceCodec,
            language: match self.backend.catalog().language()? {
                Language::It => FolderLanguage::It,
                Language::En => FolderLanguage::En,
            },
        };
        let record = RecordRef {
            kind: RecordKind::Client,
            id: client.0,
            code: None,
            number: None,
        };
        let view = folders::ensure(&self.folders, &ports, record)?;
        view.relative_path
            .map(|path| RelPath::parse(&path).map_err(|_| BackendError::PathLinkEscape))
            .transpose()
    }

    /// The subfolder of a client folder for `kind`, found by its default name in
    /// either language, else by its default position.
    fn subfolder(&self, kind: RecordKind) -> Result<Option<RelPath>> {
        let position = match kind {
            RecordKind::CreditNote => CREDIT_NOTES,
            _ => INVOICES,
        };
        self.backend.store().read(|tx| {
            let Some(template) = tx.folder_template(FolderKind::Client)? else {
                return Ok(None);
            };
            let is_default = |folder: &&RelPath| {
                [FolderLanguage::En, FolderLanguage::It]
                    .iter()
                    .any(|language| {
                        default_subfolders(FolderKind::Client, *language)[position]
                            == folder.as_str()
                    })
            };
            Ok(template
                .subfolders
                .iter()
                .find(is_default)
                .or_else(|| template.subfolders.get(position))
                .cloned())
        })
    }
}

fn skipped(error: BackendError) -> SkipReason {
    match error {
        BackendError::BusinessRootUnavailable => SkipReason::RootUnavailable,
        BackendError::PathUnsafe(_)
        | BackendError::PathLinkEscape
        | BackendError::PathCaseCollision
        | BackendError::PathTooLong
        | BackendError::PathOutsideRoot => SkipReason::PathRefused,
        _ => SkipReason::WriteFailed,
    }
}

/// The number as a file name: anything a filesystem may refuse becomes `-`.
fn file_name(number: &str) -> Result<RelPath> {
    let safe: String = number
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || matches!(c, '-' | '_') => c,
            _ => '-',
        })
        .collect();
    RelPath::parse(&format!("{safe}.pdf")).map_err(|_| BackendError::InvalidValue)
}

impl WorkingCopies for ClientFolderCopies<'_> {
    type Written = Written;

    fn write(&self, copy: &IssuedCopy<'_>) -> std::result::Result<Written, SkipReason> {
        let root = self
            .backend
            .catalog()
            .business_root()
            .map_err(|_| SkipReason::RootUnavailable)?
            .ok_or(SkipReason::NoBusinessRoot)?;
        let root = self
            .files
            .open_root(&root)
            .map_err(|_| SkipReason::RootUnavailable)?;
        let folder = self
            .client_folder(copy.record)
            .map_err(skipped)?
            // A linked client folder is outside the root.
            .ok_or(SkipReason::PathRefused)?;
        let folder = match self.subfolder(copy.record.kind).map_err(skipped)? {
            Some(inside) => folder.join(&inside),
            None => folder,
        };
        let target = folder.join(&file_name(copy.number).map_err(skipped)?);
        let publish = || -> Result<(RelPath, Observed)> {
            root.ensure_dir(&folder)?;
            let path = match root.place(copy.pdf, &target, None)? {
                Placement::Placed(path) => path,
                // A copy left by an interrupted attempt is this one.
                _ if root.hash(&target)? == copy.sha256 => target.clone(),
                _ => match root.place(copy.pdf, &target, Some(ConflictResolution::KeepBoth))? {
                    Placement::Placed(path) => path,
                    _ => return Err(BackendError::Conflict),
                },
            };
            let stat = root.stat(&path)?.ok_or(BackendError::Storage)?;
            let observed = Observed {
                len: stat.len,
                mtime_ns: stat.mtime_ns,
            };
            Ok((path, observed))
        };
        let (path, observed) = publish().map_err(skipped)?;
        Ok(Written {
            owner: copy.record,
            rendition: copy.rendition,
            path,
            observed,
            sha256: copy.sha256.to_owned(),
        })
    }

    fn record<Tx: FolderTx + FileEntryTx + BlobTx>(
        &self,
        tx: &mut Tx,
        written: Written,
        ids: &dyn IdSource,
        at: UtcTimestamp,
    ) -> Result<FileEntryId> {
        if let Some(entry) = tx.entry_by_fold_key(&written.path.fold_key())?
            && entry.rendition == Some(written.rendition)
        {
            return Ok(entry.id);
        }
        let blob: BlobRef = tx
            .blob(&written.sha256)?
            .ok_or(BackendError::DatasetDamaged)?;
        let version = StoredFileVersion {
            id: ids.next_id(),
            blob,
            media_type: "application/pdf".to_owned(),
            original_name: written
                .path
                .components()
                .last()
                .unwrap_or_default()
                .to_owned(),
            captured_at: at,
        };
        let entry = StoredFileEntry {
            id: FileEntryId(ids.next_id()),
            owner: written.owner,
            location: StoredLocation::Managed(written.path),
            current_version: Some(version.id),
            state: FileState::Present,
            include_content: false,
            protected: true,
            rendition: Some(written.rendition),
            observed: Some(written.observed),
            created_at: at,
            revision: 0,
        };
        tx.insert_file_entry(&entry)?;
        tx.insert_file_version(&entry, &version)?;
        Ok(entry.id)
    }

    fn recorded<Tx: FileEntryTx>(
        &self,
        tx: &mut Tx,
        record: RecordKey,
        rendition: RenditionId,
    ) -> Result<Option<FileEntryId>> {
        Ok(tx
            .live_file_entries(Some(record))?
            .into_iter()
            .find(|entry| entry.rendition == Some(rendition))
            .map(|entry| entry.id))
    }
}
