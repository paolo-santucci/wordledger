//! The three path columns of a folder or an entry.

use std::path::{Path, PathBuf};

use rusqlite::Row;
use wl_application::files::StoredLocation;
use wl_backend_api::{BackendError, FileMode, Result};
use wl_domain::files::RelPath;

use crate::repo::row::{column, optional};

/// `mode`, `rel_path`, `fold_key` and `external_path`.
pub(super) struct Columns<'a> {
    pub mode: &'static str,
    pub rel_path: Option<&'a str>,
    pub fold_key: Option<String>,
    pub external_path: Option<&'a str>,
}

pub(super) fn mode_word(mode: FileMode) -> &'static str {
    match mode {
        FileMode::Managed => "managed",
        FileMode::Linked => "linked",
    }
}

/// A linked path must be absolute and UTF-8 to be stored.
pub(super) fn columns(location: &StoredLocation) -> Result<Columns<'_>> {
    let mode = mode_word(location.mode());
    Ok(match location {
        StoredLocation::Managed(path) => Columns {
            mode,
            rel_path: Some(path.as_str()),
            fold_key: Some(path.fold_key()),
            external_path: None,
        },
        StoredLocation::Linked(path) => Columns {
            mode,
            rel_path: None,
            fold_key: None,
            external_path: Some(absolute_text(path)?),
        },
    })
}

fn absolute_text(path: &Path) -> Result<&str> {
    path.to_str()
        .filter(|_| path.is_absolute())
        .ok_or(BackendError::InvalidValue)
}

/// The location in the columns `mode`, `rel_path` and `external_path`.
pub(super) fn read_location(
    row: &Row<'_>,
    mode: usize,
    rel_path: usize,
    external_path: usize,
) -> Result<StoredLocation> {
    let managed = optional(row, rel_path, RelPath::parse)?;
    let linked: Option<String> = column(row, external_path)?;
    match (column::<String>(row, mode)?.as_str(), managed, linked) {
        ("managed", Some(path), None) => Ok(StoredLocation::Managed(path)),
        ("linked", None, Some(path)) => Ok(StoredLocation::Linked(PathBuf::from(path))),
        _ => Err(BackendError::DatasetDamaged),
    }
}
