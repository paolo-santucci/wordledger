//! Owner-only files, digests and I/O error mapping.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};
use wl_backend_api::{ArchiveRejection, BackendError, Result};

const BUFFER: usize = 64 * 1024;

/// The plain archive, written inside a staging directory.
pub(crate) const PLAIN_NAME: &str = "plain.zip";
/// Its ciphertext, beside it.
pub(crate) const SEALED_NAME: &str = "plain.zip.age";

pub(crate) fn rejected(reason: ArchiveRejection) -> BackendError {
    BackendError::ArchiveRejected(reason)
}

pub(crate) fn io_error(error: io::Error) -> BackendError {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => BackendError::DiskFull,
        ErrorKind::PermissionDenied => BackendError::PermissionDenied,
        _ => BackendError::Storage,
    }
}

/// An error while reading archive bytes. One the operating system reported is
/// an I/O failure; the rest come from the ZIP, Deflate or age parsers and mean
/// damaged content, as does a seek the content sent out of the file (the
/// system's "invalid input").
pub(crate) fn read_error(error: io::Error, reason: ArchiveRejection) -> BackendError {
    if error.raw_os_error().is_some() && error.kind() != ErrorKind::InvalidInput {
        io_error(error)
    } else {
        rejected(reason)
    }
}

/// Fails if anything, a dangling link included, is already at `path`.
pub(crate) fn create_new_owner_only(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Makes the names in a directory durable, where directories can be synced.
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// For files in staging, where an earlier attempt may have left one. Removing
/// first means a link is never written through.
pub(crate) fn replace_owner_only(path: &Path) -> Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(io_error(error)),
        _ => create_new_owner_only(path).map_err(io_error),
    }
}

/// Counts and hashes what passes through to `inner`.
pub(crate) struct Hashing<W> {
    inner: W,
    digest: Sha256,
    bytes: u64,
}

impl<W: Write> Hashing<W> {
    pub(crate) fn new(inner: W) -> Self {
        Self {
            inner,
            digest: Sha256::new(),
            bytes: 0,
        }
    }

    /// The inner writer, the byte count and the lowercase hex digest.
    pub(crate) fn finish(self) -> (W, u64, String) {
        (self.inner, self.bytes, hex(&self.digest.finalize()))
    }
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buffer)?;
        self.digest.update(&buffer[..written]);
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(crate) enum CopyError {
    Read(io::Error),
    Write(io::Error),
}

/// Copies to the end, telling a failing source from a failing target.
pub(crate) fn copy(
    source: &mut impl Read,
    target: &mut impl Write,
) -> std::result::Result<(), CopyError> {
    let mut buffer = vec![0; BUFFER];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => return target.flush().map_err(CopyError::Write),
            Ok(read) => target
                .write_all(&buffer[..read])
                .map_err(CopyError::Write)?,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(CopyError::Read(error)),
        }
    }
}

/// Size and digest of everything left in `source`.
pub(crate) fn measure(source: &mut impl Read) -> io::Result<(u64, String)> {
    let mut target = Hashing::new(io::sink());
    match copy(source, &mut target) {
        Ok(()) => {
            let (_, bytes, sha256) = target.finish();
            Ok((bytes, sha256))
        }
        Err(CopyError::Read(error) | CopyError::Write(error)) => Err(error),
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
