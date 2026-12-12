//! Which folders and identity files the owner may choose. Symbolic links and
//! `..` are resolved before comparing. Names are compared without case on
//! Windows and on case-insensitive volumes; Unicode normalization forms are
//! not unified.

use std::{
    fs::{self, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
};
use wl_application::PathPolicy;
use wl_backend_api::{PathRejection, Result};
use wl_domain::IdSource;

use crate::{RandomIdSource, owner_only};

/// Writes and removes a temporary file in a folder, and tells whether the
/// folder's volume ignores the case of names.
type Probe = fn(&Path) -> io::Result<bool>;

/// The [`PathPolicy`] of one profile.
pub struct FilesystemPathPolicy {
    profile_root: PathBuf,
    destinations: Vec<PathBuf>,
    pub(crate) probe: Probe,
}

impl FilesystemPathPolicy {
    /// `profile_root` must exist.
    pub fn new(profile_root: &Path) -> Result<Self> {
        Ok(Self {
            profile_root: fs::canonicalize(profile_root).map_err(owner_only::storage_error)?,
            destinations: Vec::new(),
            probe: probe_folder,
        })
    }

    /// The destinations already chosen, which [`PathPolicy::check_destination`]
    /// refuses as duplicates.
    pub fn with_destinations(mut self, destinations: &[PathBuf]) -> Self {
        self.destinations = destinations.iter().map(|path| resolved(path)).collect();
        self
    }

    fn probe_writable(&self, folder: &Path) -> std::result::Result<bool, PathRejection> {
        (self.probe)(folder).map_err(|_| PathRejection::NotWritable)
    }

    /// Nothing is written near a candidate before this check. A profile that
    /// cannot be probed is compared the stricter way.
    fn is_inside_profile(&self, path: &Path) -> bool {
        let folds_case = (self.probe)(&self.profile_root).unwrap_or(true);
        contains(&self.profile_root, path, folds_case)
    }

    fn contains_profile(&self, path: &Path) -> bool {
        let folds_case = (self.probe)(&self.profile_root).unwrap_or(true);
        contains(path, &self.profile_root, folds_case)
    }
}

impl PathPolicy for FilesystemPathPolicy {
    fn check_destination(&self, path: &Path) -> std::result::Result<PathBuf, PathRejection> {
        require_absolute(path)?;
        let folder = canonical_folder(path)?;
        if self.is_inside_profile(&folder) {
            return Err(PathRejection::InsideProfile);
        }
        if self.contains_profile(&folder) {
            return Err(PathRejection::ContainsProfile);
        }
        let folds_case = self.probe_writable(&folder)?;
        let is_same = |chosen: &PathBuf| {
            contains(chosen, &folder, folds_case) && contains(&folder, chosen, folds_case)
        };
        if self.destinations.iter().any(is_same) {
            return Err(PathRejection::Duplicate);
        }
        Ok(folder)
    }

    fn check_identity_location(
        &self,
        path: &Path,
        destinations: &[PathBuf],
    ) -> std::result::Result<PathBuf, PathRejection> {
        require_absolute(path)?;
        require_vacant(path)?;
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(PathRejection::Missing);
        };
        let folder = canonical_folder(parent)?;
        let location = folder.join(name);
        if self.is_inside_profile(&location) {
            return Err(PathRejection::InsideProfile);
        }
        let folds_case = self.probe_writable(&folder)?;
        if destinations
            .iter()
            .any(|chosen| contains(&resolved(chosen), &location, folds_case))
        {
            return Err(PathRejection::InsideDestination);
        }
        Ok(location)
    }
}

fn require_absolute(path: &Path) -> std::result::Result<(), PathRejection> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(PathRejection::NotAbsolute)
    }
}

/// Nothing may be there, not even a dangling link.
fn require_vacant(path: &Path) -> std::result::Result<(), PathRejection> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(PathRejection::AlreadyExists),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(rejection(&error)),
    }
}

fn canonical_folder(path: &Path) -> std::result::Result<PathBuf, PathRejection> {
    let metadata = fs::metadata(path).map_err(|error| folder_rejection(path, &error))?;
    if !metadata.is_dir() {
        return Err(PathRejection::NotADirectory);
    }
    fs::canonicalize(path).map_err(|error| rejection(&error))
}

/// Windows reports a path through a file as missing; every system must give the
/// same reason.
pub(crate) fn folder_rejection(path: &Path, error: &io::Error) -> PathRejection {
    let nearest = || path.ancestors().skip(1).find_map(|a| fs::metadata(a).ok());
    if error.kind() == io::ErrorKind::NotFound && nearest().is_some_and(|found| !found.is_dir()) {
        return PathRejection::NotADirectory;
    }
    rejection(error)
}

fn rejection(error: &io::Error) -> PathRejection {
    match error.kind() {
        io::ErrorKind::NotFound => PathRejection::Missing,
        io::ErrorKind::NotADirectory => PathRejection::NotADirectory,
        _ => PathRejection::NotWritable,
    }
}

/// A destination that is unplugged is compared as it was stored.
fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether `inner` is `outer` or lies below it.
fn contains(outer: &Path, inner: &Path, folds_case: bool) -> bool {
    if !folds_case {
        return inner.starts_with(outer);
    }
    let folded = |part: Component<'_>| part.as_os_str().to_string_lossy().to_lowercase();
    let mut inner = inner.components().map(folded);
    outer
        .components()
        .map(folded)
        .all(|part| inner.next() == Some(part))
}

fn probe_folder(folder: &Path) -> io::Result<bool> {
    let name = format!(".wordlegger-probe-{}.tmp", RandomIdSource.next_id());
    let probe = folder.join(&name);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)?;
    let folds_case =
        cfg!(windows) || fs::symlink_metadata(folder.join(name.to_ascii_uppercase())).is_ok();
    fs::remove_file(&probe)?;
    Ok(folds_case)
}
