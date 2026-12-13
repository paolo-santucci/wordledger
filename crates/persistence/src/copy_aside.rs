//! Byte copies of a damaged store, the one permitted file copy of a database.
//! The caller holds the dataset lock exclusively: reading a database that this
//! process has open would drop its locks.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use wl_application::{DatasetLocation, InspectDepth};
use wl_backend_api::{BackendError, CopyAsideReport, Result};

use crate::{
    error, files,
    inspection::{REGISTRY_FILE, is_instance, registry_damaged},
};

/// Written last: a directory holds a completed copy only when it has one.
const MANIFEST: &str = "copy.json";
const PARTIAL_MANIFEST: &str = "copy.json.partial";
const CONTENT: &str = "files";
const SHARED_MEMORY: &str = "-shm";
const WRITE_AHEAD_LOG: &str = "-wal";

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    source: String,
    files: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    /// Relative to the source directory, with `/` separators.
    name: String,
    #[serde(flatten)]
    content: Content,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Content {
    Copied { bytes: u64, sha256: String },
    Missing,
}

/// A file to copy, or the name of an expected one that is absent.
struct Item {
    name: String,
    path: Option<PathBuf>,
}

pub(crate) fn copy_aside(source: &DatasetLocation, target: &Path) -> Result<CopyAsideReport> {
    let manifest = target.join(MANIFEST);
    if manifest.try_exists().map_err(error::io)? {
        return Err(BackendError::InvalidValue);
    }
    let mut entries = Vec::new();
    let mut directories = BTreeSet::from([target.to_path_buf()]);
    let (mut copied, mut bytes) = (0, 0);
    for item in items(source)? {
        let content = match item.path {
            None => Content::Missing,
            Some(path) => {
                let copy = target.join(&item.name);
                let directory = copy.parent().unwrap_or(target).to_path_buf();
                files::create_directory(&directory).map_err(error::io)?;
                directories.insert(directory);
                let (length, sha256) = duplicate(&path, &copy)?;
                copied += 1;
                bytes += length;
                Content::Copied {
                    bytes: length,
                    sha256,
                }
            }
        };
        entries.push(Entry {
            name: item.name,
            content,
        });
    }
    for directory in &directories {
        files::sync_directory(directory).map_err(error::io)?;
    }
    publish(
        target,
        &Manifest {
            source: identity(source),
            files: entries,
        },
    )?;
    Ok(CopyAsideReport {
        location_display: target.display().to_string(),
        files: copied,
        bytes,
    })
}

/// True when some completed copy under `quarantine` is intact and still matches
/// the files of `source`.
pub(crate) fn copied_aside(source: &DatasetLocation, quarantine: &Path) -> Result<bool> {
    let copies = match fs::read_dir(quarantine) {
        Ok(copies) => copies,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(cause) => return Err(error::io(cause)),
    };
    let current = current(source)?;
    for copy in copies {
        let directory = copy.map_err(error::io)?.path();
        if recorded(&directory).is_some_and(|recorded| {
            recorded.source == current.source
                && lasting(&recorded) == lasting(&current)
                && is_intact(&directory, &recorded)
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn identity(source: &DatasetLocation) -> String {
    source.directory().display().to_string()
}

/// With an untrusted registry it is the registry that is set aside; otherwise the
/// database, its sidecars and its content files.
fn items(source: &DatasetLocation) -> Result<Vec<Item>> {
    let registry = !is_instance(source) && registry_damaged(source, InspectDepth::Startup)?;
    let database = if registry {
        source.directory().join(REGISTRY_FILE)
    } else {
        source.database()
    };
    let mut items = Vec::new();
    for suffix in ["", WRITE_AHEAD_LOG, SHARED_MEMORY] {
        let mut path = database.clone().into_os_string();
        path.push(suffix);
        let path = PathBuf::from(path);
        let name = relative_name(source.directory(), &path)?;
        let path = kind(&path)?.map(|_| path);
        items.push(Item { name, path });
    }
    if !registry {
        let content = source.directory().join(CONTENT);
        match kind(&content)? {
            Some(Kind::Directory) => walk(source.directory(), &content, &mut items)?,
            Some(Kind::File) => return Err(BackendError::Storage),
            None => items.push(Item {
                name: CONTENT.to_owned(),
                path: None,
            }),
        }
    }
    Ok(items)
}

#[derive(Clone, Copy)]
enum Kind {
    File,
    Directory,
}

/// Links are refused, never followed: a copy holds only what is in the store.
fn kind(path: &Path) -> Result<Option<Kind>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(Kind::File)),
        Ok(metadata) if metadata.is_dir() => Ok(Some(Kind::Directory)),
        Ok(_) => Err(BackendError::Storage),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(cause) => Err(error::io(cause)),
    }
}

fn walk(root: &Path, directory: &Path, items: &mut Vec<Item>) -> Result<()> {
    let mut paths = fs::read_dir(directory)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<io::Result<Vec<_>>>()
        })
        .map_err(error::io)?;
    paths.sort_unstable();
    for path in paths {
        match kind(&path)? {
            Some(Kind::Directory) => walk(root, &path, items)?,
            Some(Kind::File) => items.push(Item {
                name: relative_name(root, &path)?,
                path: Some(path),
            }),
            None => {}
        }
    }
    Ok(())
}

fn relative_name(root: &Path, path: &Path) -> Result<String> {
    let parts: Option<Vec<&str>> = path
        .strip_prefix(root)
        .ok()
        .and_then(|relative| relative.iter().map(|part| part.to_str()).collect());
    parts
        .map(|parts| parts.join("/"))
        .ok_or(BackendError::Storage)
}

/// Copies one file to a new owner-only file and makes it durable.
fn duplicate(from: &Path, to: &Path) -> Result<(u64, String)> {
    let mut copy = files::claim(to)?;
    let copied = files::transfer(from, &mut copy).map_err(error::io)?;
    copy.sync_all().map_err(error::io)?;
    Ok(copied)
}

fn publish(target: &Path, manifest: &Manifest) -> Result<()> {
    let text = serde_json::to_vec_pretty(manifest).map_err(|_| BackendError::Storage)?;
    let partial = target.join(PARTIAL_MANIFEST);
    let mut file = files::claim(&partial)?;
    file.write_all(&text).map_err(error::io)?;
    file.sync_all().map_err(error::io)?;
    fs::rename(&partial, target.join(MANIFEST)).map_err(error::io)?;
    files::sync_directory(target).map_err(error::io)
}

/// What a copy of `source` would list now.
fn current(source: &DatasetLocation) -> Result<Manifest> {
    let entries = items(source)?.into_iter().map(|item| {
        let content = match item.path {
            None => Content::Missing,
            Some(path) => {
                let (bytes, sha256) = files::transfer(&path, &mut io::sink()).map_err(error::io)?;
                Content::Copied { bytes, sha256 }
            }
        };
        Ok(Entry {
            name: item.name,
            content,
        })
    });
    Ok(Manifest {
        source: identity(source),
        files: entries.collect::<Result<_>>()?,
    })
}

/// `None` for a directory without a readable manifest.
fn recorded(directory: &Path) -> Option<Manifest> {
    let text = fs::read(directory.join(MANIFEST)).ok()?;
    serde_json::from_slice(&text).ok()
}

/// The entries that carry data. Readers rewrite the shared-memory index, and
/// may leave an empty log behind, without changing the store.
fn lasting(manifest: &Manifest) -> Vec<&Entry> {
    manifest
        .files
        .iter()
        .filter(|entry| !entry.name.ends_with(SHARED_MEMORY))
        .filter(|entry| {
            !entry.name.ends_with(WRITE_AHEAD_LOG)
                || matches!(entry.content, Content::Copied { bytes: 1.., .. })
        })
        .collect()
}

fn is_intact(directory: &Path, manifest: &Manifest) -> bool {
    manifest.files.iter().all(|entry| match &entry.content {
        Content::Missing => true,
        Content::Copied { bytes, sha256 } => {
            files::transfer(&directory.join(&entry.name), &mut io::sink())
                .is_ok_and(|found| found == (*bytes, sha256.clone()))
        }
    })
}
