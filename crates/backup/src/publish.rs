//! Copies into destination folders: written under a partial name, read back,
//! and only then given the final name, which is never overwritten. Retention
//! deletes only files that still match what was recorded.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::Path;

use wl_application::{CopyRecord, CopyState, Publisher, SealedArchive};
use wl_backend_api::{BackendError, BackupRunId, CopyFailure, Result};
use wl_domain::{Clock, UtcTimestamp};

use crate::files::{self, CopyError, io_error};

/// Publishes into folders. The clock dates each verified copy.
#[derive(Debug)]
pub struct FolderPublisher<C> {
    clock: C,
    pub(crate) seams: Seams,
}

/// The file operations tests replace to provoke faults.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seams {
    pub(crate) copy: fn(&mut File, &mut File) -> std::result::Result<(), CopyError>,
    pub(crate) link: fn(&Path, &Path) -> io::Result<()>,
    pub(crate) remove: fn(&Path) -> io::Result<()>,
}

impl Default for Seams {
    fn default() -> Self {
        Self {
            copy: |source, target| files::copy(source, target),
            link: |partial, published| fs::hard_link(partial, published),
            remove: |path| fs::remove_file(path),
        }
    }
}

/// Why a copy was not made.
enum Fault {
    /// The staged archive could not be read: the whole run fails.
    Staging(BackendError),
    /// Only this destination fails.
    Destination(CopyFailure),
}

/// What is at a recorded name now.
enum Found {
    Recorded,
    /// Absent or altered.
    MissingOrChanged,
    /// It could not be read, so nothing is concluded.
    Unknown,
}

impl<C: Clock> FolderPublisher<C> {
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            seams: Seams::default(),
        }
    }

    fn place(
        &self,
        archive: &SealedArchive,
        destination: &Path,
        run: BackupRunId,
        file_name: &str,
    ) -> std::result::Result<(), Fault> {
        let mut source =
            File::open(&archive.path).map_err(|error| Fault::Staging(io_error(error)))?;
        // Never created: an unplugged drive must not become a local folder.
        if !fs::metadata(destination).map_err(at_destination)?.is_dir() {
            return Err(Fault::Destination(CopyFailure::DestinationMissing));
        }
        let partial = destination.join(format!(".wordledger-partial-{}.tmp", run.0));
        let target = files::create_new_owner_only(&partial).map_err(at_destination)?;
        let published = destination.join(file_name);
        let placed = self
            .write_verified(&mut source, target, &partial, archive)
            .and_then(|()| self.name(&partial, &published));
        // Gone already after a rename. A leftover is cleaned at the next start.
        let _ = fs::remove_file(&partial);
        placed?;
        make_durable(destination, &published)
    }

    /// Writes the partial, syncs it and reads it back.
    fn write_verified(
        &self,
        source: &mut File,
        mut target: File,
        partial: &Path,
        archive: &SealedArchive,
    ) -> std::result::Result<(), Fault> {
        (self.seams.copy)(source, &mut target).map_err(|error| match error {
            CopyError::Read(error) => Fault::Staging(io_error(error)),
            CopyError::Write(error) => at_destination(error),
        })?;
        target.sync_all().map_err(at_destination)?;
        drop(target);
        let mut written = File::open(partial).map_err(at_destination)?;
        let (bytes, sha256) = files::measure(&mut written).map_err(at_destination)?;
        if bytes != archive.bytes || sha256 != archive.sha256 {
            return Err(Fault::Destination(CopyFailure::VerificationMismatch));
        }
        Ok(())
    }

    /// Gives the partial its final name, failing if that name is taken.
    fn name(&self, partial: &Path, published: &Path) -> std::result::Result<(), Fault> {
        let taken = Fault::Destination(CopyFailure::NameCollision);
        match (self.seams.link)(partial, published) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(taken),
            // FAT, exFAT and some synced folders have no hard links, and say so
            // in different ways. Between this check and the rename another
            // writer could take the name; the format accepts that race, as the
            // name holds the run id and maintenance is locked.
            Err(_) => match fs::symlink_metadata(published) {
                Ok(_) => Err(taken),
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    fs::rename(partial, published).map_err(at_destination)
                }
                Err(error) => Err(at_destination(error)),
            },
        }
    }

    /// The new state of a copy retention wants gone, if it changed.
    fn delete(&self, destination: &Path, copy: &CopyRecord) -> Option<CopyState> {
        match find(destination, copy) {
            Found::Recorded => match (self.seams.remove)(&destination.join(&copy.file_name)) {
                Ok(()) => Some(CopyState::Pruned),
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    Some(CopyState::MissingOrChanged)
                }
                // Still there and still listed.
                Err(_) => None,
            },
            Found::MissingOrChanged => Some(CopyState::MissingOrChanged),
            Found::Unknown => None,
        }
    }
}

impl<C: Clock> Publisher for FolderPublisher<C> {
    fn publish(
        &self,
        archive: &SealedArchive,
        destination: &Path,
        run: BackupRunId,
    ) -> Result<CopyRecord> {
        let file_name = published_name(archive.created_at, run, archive.encrypted);
        let mut record = CopyRecord {
            run,
            file_name,
            state: CopyState::LocallyVerified,
            bytes: None,
            sha256: None,
            verified_at: None,
        };
        match self.place(archive, destination, run, &record.file_name) {
            Ok(()) => {
                record.bytes = Some(archive.bytes);
                record.sha256 = Some(archive.sha256.clone());
                record.verified_at = Some(self.clock.now());
            }
            Err(Fault::Destination(failure)) => record.state = CopyState::Failed(failure),
            Err(Fault::Staging(error)) => return Err(error),
        }
        Ok(record)
    }

    fn prune(
        &self,
        destination: &Path,
        current: &CopyRecord,
        delete: &[CopyRecord],
    ) -> Result<Vec<CopyRecord>> {
        // An absent destination says nothing about the copies on it.
        if !destination.is_dir() {
            return Ok(Vec::new());
        }
        let changed = |copy: &CopyRecord, state| CopyRecord {
            state,
            ..copy.clone()
        };
        match find(destination, current) {
            Found::Recorded => {}
            Found::MissingOrChanged => {
                return Ok(vec![changed(current, CopyState::MissingOrChanged)]);
            }
            Found::Unknown => return Ok(Vec::new()),
        }
        Ok(delete
            .iter()
            .filter(|copy| copy.state == CopyState::LocallyVerified)
            .filter(|copy| copy.run != current.run && copy.file_name != current.file_name)
            .filter_map(|copy| Some(changed(copy, self.delete(destination, copy)?)))
            .collect())
    }
}

/// Deletes the copy `run` published but never recorded. The name alone proves
/// nothing, so the file goes only when it also holds exactly the archive whose
/// digest the run recorded. Anything else is left alone.
pub fn remove_unrecorded_copy(
    destination: &Path,
    run: BackupRunId,
    created: UtcTimestamp,
    encrypted: bool,
    sha256: &str,
) -> Result<()> {
    let path = destination.join(published_name(created, run, encrypted));
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => {}
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(io_error(error)),
        _ => return Ok(()),
    }
    let (_, found) = File::open(&path)
        .and_then(|mut file| files::measure(&mut file))
        .map_err(io_error)?;
    if found == sha256 {
        fs::remove_file(&path).map_err(io_error)?;
    }
    Ok(())
}

/// `wordledger-<YYYYMMDDTHHMMSSZ>-<run8>.zip[.age]`.
fn published_name(created: UtcTimestamp, run: BackupRunId, encrypted: bool) -> String {
    let stamp: String = created
        .to_rfc3339()
        .chars()
        .take_while(|&character| character != '.')
        .filter(|character| !matches!(character, '-' | ':'))
        .collect();
    let run = run.0.to_string();
    let suffix = if encrypted { ".age" } else { "" };
    format!("wordledger-{stamp}Z-{}.zip{suffix}", &run[..8])
}

/// Syncs the directory, taking back the new name if that fails.
fn make_durable(destination: &Path, published: &Path) -> std::result::Result<(), Fault> {
    match files::sync_directory(destination) {
        // Some network and synced filesystems cannot sync a directory.
        Err(error)
            if !matches!(
                error.kind(),
                ErrorKind::InvalidInput | ErrorKind::Unsupported
            ) =>
        {
            let _ = fs::remove_file(published);
            Err(at_destination(error))
        }
        _ => Ok(()),
    }
}

fn at_destination(error: io::Error) -> Fault {
    Fault::Destination(match error.kind() {
        ErrorKind::NotFound => CopyFailure::DestinationMissing,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            CopyFailure::PermissionDenied
        }
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => CopyFailure::DiskFull,
        _ => CopyFailure::Io,
    })
}

fn find(destination: &Path, copy: &CopyRecord) -> Found {
    let (Some(bytes), Some(sha256)) = (copy.bytes, copy.sha256.as_ref()) else {
        return Found::Unknown;
    };
    // A record must name a file of this folder and nothing outside it.
    if Path::new(&copy.file_name).file_name() != Some(OsStr::new(&copy.file_name)) {
        return Found::Unknown;
    }
    let path = destination.join(&copy.file_name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && metadata.len() == bytes => {}
        Ok(_) => return Found::MissingOrChanged,
        Err(error) if error.kind() == ErrorKind::NotFound => return Found::MissingOrChanged,
        Err(_) => return Found::Unknown,
    }
    match File::open(&path).and_then(|mut file| files::measure(&mut file)) {
        Ok((_, found)) if found == *sha256 => Found::Recorded,
        Ok(_) => Found::MissingOrChanged,
        Err(_) => Found::Unknown,
    }
}
