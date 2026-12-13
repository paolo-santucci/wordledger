//! Owner-only, no-overwrite handling of the files around a database.

use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
use wl_backend_api::{BackendError, Result};

use crate::{error, migrations::hex};

const BUFFER: usize = 64 * 1024;

/// Atomically takes the file name with owner-only permissions, which SQLite
/// then copies to the WAL files. An existing file is `InvalidValue`.
pub(crate) fn claim(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map_err(|cause| match cause.kind() {
        io::ErrorKind::AlreadyExists => BackendError::InvalidValue,
        _ => error::io(cause),
    })
}

/// Removes a database this process claimed, with its sidecars. Best effort: the
/// original failure is the one reported.
pub(crate) fn discard(database: &Path) {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let mut name = database.as_os_str().to_owned();
        name.push(suffix);
        let _ = fs::remove_file(name);
    }
}

/// Streams `path` into `sink` and returns its length and SHA-256.
pub(crate) fn transfer(path: &Path, sink: &mut impl Write) -> io::Result<(u64, String)> {
    let mut source = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; BUFFER];
    let mut length = 0;
    loop {
        let read = source.read(&mut buffer)?;
        if read == 0 {
            return Ok((length, hex(&digest.finalize())));
        }
        digest.update(&buffer[..read]);
        sink.write_all(&buffer[..read])?;
        length += read as u64;
    }
}

/// Creates the directory and its missing parents for their owner only.
pub(crate) fn create_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// Makes a new directory entry durable, where the platform allows it.
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
