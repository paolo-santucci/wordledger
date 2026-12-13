//! Owner-only entries. On Unix, directories are 0700 and files 0600 whatever
//! the umask. On Windows the profile inherits the per-user `%LOCALAPPDATA%`
//! ACL, so there is nothing to change. Neither protects against the same user.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io,
    path::Path,
};
use wl_backend_api::{BackendError, Result};

#[derive(Clone, Copy)]
enum Entry {
    Directory,
    File,
}

/// Creates a directory and any missing parent, and restricts the directory
/// even if it already existed.
pub(crate) fn ensure_directory(path: &Path) -> Result<()> {
    builder()
        .recursive(true)
        .create(path)
        .and_then(|()| restrict(path, Entry::Directory))
        .map_err(storage_error)
}

/// Creates a directory that must not exist yet.
pub(crate) fn create_directory(path: &Path) -> Result<()> {
    builder()
        .create(path)
        .and_then(|()| restrict(path, Entry::Directory))
        .map_err(storage_error)
}

/// Opens a file for reading and writing, creating it empty if absent.
pub(crate) fn open_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(path).map_err(storage_error)?;
    restrict(path, Entry::File).map_err(storage_error)?;
    Ok(file)
}

/// Restricts the regular files directly inside `directory`.
pub(crate) fn restrict_files(directory: &Path) -> Result<()> {
    restrict(directory, Entry::Directory)
        .and_then(|()| restrict_entries(directory, 0))
        .map_err(storage_error)
}

/// Restricts a directory, its files and its subdirectories down to `depth`
/// levels.
pub(crate) fn restrict_tree(directory: &Path, depth: u8) -> Result<()> {
    restrict(directory, Entry::Directory)
        .and_then(|()| restrict_entries(directory, depth + 1))
        .map_err(storage_error)
}

pub(crate) fn storage_error(error: io::Error) -> BackendError {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            BackendError::PermissionDenied
        }
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => BackendError::DiskFull,
        _ => BackendError::Storage,
    }
}

/// Links are neither followed nor changed, and an entry that vanishes meanwhile
/// (a SQLite sidecar, say) is skipped. Subdirectories are entered while
/// `levels` is above one.
fn restrict_entries(directory: &Path, levels: u8) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let outcome = if kind.is_file() {
            restrict(&path, Entry::File)
        } else if kind.is_dir() && levels > 1 {
            restrict(&path, Entry::Directory).and_then(|()| restrict_entries(&path, levels - 1))
        } else {
            Ok(())
        };
        match outcome {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            other => other?,
        }
    }
    Ok(())
}

fn builder() -> DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}

#[cfg(unix)]
fn restrict(path: &Path, entry: Entry) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let wanted = match entry {
        Entry::Directory => 0o700,
        Entry::File => 0o600,
    };
    if fs::metadata(path)?.permissions().mode() & 0o7777 == wanted {
        return Ok(());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(wanted))
}

#[cfg(not(unix))]
fn restrict(_path: &Path, _entry: Entry) -> io::Result<()> {
    Ok(())
}
