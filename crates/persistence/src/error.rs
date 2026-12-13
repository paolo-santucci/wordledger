//! The internal cause of a storage failure. It keeps what is safe to show in
//! diagnostics, a kind and SQLite's extended code, and drops messages, paths
//! and SQL.

use rusqlite::ErrorCode;
use std::{fmt, io};
use wl_backend_api::BackendError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    Busy,
    DiskFull,
    PermissionDenied,
    Damaged,
    Unclassified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PersistenceError {
    kind: FailureKind,
    sqlite_extended_code: Option<i32>,
}

impl fmt::Display for PersistenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "kind={:?}", self.kind)?;
        match self.sqlite_extended_code {
            Some(code) => write!(formatter, " sqlite={code}"),
            None => Ok(()),
        }
    }
}

impl From<rusqlite::Error> for PersistenceError {
    fn from(error: rusqlite::Error) -> Self {
        let failure = error.sqlite_error();
        let kind = match failure.map(|failure| failure.code) {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => FailureKind::Busy,
            Some(ErrorCode::DiskFull) => FailureKind::DiskFull,
            Some(ErrorCode::PermissionDenied | ErrorCode::ReadOnly) => {
                FailureKind::PermissionDenied
            }
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => FailureKind::Damaged,
            _ => FailureKind::Unclassified,
        };
        Self {
            kind,
            sqlite_extended_code: failure.map(|failure| failure.extended_code),
        }
    }
}

impl From<io::Error> for PersistenceError {
    fn from(error: io::Error) -> Self {
        let kind = match error.kind() {
            io::ErrorKind::StorageFull => FailureKind::DiskFull,
            io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
            _ => FailureKind::Unclassified,
        };
        Self {
            kind,
            sqlite_extended_code: None,
        }
    }
}

impl From<PersistenceError> for BackendError {
    fn from(error: PersistenceError) -> Self {
        match error.kind {
            FailureKind::Busy => Self::Busy,
            FailureKind::DiskFull => Self::DiskFull,
            FailureKind::PermissionDenied => Self::PermissionDenied,
            FailureKind::Damaged => Self::DatasetDamaged,
            FailureKind::Unclassified => Self::Storage,
        }
    }
}

/// Maps an SQLite failure to the closed adapter error.
pub(crate) fn sql(error: rusqlite::Error) -> BackendError {
    PersistenceError::from(error).into()
}

/// Maps a filesystem failure to the closed adapter error.
pub(crate) fn io(error: io::Error) -> BackendError {
    PersistenceError::from(error).into()
}
