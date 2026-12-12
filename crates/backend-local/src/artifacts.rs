//! Content-addressed files and the fixture manifest of one dataset directory,
//! owner-only.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};
use wl_application::{DatasetLocation, FixtureArtifacts};
use wl_backend_api::{BackendError, Result};
use wl_domain::FileSummary;
use wl_persistence::sha256_hex;

const CONTENT: &str = "files";
const MANIFEST: &str = "fixture-manifest.json";

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ProfileArtifacts;

impl FixtureArtifacts for ProfileArtifacts {
    fn clear(&self, location: &DatasetLocation) -> Result<()> {
        absent_is_done(fs::remove_file(manifest(location)))?;
        absent_is_done(fs::remove_dir_all(location.directory().join(CONTENT)))
    }

    /// The file is `files/<first two digits>/<sha256>`.
    fn write_content(&self, location: &DatasetLocation, sha256: &str, bytes: &[u8]) -> Result<()> {
        // Only a true digest becomes a file name.
        if sha256_hex(bytes) != sha256 {
            return Err(BackendError::InvalidValue);
        }
        let shard = location.directory().join(CONTENT).join(&sha256[..2]);
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&shard).map_err(failure)?;
        write_owner_only(&shard.join(sha256), bytes)
    }

    fn content_summary(&self, location: &DatasetLocation) -> Result<FileSummary> {
        let mut summary = FileSummary::default();
        let mut lines = Vec::new();
        for shard in entries(&location.directory().join(CONTENT))? {
            for file in entries(&shard)? {
                let bytes = fs::read(file).map_err(failure)?;
                summary.count += 1;
                summary.bytes += bytes.len() as u64;
                lines.push(format!("{} {}\n", sha256_hex(&bytes), bytes.len()));
            }
        }
        lines.sort_unstable();
        summary.digest = sha256_hex(lines.concat().as_bytes());
        Ok(summary)
    }

    fn write_manifest(&self, location: &DatasetLocation, bytes: &[u8]) -> Result<String> {
        write_owner_only(&manifest(location), bytes)?;
        Ok(sha256_hex(bytes))
    }

    fn read_manifest(&self, location: &DatasetLocation) -> Result<Option<Vec<u8>>> {
        match fs::read(manifest(location)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(cause) => Err(failure(cause)),
        }
    }
}

fn manifest(location: &DatasetLocation) -> PathBuf {
    location.directory().join(MANIFEST)
}

/// Durable before it returns.
fn write_owner_only(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(failure)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(failure)
}

/// The paths in `directory`, none when it does not exist.
fn entries(directory: &Path) -> Result<Vec<PathBuf>> {
    match fs::read_dir(directory) {
        Ok(found) => found
            .map(|entry| entry.map(|entry| entry.path()).map_err(failure))
            .collect(),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(cause) => Err(failure(cause)),
    }
}

fn absent_is_done(removal: io::Result<()>) -> Result<()> {
    match removal {
        Err(cause) if cause.kind() != io::ErrorKind::NotFound => Err(failure(cause)),
        _ => Ok(()),
    }
}

fn failure(cause: io::Error) -> BackendError {
    match cause.kind() {
        io::ErrorKind::StorageFull => BackendError::DiskFull,
        io::ErrorKind::PermissionDenied => BackendError::PermissionDenied,
        _ => BackendError::Storage,
    }
}
