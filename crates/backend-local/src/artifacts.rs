//! Content-addressed files and the fixture manifest of one dataset directory,
//! owner-only.

use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};
use wl_application::documents::BlobStore as _;
use wl_application::{DatasetLocation, FixtureArtifacts};
use wl_backend_api::{BackendError, Result};
use wl_domain::FileSummary;
use wl_persistence::{ReferencedBlob, is_synthetic, referenced_blobs, sha256_hex};

use crate::blobs::{CONTENT, DatasetBlobs};

const MANIFEST: &str = "fixture-manifest.json";

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ProfileArtifacts;

impl FixtureArtifacts for ProfileArtifacts {
    /// Refused unless the store says it is synthetic.
    fn clear(&self, location: &DatasetLocation) -> Result<()> {
        if !is_synthetic(&location.database())? {
            return Err(BackendError::SyntheticRequired);
        }
        absent_is_done(fs::remove_file(manifest(location)))?;
        absent_is_done(fs::remove_dir_all(location.directory().join(CONTENT)))
    }

    fn write_content(&self, location: &DatasetLocation, sha256: &str, bytes: &[u8]) -> Result<()> {
        // Only a true digest becomes a file name.
        if sha256_hex(bytes) != sha256 {
            return Err(BackendError::InvalidValue);
        }
        DatasetBlobs::new(location).put(bytes).map(drop)
    }

    /// The summary of the database's `file` rows, computed from the stored
    /// bytes. A store that does not hold exactly the referenced blobs, each
    /// under its own name, has no digest and so equals no record summary.
    fn content_summary(&self, location: &DatasetLocation) -> Result<FileSummary> {
        let referenced = referenced_blobs(&location.database())?;
        let (stored, misnamed) = stored_blobs(&location.directory().join(CONTENT))?;
        let held = referenced.len() == stored.len()
            && (referenced.iter()).all(|blob| stored.get(&blob.sha256) == Some(&blob.byte_len));
        if misnamed || !held {
            return Ok(FileSummary {
                count: stored.len() as u64,
                bytes: stored.values().sum(),
                digest: String::new(),
            });
        }
        Ok(row_summary(&referenced))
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

/// The length of each blob by the digest of its bytes, and whether any file is
/// named otherwise.
fn stored_blobs(content: &Path) -> Result<(BTreeMap<String, u64>, bool)> {
    let mut stored = BTreeMap::new();
    let mut misnamed = false;
    for shard in entries(content)? {
        for file in entries(&shard)? {
            let bytes = fs::read(&file).map_err(failure)?;
            let sha256 = sha256_hex(&bytes);
            misnamed |= file.file_name().is_none_or(|name| name != sha256.as_str());
            stored.insert(sha256, bytes.len() as u64);
        }
    }
    Ok((stored, misnamed))
}

/// One line per `file` row, as the record summary counts them.
fn row_summary(referenced: &[ReferencedBlob]) -> FileSummary {
    let mut summary = FileSummary::default();
    let mut lines = String::new();
    for blob in referenced {
        for _ in 0..blob.file_rows {
            summary.count += 1;
            summary.bytes += blob.byte_len;
            lines.push_str(&format!("{} {}\n", blob.sha256, blob.byte_len));
        }
    }
    summary.digest = sha256_hex(lines.as_bytes());
    summary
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
