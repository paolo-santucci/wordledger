//! The composition of backups over one profile: the archive codec, the folder
//! publisher and the staging tree.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use wl_application::files::integrity;
use wl_application::{
    ArchiveCodec, BackupEnvironment, BackupPorts, BackupService, BackupWorkspace, BusinessStore,
    DatasetFiles, DatasetLocation, InspectDepth, PathPolicy, Publisher, RunRecord,
};
use wl_backend_api::{
    BackendError, BackupAdmin, BackupRunId, BackupRunReport, BackupSettingsView, BackupTrigger,
    BlobHash, CancelToken, DatasetState, EncryptionSetting, FileEntryId, Language, ProgressSink,
    Result,
};
use wl_backup::{FolderPublisher, ZipAgeCodec};
use wl_domain::{Clock, RecordId};
use wl_persistence::{
    ReferencedBlob, SqliteBusinessStore, SqliteDatasetFiles, copy_hashing, referenced_blobs,
};
use wl_platform::{FilesystemPathPolicy, ProfileLayout, RandomIdSource};

use crate::{LocalBackend, SharedClock, blobs::blob_path};

impl LocalBackend {
    pub(crate) fn backups(&self) -> Result<BackupService<SqliteBusinessStore>> {
        self.backups_with(
            ZipAgeCodec::new(SharedClock(Arc::clone(&self.clock))),
            FolderPublisher::new(SharedClock(Arc::clone(&self.clock))),
        )
    }

    pub(crate) fn backups_with(
        &self,
        codec: impl ArchiveCodec + 'static,
        publisher: impl Publisher + 'static,
    ) -> Result<BackupService<SqliteBusinessStore>> {
        let workspace = ProfileWorkspace::new(self.layout()?);
        self.backups_over(codec, publisher, workspace)
    }

    /// A backup run whose report names the selected linked files that the
    /// snapshot records as missing.
    pub(crate) fn run_backup(
        &self,
        trigger: BackupTrigger,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<BackupRunReport> {
        let workspace = ProfileWorkspace::new(self.layout()?);
        let missing = Arc::clone(&workspace.linked_missing);
        let service = self.backups_over(
            ZipAgeCodec::new(SharedClock(Arc::clone(&self.clock))),
            FolderPublisher::new(SharedClock(Arc::clone(&self.clock))),
            workspace,
        )?;
        let mut report = service.run_backup(trigger, progress, cancel)?;
        let mut found = missing.lock().unwrap_or_else(PoisonError::into_inner);
        report.linked_content_missing = std::mem::take(&mut found);
        Ok(report)
    }

    fn backups_over(
        &self,
        codec: impl ArchiveCodec + 'static,
        publisher: impl Publisher + 'static,
        workspace: ProfileWorkspace,
    ) -> Result<BackupService<SqliteBusinessStore>> {
        let layout = self.layout()?;
        let ports = BackupPorts {
            files: Box::new(SqliteDatasetFiles),
            catalog: Box::new(self.catalog()),
            lock: Box::new(layout.locks()),
            store: self.store(),
            codec: Box::new(codec),
            publisher: Box::new(publisher),
            workspace: Box::new(workspace),
        };
        let clock: Arc<dyn Clock> = Arc::clone(&self.clock);
        let environment = BackupEnvironment {
            clock: Box::new(SharedClock(clock)),
            ids: Box::new(RandomIdSource),
            actor: self.actor(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
        };
        Ok(BackupService::new(ports, environment))
    }
}

const DATABASE_DIRECTORY: &str = "database";

/// Staging in the profile; every entry it makes is owner-only.
pub(crate) struct ProfileWorkspace {
    pub(crate) layout: ProfileLayout,
    /// Found while the files of a backup are staged.
    linked_missing: Arc<Mutex<Vec<FileEntryId>>>,
}

impl ProfileWorkspace {
    pub(crate) fn new(layout: ProfileLayout) -> Self {
        Self {
            layout,
            linked_missing: Arc::default(),
        }
    }

    fn record_missing_links(&self, staging: &Path) -> Result<()> {
        let location = DatasetLocation::new(staging.join(DATABASE_DIRECTORY));
        // A dataset backed up before its upgrade has no file entries to read.
        let state = SqliteDatasetFiles.inspect(&location, InspectDepth::Startup)?;
        if matches!(state, DatasetState::Ready { .. }) {
            let snapshot = SqliteBusinessStore::snapshot(staged_database(staging));
            let found = snapshot.read(|tx| integrity::linked_content_missing(tx))?;
            *self
                .linked_missing
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = found;
        }
        Ok(())
    }
}

impl BackupWorkspace for ProfileWorkspace {
    fn create_staging(&self, id: RecordId) -> Result<PathBuf> {
        self.layout.new_staging(id)
    }

    fn remove_staging(&self, id: RecordId) -> Result<()> {
        self.layout.remove_staging(id)
    }

    fn database_target(&self, staging: &Path) -> Result<PathBuf> {
        let database = staged_database(staging);
        create_directory(&staging.join(DATABASE_DIRECTORY))?;
        Ok(database)
    }

    fn stage_files(
        &self,
        dataset: &DatasetLocation,
        staging: &Path,
        synthetic: bool,
    ) -> Result<()> {
        // Only what the snapshot refers to: a later or unreferenced file is not
        // part of this backup.
        for blob in referenced_blobs(&staged_database(staging))? {
            stage_blob(dataset.directory(), staging, &blob)?;
        }
        self.record_missing_links(staging)?;
        let manifest = dataset.directory().join("fixture-manifest.json");
        if synthetic && manifest.is_file() {
            create_directory(&staging.join("fixtures"))?;
            copy_file(&manifest, &staging.join("fixtures/fixture-manifest.json"))?;
        }
        Ok(())
    }

    fn stage_settings(
        &self,
        staging: &Path,
        settings: &BackupSettingsView,
        language: Language,
    ) -> Result<()> {
        create_directory(&staging.join("settings"))?;
        let mut file = create_file(&staging.join("settings/profile-settings.json"))?;
        let document = settings_document(settings, language);
        io::Write::write_all(&mut file, document.as_bytes()).map_err(failure)
    }

    fn empty_file(&self, staging: &Path) -> Result<PathBuf> {
        let path = staging.join("probe");
        create_file(&path)?;
        Ok(path)
    }

    fn remove_partial_copy(&self, destination: &Path, run: BackupRunId) -> Result<()> {
        wl_platform::remove_partial_copy(destination, run)
    }

    fn remove_unrecorded_copy(&self, destination: &Path, run: &RunRecord) -> Result<()> {
        // What was published is the ciphertext, or else the plain archive.
        let encrypted = run.ciphertext_sha256.is_some();
        let digest = run
            .ciphertext_sha256
            .as_ref()
            .or(run.plaintext_sha256.as_ref());
        digest.map_or(Ok(()), |sha256| {
            wl_backup::remove_unrecorded_copy(
                destination,
                run.id,
                run.started_at,
                encrypted,
                sha256,
            )
        })
    }

    fn path_policy(&self, destinations: &[PathBuf]) -> Result<Box<dyn PathPolicy>> {
        let policy = FilesystemPathPolicy::new(self.layout.root())?;
        Ok(Box::new(policy.with_destinations(destinations)))
    }
}

/// Every text written here is a fixed code, a number or a recipient the codec
/// has parsed, so none needs escaping.
fn settings_document(settings: &BackupSettingsView, language: Language) -> String {
    let language = match language {
        Language::It => "it",
        Language::En => "en",
    };
    let encryption = match settings.encryption {
        EncryptionSetting::Unset => "unset",
        EncryptionSetting::Recipient => "recipient",
        EncryptionSetting::PlaintextAcknowledged => "plaintext",
    };
    let recipient = (settings.recipient.as_ref())
        .map_or_else(|| "null".to_owned(), |text| format!("\"{text}\""));
    let retention = settings.retention;
    format!(
        "{{\n  \"language\": \"{language}\",\n  \"encryption\": \"{encryption}\",\n  \
         \"recipient\": {recipient},\n  \"interval_hours\": {},\n  \
         \"retention\": {{ \"daily\": {}, \"weekly\": {}, \"monthly\": {} }}\n}}\n",
        settings.interval_hours, retention.daily, retention.weekly, retention.monthly
    )
}

fn staged_database(staging: &Path) -> PathBuf {
    staging.join(DATABASE_DIRECTORY).join("business.sqlite")
}

/// Copies one referenced blob, hashing it on the way. A missing or altered one
/// fails the run by name.
fn stage_blob(dataset: &Path, staging: &Path, blob: &ReferencedBlob) -> Result<()> {
    let damaged = BlobHash::from_hex(&blob.sha256)
        .map(BackendError::BlobIntegrity)
        .ok_or(BackendError::DatasetDamaged)?;
    let source = blob_path(dataset, &blob.sha256);
    match fs::symlink_metadata(&source) {
        Ok(found) if found.is_file() => {}
        Err(cause) if cause.kind() != io::ErrorKind::NotFound => return Err(failure(cause)),
        _ => return Err(damaged),
    }
    let target = blob_path(staging, &blob.sha256);
    if let Some(shard) = target.parent() {
        create_directories(shard)?;
    }
    let (byte_len, sha256) = copy_hashing(&source, &mut create_file(&target)?).map_err(failure)?;
    if byte_len != blob.byte_len || sha256 != blob.sha256 {
        return Err(damaged);
    }
    Ok(())
}

fn copy_file(source: &Path, target: &Path) -> Result<()> {
    let mut from = File::open(source).map_err(failure)?;
    io::copy(&mut from, &mut create_file(target)?).map_err(failure)?;
    Ok(())
}

pub(crate) fn create_directory(path: &Path) -> Result<()> {
    owner_only_builder().create(path).map_err(failure)
}

/// Like [`create_directory`], with any missing parent.
pub(crate) fn create_directories(path: &Path) -> Result<()> {
    owner_only_builder()
        .recursive(true)
        .create(path)
        .map_err(failure)
}

fn owner_only_builder() -> DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}

/// A new owner-only file; an existing name is refused.
pub(crate) fn create_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map_err(failure)
}

pub(crate) fn failure(cause: io::Error) -> BackendError {
    match cause.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => BackendError::DiskFull,
        io::ErrorKind::PermissionDenied => BackendError::PermissionDenied,
        _ => BackendError::Storage,
    }
}
