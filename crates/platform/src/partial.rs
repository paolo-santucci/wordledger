//! The unfinished copy a publication leaves in a destination when interrupted.

use std::{fs, io, path::Path};
use wl_backend_api::{BackupRunId, Result};

use crate::owner_only;

/// Deletes the partial copy of `run` and nothing else; absent is success. A
/// link under that name is removed, not followed.
pub fn remove_partial_copy(destination: &Path, run: BackupRunId) -> Result<()> {
    let partial = destination.join(format!(".wordledger-partial-{}.tmp", run.0));
    match fs::remove_file(partial) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(owner_only::storage_error(error))
        }
        _ => Ok(()),
    }
}
