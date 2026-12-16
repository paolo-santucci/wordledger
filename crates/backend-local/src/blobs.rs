//! The content store of one dataset: `files/<first two digits>/<sha256>`
//! (AD-02). A blob is written outside `files/`, checked and then linked into
//! place, so that nothing in the store is ever written twice.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use wl_application::DatasetLocation;
use wl_application::documents::{BlobRef, BlobState, BlobStore};
use wl_backend_api::{BackendError, BlobHash, Result};
use wl_domain::UtcTimestamp;
use wl_persistence::sha256_hex;
use wl_platform::stage_blob;

use crate::backups::failure;

pub(crate) const CONTENT: &str = "files";
const TEMPORARY: &str = "blob-tmp";

/// Where the blob named `sha256`, a true digest, is in `directory`.
pub(crate) fn blob_path(directory: &Path, sha256: &str) -> PathBuf {
    directory.join(CONTENT).join(&sha256[..2]).join(sha256)
}

/// The blob port over one dataset directory.
pub(crate) struct DatasetBlobs {
    directory: PathBuf,
}

impl DatasetBlobs {
    pub(crate) fn new(location: &DatasetLocation) -> Self {
        Self {
            directory: location.directory().to_path_buf(),
        }
    }

    fn store(&self, sha256: &str, write: impl FnOnce(&mut File) -> io::Result<()>) -> Result<()> {
        let digest = BlobHash::from_hex(sha256).ok_or(BackendError::InvalidValue)?;
        let staged = stage_blob(&self.directory.join(TEMPORARY), write)?;
        // What the disk holds, not what was meant to be written.
        if sha256_hex(&fs::read(staged.path()).map_err(failure)?) != sha256 {
            return Err(BackendError::Storage);
        }
        let target = blob_path(&self.directory, sha256);
        let intact = staged.publish(&target)?
            || self
                .read(sha256)?
                .is_some_and(|found| sha256_hex(&found) == sha256);
        intact
            .then_some(())
            .ok_or(BackendError::BlobIntegrity(digest))
    }

    /// `None` when there is no such blob.
    fn read(&self, sha256: &str) -> Result<Option<Vec<u8>>> {
        match fs::read(blob_path(&self.directory, sha256)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(cause) => Err(failure(cause)),
        }
    }
}

impl BlobStore for DatasetBlobs {
    /// Stores `bytes` once. Stored bytes that differ from their name are
    /// `BlobIntegrity` and stay as they are.
    fn put(&self, bytes: &[u8]) -> Result<BlobRef> {
        let sha256 = sha256_hex(bytes);
        self.store(&sha256, |file| file.write_all(bytes))?;
        Ok(BlobRef {
            sha256,
            byte_len: bytes.len() as u64,
        })
    }

    fn get(&self, sha256: &str) -> Result<Vec<u8>> {
        let digest = BlobHash::from_hex(sha256).ok_or(BackendError::InvalidValue)?;
        self.read(sha256)?
            .filter(|bytes| sha256_hex(bytes) == sha256)
            .ok_or(BackendError::BlobIntegrity(digest))
    }

    fn state(&self, sha256: &str) -> Result<BlobState> {
        BlobHash::from_hex(sha256).ok_or(BackendError::InvalidValue)?;
        Ok(match self.read(sha256)? {
            None => BlobState::Missing,
            Some(bytes) if sha256_hex(&bytes) == sha256 => BlobState::Present,
            Some(_) => BlobState::Altered,
        })
    }

    fn stored_before(&self, cutoff: UtcTimestamp) -> Result<Vec<BlobRef>> {
        let millis = u64::try_from(cutoff.unix_millis()).map_err(|_| BackendError::InvalidValue)?;
        let cutoff = SystemTime::UNIX_EPOCH + Duration::from_millis(millis);
        let mut found = Vec::new();
        for shard in entries(&self.directory.join(CONTENT))? {
            for blob in entries(&shard)? {
                let name = blob.file_name().and_then(|name| name.to_str());
                let Some(sha256) = name.filter(|name| BlobHash::from_hex(name).is_some()) else {
                    continue;
                };
                let metadata = fs::symlink_metadata(&blob).map_err(failure)?;
                if metadata.is_file() && metadata.modified().map_err(failure)? < cutoff {
                    found.push(BlobRef {
                        sha256: sha256.to_owned(),
                        byte_len: metadata.len(),
                    });
                }
            }
        }
        Ok(found)
    }

    fn remove(&self, sha256: &str) -> Result<()> {
        BlobHash::from_hex(sha256).ok_or(BackendError::InvalidValue)?;
        match fs::remove_file(blob_path(&self.directory, sha256)) {
            Err(cause) if cause.kind() != io::ErrorKind::NotFound => Err(failure(cause)),
            _ => Ok(()),
        }
    }
}

/// The entries of `directory`; none if it does not exist.
fn entries(directory: &Path) -> Result<Vec<PathBuf>> {
    match fs::read_dir(directory) {
        Ok(found) => found
            .map(|entry| entry.map(|entry| entry.path()).map_err(failure))
            .collect(),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(cause) => Err(failure(cause)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(directory: &Path) -> usize {
        fs::read_dir(directory).map_or(0, Iterator::count)
    }

    #[test]
    fn fr_file_06_put_never_replaces() {
        let dataset = tempfile::tempdir().unwrap();
        let location = DatasetLocation::new(dataset.path());
        let store = DatasetBlobs::new(&location);
        let stored = store.put(b"synthetic content").unwrap();
        assert_eq!(store.put(b"synthetic content"), Ok(stored.clone()));
        assert_eq!(stored.byte_len, 17);
        assert_eq!(store.get(&stored.sha256).unwrap(), b"synthetic content");
        let path = blob_path(dataset.path(), &stored.sha256);
        fs::write(&path, b"other bytes").unwrap();
        let damaged = BackendError::BlobIntegrity(BlobHash::from_hex(&stored.sha256).unwrap());

        assert_eq!(store.put(b"synthetic content"), Err(damaged));
        assert_eq!(store.get(&stored.sha256), Err(damaged));
        assert_eq!(store.state(&stored.sha256), Ok(BlobState::Altered));
        assert_eq!(fs::read(&path).unwrap(), b"other bytes");
        fs::remove_file(&path).unwrap();
        assert_eq!(store.get(&stored.sha256), Err(damaged));
        assert_eq!(store.state(&stored.sha256), Ok(BlobState::Missing));

        let full = store.store(&stored.sha256, |file| {
            file.write_all(b"part")?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        });

        assert_eq!(full, Err(BackendError::DiskFull));
        assert!(!path.exists());
        assert_eq!(entries(&dataset.path().join(TEMPORARY)), 0);
    }
}
