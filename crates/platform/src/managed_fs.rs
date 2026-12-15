//! The Business root (AD-05). A path is resolved one component at a time and no
//! link below the root is followed; files are published by hard link, which fails
//! when the name is taken, so nothing is overwritten.

use std::{
    ffi::OsString,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use sha2::{Digest, Sha256};
use wl_application::files::{DesktopPort, FileStat, Filesystem, ListedEntry, ManagedFs, Placement};
use wl_backend_api::{
    BackendError, ConflictResolution, DesktopOutcome, Result, UnsafePathReason, UserChosenPath,
};
use wl_domain::{
    IdSource,
    files::{PathRefusal, RelPath, fold_key},
};

use crate::{RandomIdSource, owner_only::storage_error};

const TEMPORARY_PREFIX: &str = ".wordlegger-tmp-";
/// Windows accepts 32 767 units; the margin is AD-05's.
const MAX_PATH_UNITS: usize = 32_000;
const KEEP_BOTH_LIMIT: u32 = 10_000;

/// Opens Business roots and reads the files the user chose outside them.
pub struct PlatformFilesystem {
    desktop: Arc<dyn DesktopPort>,
}

impl PlatformFilesystem {
    /// `desktop` provides the trash of every root opened here.
    pub fn new(desktop: Arc<dyn DesktopPort>) -> Self {
        Self { desktop }
    }
}

impl Filesystem for PlatformFilesystem {
    type Root = ManagedRoot;

    /// The parent of `root` is resolved once, so a linked ancestor is allowed.
    /// `root` itself must not be a link, nor may anything below it.
    fn open_root(&self, root: &Path) -> Result<ManagedRoot> {
        if !root.is_absolute() || root.components().any(|c| c == Component::ParentDir) {
            return Err(BackendError::BusinessRootUnavailable);
        }
        let unavailable = |_| BackendError::BusinessRootUnavailable;
        let canonical = match (root.parent(), root.file_name()) {
            (Some(parent), Some(name)) => fs::canonicalize(parent).map_err(unavailable)?.join(name),
            _ => root.to_path_buf(),
        };
        let metadata = fs::symlink_metadata(&canonical).map_err(unavailable)?;
        refuse_link(&metadata)?;
        if !metadata.is_dir() {
            return Err(BackendError::BusinessRootUnavailable);
        }
        Ok(ManagedRoot {
            root: canonical,
            chosen: root.components().collect(),
            desktop: Arc::clone(&self.desktop),
        })
    }

    fn stat_external(&self, path: &Path) -> Result<Option<FileStat>> {
        Ok(found(fs::metadata(path))?.map(|metadata| file_stat(&metadata)))
    }

    fn read_external(&self, path: &Path) -> Result<Vec<u8>> {
        let metadata = found(fs::metadata(path))?.ok_or(BackendError::FileMissing)?;
        // Reading a pipe or a device might never end.
        if !metadata.is_file() {
            return Err(BackendError::InvalidValue);
        }
        fs::read(path).map_err(storage_error)
    }
}

/// One opened Business root.
pub struct ManagedRoot {
    /// Canonical above the root; every operation goes through it.
    root: PathBuf,
    /// As the user chose it, only to recognize absolute paths spelled that way.
    chosen: PathBuf,
    desktop: Arc<dyn DesktopPort>,
}

/// Where a managed path leads on disk, and what is there.
struct Target {
    path: PathBuf,
    metadata: Option<Metadata>,
}

impl ManagedRoot {
    /// Resolves `path` without changing anything, taking the on-disk spelling of
    /// the components that exist.
    fn locate(&self, path: &RelPath) -> Result<Target> {
        self.ensure_available()?;
        if units(&self.root) + 1 + path.as_str().encode_utf16().count() > MAX_PATH_UNITS {
            return Err(BackendError::PathTooLong);
        }
        let mut current = self.root.clone();
        let mut metadata: Option<Metadata> = None;
        let mut present = true;
        for component in path.components() {
            // Nothing exists below a file or below a missing entry.
            present &= metadata.as_ref().is_none_or(Metadata::is_dir);
            let existing = if present {
                existing_name(&current, component)?
            } else {
                None
            };
            metadata = None;
            match existing {
                Some(name) => {
                    current.push(name);
                    let entry = fs::symlink_metadata(&current).map_err(storage_error)?;
                    refuse_link(&entry)?;
                    metadata = Some(entry);
                }
                None => {
                    current.push(component);
                    present = false;
                }
            }
        }
        Ok(Target {
            path: current,
            metadata,
        })
    }

    fn locate_existing(&self, path: &RelPath) -> Result<(PathBuf, Metadata)> {
        let target = self.locate(path)?;
        match target.metadata {
            Some(metadata) => Ok((target.path, metadata)),
            None => Err(BackendError::FileMissing),
        }
    }

    fn ensure_available(&self) -> Result<()> {
        match fs::symlink_metadata(&self.root) {
            Ok(metadata) if metadata.is_dir() => Ok(()),
            _ => Err(BackendError::BusinessRootUnavailable),
        }
    }

    /// Publishes what `fill` writes at `path`, or beside it with `KeepBoth`.
    fn publish(
        &self,
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
        fill: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> Result<Placement> {
        let target = self.locate(path)?;
        let occupant = target.metadata;
        match (&occupant, on_conflict) {
            (Some(_), None) => return Ok(Placement::Conflict),
            (Some(_), Some(ConflictResolution::Skip)) => return Ok(Placement::Skipped),
            (Some(entry), Some(ConflictResolution::ReplaceMovingExistingToTrash))
                if !entry.is_file() =>
            {
                return Err(BackendError::InvalidValue);
            }
            _ => {}
        }
        if let Some(parent) = parent_of(path)? {
            self.ensure_dir(&parent)?;
        }
        let directory = self.locate(path)?.path;
        let directory = directory.parent().ok_or(BackendError::Storage)?;
        // Staged before anything is trashed, so that a full disk changes nothing.
        let staged = Staged::write(directory, fill)?;
        if on_conflict == Some(ConflictResolution::KeepBoth) {
            return self.link_beside(&staged, path);
        }
        let replacing = on_conflict == Some(ConflictResolution::ReplaceMovingExistingToTrash);
        if replacing && occupant.is_some() && self.trash(path)? != DesktopOutcome::Done {
            return Err(BackendError::PermanentDeleteNotConfirmed);
        }
        if staged.link(&self.locate(path)?.path)? {
            Ok(Placement::Placed(path.clone()))
        } else if on_conflict == Some(ConflictResolution::Skip) {
            Ok(Placement::Skipped)
        } else {
            Ok(Placement::Conflict)
        }
    }

    /// Links at `path` or at the first free `name (n)` next to it.
    fn link_beside(&self, staged: &Staged, path: &RelPath) -> Result<Placement> {
        for number in 1..=KEEP_BOTH_LIMIT {
            let candidate = numbered(path, number)?;
            let target = match self.locate(&candidate) {
                Ok(target) => target,
                // Taken by a name that differs only in case.
                Err(BackendError::PathCaseCollision) if number > 1 => continue,
                Err(error) => return Err(error),
            };
            if target.metadata.is_none() && staged.link(&target.path)? {
                return Ok(Placement::Placed(candidate));
            }
        }
        Ok(Placement::Conflict)
    }
}

impl ManagedFs for ManagedRoot {
    fn resolve(&self, path: &RelPath) -> Result<PathBuf> {
        Ok(self.locate(path)?.path)
    }

    fn relative(&self, absolute: &Path) -> Result<Option<RelPath>> {
        let Ok(rest) = absolute
            .strip_prefix(&self.root)
            .or_else(|_| absolute.strip_prefix(&self.chosen))
        else {
            return Ok(None);
        };
        let mut names = Vec::new();
        for component in rest.components() {
            let Component::Normal(name) = component else {
                return Err(BackendError::PathUnsafe(UnsafePathReason::Traversal));
            };
            names.push(
                name.to_str()
                    .ok_or(BackendError::PathUnsafe(UnsafePathReason::Character))?,
            );
        }
        if names.is_empty() {
            return Ok(None);
        }
        RelPath::parse(&names.join("/")).map(Some).map_err(refused)
    }

    fn ensure_dir(&self, path: &RelPath) -> Result<()> {
        // The whole path is checked before the first directory is created.
        self.locate(path)?;
        let mut prefix: Option<RelPath> = None;
        for component in path.components() {
            let component = RelPath::parse(component).map_err(refused)?;
            let next = prefix.map_or(component.clone(), |parent| parent.join(&component));
            let target = self.locate(&next)?;
            match target.metadata {
                Some(metadata) if metadata.is_dir() => {}
                Some(_) => return Err(BackendError::InvalidValue),
                None => match fs::create_dir(&target.path) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(storage_error(error));
                    }
                    _ => {}
                },
            }
            prefix = Some(next);
        }
        Ok(())
    }

    fn place(
        &self,
        bytes: &[u8],
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<Placement> {
        self.publish(path, on_conflict, |file| file.write_all(bytes))
    }

    fn move_in(
        &self,
        source: &UserChosenPath,
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<Placement> {
        let source = source.path();
        let metadata = found(fs::symlink_metadata(source))?.ok_or(BackendError::FileMissing)?;
        refuse_link(&metadata)?;
        if !metadata.is_file() {
            return Err(BackendError::InvalidValue);
        }
        if same_file(source, &self.locate(path)?.path) {
            return Ok(Placement::Placed(path.clone()));
        }
        let mut input = File::open(source).map_err(storage_error)?;
        let placement = self.publish(path, on_conflict, |file| {
            io::copy(&mut input, file).map(drop)
        })?;
        if let Placement::Placed(written) = &placement {
            let copy = self.locate(written)?.path;
            // The source goes only once the copy holds the same bytes.
            let removed = if sha256_of(source)? == sha256_of(&copy)? {
                fs::remove_file(source).map_err(storage_error)
            } else {
                Err(BackendError::Conflict)
            };
            if let Err(error) = removed {
                fs::remove_file(&copy).map_err(storage_error)?;
                return Err(error);
            }
        }
        Ok(placement)
    }

    fn stat(&self, path: &RelPath) -> Result<Option<FileStat>> {
        Ok(self.locate(path)?.metadata.as_ref().map(file_stat))
    }

    fn read(&self, path: &RelPath) -> Result<Vec<u8>> {
        let (path, metadata) = self.locate_existing(path)?;
        if !metadata.is_file() {
            return Err(BackendError::InvalidValue);
        }
        let mut bytes = Vec::new();
        open_no_follow(&path)?
            .read_to_end(&mut bytes)
            .map_err(storage_error)?;
        Ok(bytes)
    }

    fn hash(&self, path: &RelPath) -> Result<String> {
        let (path, metadata) = self.locate_existing(path)?;
        if !metadata.is_file() {
            return Err(BackendError::InvalidValue);
        }
        sha256_of(&path)
    }

    /// Links, and names no managed path can hold, are left out.
    fn list(&self, directory: Option<&RelPath>) -> Result<Vec<ListedEntry>> {
        let base = match directory {
            Some(directory) => self.locate_existing(directory)?.0,
            None => {
                self.ensure_available()?;
                self.root.clone()
            }
        };
        let mut listed = Vec::new();
        for entry in fs::read_dir(base).map_err(storage_error)? {
            let entry = entry.map_err(storage_error)?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|n| !n.starts_with(TEMPORARY_PREFIX)) else {
                continue;
            };
            let Ok(name) = RelPath::parse(name) else {
                continue;
            };
            let Some(metadata) = found(entry.metadata())? else {
                continue;
            };
            if is_link(&metadata) || !(metadata.is_file() || metadata.is_dir()) {
                continue;
            }
            listed.push(ListedEntry {
                path: directory.map_or(name.clone(), |parent| parent.join(&name)),
                stat: file_stat(&metadata),
            });
        }
        listed.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(listed)
    }

    fn rename_no_replace(&self, from: &RelPath, to: &RelPath) -> Result<()> {
        let (source, metadata) = self.locate_existing(from)?;
        let target = self.locate(to)?;
        if target.metadata.is_some() {
            return Err(BackendError::Conflict);
        }
        if metadata.is_dir() {
            // A directory cannot be linked: it is renamed once checked absent.
            fs::rename(&source, &target.path).map_err(storage_error)?;
        } else {
            match fs::hard_link(&source, &target.path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(BackendError::Conflict);
                }
                other => other.map_err(storage_error)?,
            }
            if let Err(error) = fs::remove_file(&source) {
                fs::remove_file(&target.path).map_err(storage_error)?;
                return Err(storage_error(error));
            }
        }
        sync_parent(&source)?;
        sync_parent(&target.path)
    }

    fn trash(&self, path: &RelPath) -> Result<DesktopOutcome> {
        let (path, _) = self.locate_existing(path)?;
        self.desktop.trash(&path)
    }

    /// A directory is removed only when empty.
    fn delete_permanently(&self, path: &RelPath) -> Result<()> {
        let (path, metadata) = self.locate_existing(path)?;
        let removed = if metadata.is_dir() {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        };
        removed.map_err(storage_error)
    }

    fn remove_created(&self, path: &RelPath, sha256: &str) -> Result<bool> {
        let target = self.locate(path)?;
        let is_file = target.metadata.is_some_and(|metadata| metadata.is_file());
        if !is_file || sha256_of(&target.path)? != sha256 {
            return Ok(false);
        }
        fs::remove_file(target.path).map_err(storage_error)?;
        Ok(true)
    }
}

/// A synced temporary file in the target's directory, removed when dropped.
struct Staged {
    path: PathBuf,
}

impl Staged {
    fn write(directory: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> Result<Self> {
        let name = format!("{TEMPORARY_PREFIX}{}", RandomIdSource.next_id());
        let path = directory.join(name);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(storage_error)?;
        // Owns the file from here, so that every failure removes it.
        let staged = Self { path };
        fill(&mut file)
            .and_then(|()| file.sync_all())
            .map_err(storage_error)?;
        Ok(staged)
    }

    /// `false`, leaving it untouched, when `target` already exists.
    fn link(&self, target: &Path) -> Result<bool> {
        match fs::hard_link(&self.path, target) {
            Ok(()) => sync_parent(target).map(|()| true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(storage_error(error)),
        }
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        // Best effort: a leftover is never listed nor read.
        let _ = fs::remove_file(&self.path);
    }
}

/// The on-disk name in `directory` that `component` stands for. A name that
/// differs only in normalization is the same entry; one that differs in case, or
/// two candidates, is a collision.
fn existing_name(directory: &Path, component: &str) -> Result<Option<OsString>> {
    let key = fold_key(component);
    let mut matches = Vec::new();
    for entry in fs::read_dir(directory).map_err(storage_error)? {
        let name = entry.map_err(storage_error)?.file_name();
        if name.to_str().is_some_and(|text| fold_key(text) == key) {
            matches.push(name);
        }
    }
    let Some(name) = matches.pop() else {
        return Ok(None);
    };
    let same = matches.is_empty()
        && name
            .to_str()
            .and_then(|text| RelPath::parse(text).ok())
            .is_some_and(|parsed| parsed.as_str() == component);
    if same {
        Ok(Some(name))
    } else {
        Err(BackendError::PathCaseCollision)
    }
}

fn parent_of(path: &RelPath) -> Result<Option<RelPath>> {
    path.as_str()
        .rsplit_once('/')
        .map(|(parent, _)| RelPath::parse(parent).map_err(refused))
        .transpose()
}

/// `path` itself for 1, then `stem (n).extension` beside it.
fn numbered(path: &RelPath, number: u32) -> Result<RelPath> {
    if number == 1 {
        return Ok(path.clone());
    }
    let text = path.as_str();
    let start = text.rfind('/').map_or(0, |slash| slash + 1);
    let end = match text[start..].rfind('.') {
        Some(dot) if dot > 0 => start + dot,
        _ => text.len(),
    };
    let (stem, extension) = text.split_at(end);
    RelPath::parse(&format!("{stem} ({number}){extension}")).map_err(refused)
}

fn refused(refusal: PathRefusal) -> BackendError {
    BackendError::PathUnsafe(match refusal {
        PathRefusal::ReservedName => UnsafePathReason::Reserved,
        PathRefusal::Character(_) => UnsafePathReason::Character,
        PathRefusal::TrailingDot | PathRefusal::TrailingSpace => UnsafePathReason::Trailing,
        PathRefusal::Empty | PathRefusal::TooLong => UnsafePathReason::Length,
        PathRefusal::CurrentDir
        | PathRefusal::ParentDir
        | PathRefusal::Absolute
        | PathRefusal::Drive => UnsafePathReason::Traversal,
    })
}

fn units(path: &Path) -> usize {
    path.to_string_lossy().encode_utf16().count()
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions and every other reparse point, not only symbolic links.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

fn refuse_link(metadata: &Metadata) -> Result<()> {
    if is_link(metadata) {
        Err(BackendError::PathLinkEscape)
    } else {
        Ok(())
    }
}

/// `None` when nothing is there.
fn found(metadata: io::Result<Metadata>) -> Result<Option<Metadata>> {
    match metadata {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(storage_error(error)),
    }
}

fn file_stat(metadata: &Metadata) -> FileStat {
    let mtime_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_nanos()).ok())
        .unwrap_or(0);
    FileStat {
        is_dir: metadata.is_dir(),
        len: metadata.len(),
        mtime_ns,
    }
}

fn same_file(first: &Path, second: &Path) -> bool {
    matches!(
        (fs::canonicalize(first), fs::canonicalize(second)),
        (Ok(first), Ok(second)) if first == second
    )
}

/// Opens a file that was checked not to be a link, and on Linux still refuses one
/// that has become a link since.
fn open_no_follow(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    options.open(path).map_err(storage_error)
}

fn sha256_of(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(storage_error)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(storage_error)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Makes the directory entry durable. Other systems than Unix have no directory
/// handle to flush.
fn sync_parent(path: &Path) -> Result<()> {
    if cfg!(unix)
        && let Some(parent) = path.parent()
    {
        File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(storage_error)?;
    }
    Ok(())
}
