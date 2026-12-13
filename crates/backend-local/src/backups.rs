//! The composition of backups over one profile: the archive codec, the folder
//! publisher and the staging tree.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use wl_application::{
    ArchiveCodec, BackupEnvironment, BackupPorts, BackupService, BackupWorkspace, DatasetLocation,
    PathPolicy, Publisher, RunRecord,
};
use wl_backend_api::{
    BackendError, BackupRunId, BackupSettingsView, EncryptionSetting, Language, Result,
};
use wl_backup::{FolderPublisher, ZipAgeCodec};
use wl_domain::{Clock, RecordId};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles};
use wl_platform::{FilesystemPathPolicy, ProfileLayout, RandomIdSource};

use crate::{LocalBackend, SharedClock};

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
        let layout = self.layout()?;
        let ports = BackupPorts {
            files: Box::new(SqliteDatasetFiles),
            catalog: Box::new(self.catalog()),
            lock: Box::new(layout.locks()),
            store: self.store(),
            codec: Box::new(codec),
            publisher: Box::new(publisher),
            workspace: Box::new(ProfileWorkspace(layout)),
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

/// Staging in the profile; every entry it makes is owner-only.
pub(crate) struct ProfileWorkspace(pub(crate) ProfileLayout);

impl BackupWorkspace for ProfileWorkspace {
    fn create_staging(&self, id: RecordId) -> Result<PathBuf> {
        self.0.new_staging(id)
    }

    fn remove_staging(&self, id: RecordId) -> Result<()> {
        self.0.remove_staging(id)
    }

    fn database_target(&self, staging: &Path) -> Result<PathBuf> {
        let directory = staging.join("database");
        create_directory(&directory)?;
        Ok(directory.join("business.sqlite"))
    }

    fn stage_files(
        &self,
        dataset: &DatasetLocation,
        staging: &Path,
        synthetic: bool,
    ) -> Result<()> {
        let files = dataset.directory().join("files");
        if files.is_dir() {
            copy_tree(&files, &staging.join("files"))?;
        }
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
        let policy = FilesystemPathPolicy::new(self.0.root())?;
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

/// Copies directories and regular files; anything else is refused.
fn copy_tree(source: &Path, target: &Path) -> Result<()> {
    create_directory(target)?;
    for entry in fs::read_dir(source).map_err(failure)? {
        let entry = entry.map_err(failure)?;
        let kind = entry.file_type().map_err(failure)?;
        let into = target.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &into)?;
        } else if kind.is_file() {
            copy_file(&entry.path(), &into)?;
        } else {
            return Err(BackendError::Storage);
        }
    }
    Ok(())
}

fn copy_file(source: &Path, target: &Path) -> Result<()> {
    let mut from = File::open(source).map_err(failure)?;
    io::copy(&mut from, &mut create_file(target)?).map_err(failure)?;
    Ok(())
}

pub(crate) fn create_directory(path: &Path) -> Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(failure)
}

fn create_file(path: &Path) -> Result<File> {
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
