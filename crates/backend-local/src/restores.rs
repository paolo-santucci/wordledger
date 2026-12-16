//! The composition of restore over one profile.

use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    sync::Arc,
};

use wl_application::{
    ArchiveCodec, DatasetLayout, DatasetLocation, DatasetService, RestorePorts, RestoreService,
    RestoreWorkspace,
};
use wl_backend_api::Result;
use wl_backup::ZipAgeCodec;
use wl_domain::RecordId;
use wl_persistence::{SqliteDatasetFiles, SqliteProfileCatalog};
use wl_platform::FileProfileLock;

use crate::{
    LocalBackend, SharedClock,
    artifacts::ProfileArtifacts,
    backups::{ProfileWorkspace, create_directory, failure},
};

pub(crate) type Restores =
    RestoreService<SqliteDatasetFiles, SqliteProfileCatalog, FileProfileLock>;

/// A ZIP starts with these; anything else the codec accepts is encrypted.
const ZIP_MAGIC: &[u8] = b"PK";

impl LocalBackend {
    pub(crate) fn restores(&self) -> Result<Restores> {
        self.restores_with(ProfileWorkspace::new(self.layout()?))
    }

    pub(crate) fn restores_with(
        &self,
        workspace: impl RestoreWorkspace + 'static,
    ) -> Result<Restores> {
        let codec = ZipAgeCodec::new(SharedClock(Arc::clone(&self.clock)));
        self.restores_from(codec, workspace)
    }

    pub(crate) fn restores_from(
        &self,
        codec: impl ArchiveCodec + 'static,
        workspace: impl RestoreWorkspace + 'static,
    ) -> Result<Restores> {
        let layout = self.layout()?;
        let locks = layout.locks();
        let datasets = DatasetService::new(
            SqliteDatasetFiles,
            self.catalog(),
            locks,
            self.environment(layout),
        )
        .with_archive(Box::new(self.backups()?));
        let ports = RestorePorts {
            codec: Box::new(codec),
            workspace: Box::new(workspace),
            artifacts: Box::new(ProfileArtifacts),
        };
        Ok(RestoreService::new(
            datasets,
            ports,
            Arc::clone(&self.reviews),
        ))
    }
}

impl RestoreWorkspace for ProfileWorkspace {
    fn promote(&self, staged: &DatasetLocation, instance: RecordId) -> Result<DatasetLocation> {
        // The profile root, where the legacy store lives, holds the datasets.
        let datasets = self.layout.legacy().directory().join("datasets");
        if !datasets.is_dir() {
            create_directory(&datasets)?;
            sync_directory(self.layout.root())?;
        }
        let target = datasets.join(instance.to_string());
        // Same file system; the name is new, so nothing is replaced.
        fs::rename(staged.directory(), &target).map_err(failure)?;
        sync_directory(&datasets)?;
        Ok(DatasetLocation::new(target))
    }

    fn is_encrypted(&self, path: &Path) -> Result<bool> {
        let mut head = Vec::new();
        File::open(path)
            .map_err(failure)?
            .take(ZIP_MAGIC.len() as u64)
            .read_to_end(&mut head)
            .map_err(failure)?;
        Ok(head != ZIP_MAGIC)
    }
}

/// Makes a new name durable; other systems have no directory handle to flush.
fn sync_directory(directory: &Path) -> Result<()> {
    if cfg!(unix) {
        File::open(directory)
            .and_then(|handle: File| handle.sync_all())
            .map_err(failure)?;
    }
    Ok(())
}
