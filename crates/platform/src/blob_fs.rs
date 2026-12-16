//! Durable, never-replacing publication of content-addressed files. A blob is
//! written and synced outside its final directory, then hard-linked into place,
//! which fails when the name is taken. The caller names and hashes the content.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};
use wl_backend_api::{BackendError, Result};
use wl_domain::IdSource;

use crate::{RandomIdSource, owner_only};

/// A synced temporary file, removed when dropped.
#[derive(Debug)]
pub struct StagedBlob {
    path: PathBuf,
}

/// Creates an owner-only temporary file in `temporary_directory`, fills it
/// through `write` and syncs it. Nothing is left behind on failure.
pub fn stage_blob(
    temporary_directory: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<StagedBlob> {
    owner_only::ensure_directory(temporary_directory)?;
    let path = temporary_directory.join(RandomIdSource.next_id().to_string());
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path).map_err(owner_only::storage_error)?;
    // Owns the file from here, so that every failure removes it.
    let staged = StagedBlob { path };
    write(&mut file)
        .and_then(|()| file.sync_all())
        .map_err(owner_only::storage_error)?;
    Ok(staged)
}

impl StagedBlob {
    /// Where the staged bytes are, to be checked before publication.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Links the staged bytes at `target` and makes the entry durable. Returns
    /// `false`, leaving it untouched, when `target` already exists.
    pub fn publish(self, target: &Path) -> Result<bool> {
        let shard = target.parent().ok_or(BackendError::Storage)?;
        owner_only::ensure_directory(shard)?;
        let created = match fs::hard_link(&self.path, target) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => false,
            Err(error) => return Err(owner_only::storage_error(error)),
        };
        sync_entries(target)?;
        Ok(created)
    }
}

impl Drop for StagedBlob {
    fn drop(&mut self) {
        // Best effort: a leftover is outside the content and never read.
        let _ = fs::remove_file(&self.path);
    }
}

/// Syncs the shard, the content directory and the dataset directory, any of
/// which may just have gained an entry. Other systems than Unix have no
/// directory handle to flush.
fn sync_entries(target: &Path) -> Result<()> {
    if cfg!(unix) {
        for directory in target.ancestors().skip(1).take(3) {
            File::open(directory)
                .and_then(|handle| handle.sync_all())
                .map_err(owner_only::storage_error)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn leftovers(directory: &Path) -> usize {
        fs::read_dir(directory).unwrap().count()
    }

    #[test]
    fn fr_file_06_a_published_blob_is_never_replaced() {
        let dataset = tempfile::tempdir().unwrap();
        let temporary = dataset.path().join("blob-tmp");
        let target = dataset.path().join("files/ab/abc");

        let first = stage_blob(&temporary, |file| file.write_all(b"first")).unwrap();
        assert_eq!(first.publish(&target), Ok(true));
        let second = stage_blob(&temporary, |file| file.write_all(b"second")).unwrap();
        assert_eq!(second.publish(&target), Ok(false));

        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert_eq!(leftovers(&temporary), 0);
    }

    #[test]
    fn fr_file_06_a_full_disk_leaves_no_temporary_file() {
        let dataset = tempfile::tempdir().unwrap();
        let temporary = dataset.path().join("blob-tmp");

        let staged = stage_blob(&temporary, |file| {
            file.write_all(b"part")?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        });

        assert_eq!(staged.unwrap_err(), BackendError::DiskFull);
        assert_eq!(leftovers(&temporary), 0);
    }
}
