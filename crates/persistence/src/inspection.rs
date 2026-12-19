//! Classifies a store without creating or modifying a business file.

use rusqlite::{Connection, ErrorCode};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
use wl_application::{DatasetLocation, InspectDepth, OLDEST_ARCHIVE_SCHEMA};
use wl_backend_api::{AccessProblem, BackendError, DamageReason, DatasetState, Result};
use wl_domain::RecordId;

use crate::{
    connection::{self, Access},
    error::{self, sql},
    migrations::{
        APPLICATION_ID, ArchiveSchema, CHAIN, REGISTRY_APPLICATION_ID, REGISTRY_FIRST_VERSION,
        REGISTRY_VERSION, SUPPORTED_SCHEMA, archive_schema, expected_ledger, ledger,
        schema_fingerprint,
    },
};

pub(crate) const REGISTRY_FILE: &str = "profile.sqlite";
const DATASETS: &str = "datasets";
/// Length of the SQLite database header; nothing shorter is a database.
const HEADER_BYTES: u64 = 100;
/// The only schema older than the ledger and application id.
const UNMARKED_VERSION: i64 = 1;

/// Every failure to look at the store is itself a state.
pub(crate) fn inspect(location: &DatasetLocation, depth: InspectDepth) -> DatasetState {
    classify(location, depth).unwrap_or_else(failure_state)
}

/// The registry comes first: without a trusted one no store can be judged.
fn classify(location: &DatasetLocation, depth: InspectDepth) -> Result<DatasetState> {
    if registry_damaged(location, depth)? {
        return Ok(DatasetState::Damaged(DamageReason::RegistryDamaged));
    }
    classify_store(location, depth)
}

/// Instances live in `<root>/datasets/<id>`; any other directory is the profile
/// root, where a version-1 store lives.
pub(crate) fn is_instance(location: &DatasetLocation) -> bool {
    let directory = location.directory();
    let named_by_id = directory
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| RecordId::parse(name).is_ok());
    let parent = directory.parent().and_then(Path::file_name);
    named_by_id && parent.is_some_and(|name| name == DATASETS)
}

fn profile_root(location: &DatasetLocation) -> PathBuf {
    let directory = location.directory();
    let root = if is_instance(location) {
        directory.ancestors().nth(2)
    } else {
        None
    };
    root.unwrap_or(directory).to_path_buf()
}

pub(crate) fn registry_damaged(location: &DatasetLocation, depth: InspectDepth) -> Result<bool> {
    let root = profile_root(location);
    let registry = root.join(REGISTRY_FILE);
    match file_length(&registry)? {
        // Datasets are only ever created after their registry.
        None => holds_entries(&root.join(DATASETS)),
        Some(length) if length < HEADER_BYTES => Ok(true),
        Some(_) => match registry_healthy(&registry, depth) {
            Err(BackendError::DatasetDamaged) => Ok(true),
            healthy => healthy.map(|healthy| !healthy),
        },
    }
}

fn registry_healthy(path: &Path, depth: InspectDepth) -> Result<bool> {
    let registry = open_read_only(path)?;
    Ok(
        number(&registry, "PRAGMA application_id")? == REGISTRY_APPLICATION_ID
            && (REGISTRY_FIRST_VERSION..=REGISTRY_VERSION)
                .contains(&number(&registry, "PRAGMA user_version")?)
            && (depth == InspectDepth::Ordinary || quick_check_passes(&registry)?),
    )
}

fn classify_store(location: &DatasetLocation, depth: InspectDepth) -> Result<DatasetState> {
    let database = location.database();
    let damaged = |reason| Ok(DatasetState::Damaged(reason));
    match file_length(&database)? {
        None if is_instance(location) => return damaged(DamageReason::Missing),
        None => return Ok(DatasetState::NotInitialized),
        Some(0) => return damaged(DamageReason::Truncated),
        Some(length) if length < HEADER_BYTES => return damaged(DamageReason::NotSqlite),
        Some(_) => {}
    }
    let store = open_read_only(&database)?;
    let application_id = match store.query_row("PRAGMA application_id", [], |row| row.get(0)) {
        Err(cause) if cause.sqlite_error_code() == Some(ErrorCode::NotADatabase) => {
            return damaged(DamageReason::NotSqlite);
        }
        found => found.map_err(sql)?,
    };
    let version = number(&store, "PRAGMA user_version")?;
    if !is_ours(&store, application_id, version)? {
        return Ok(DatasetState::Foreign);
    }
    if !connection::journal_mode(&store)
        .map_err(sql)?
        .eq_ignore_ascii_case("wal")
    {
        return damaged(DamageReason::NotWal);
    }
    let Ok(found) = u32::try_from(version) else {
        return Ok(DatasetState::Foreign);
    };
    if found > SUPPORTED_SCHEMA {
        return Ok(DatasetState::TooNew { found });
    }
    // An older store that can be archived is judged by its own version first.
    if found >= OLDEST_ARCHIVE_SCHEMA
        && let Some(reason) = schema_damage(&store, found, depth)?
    {
        return damaged(reason);
    }
    if found < SUPPORTED_SCHEMA {
        return Ok(DatasetState::UpgradeRequired {
            found,
            legacy_layout: !is_instance(location),
        });
    }
    Ok(DatasetState::Ready { schema: found })
}

fn schema_damage(
    store: &Connection,
    found: u32,
    depth: InspectDepth,
) -> Result<Option<DamageReason>> {
    let Some(pinned) = archive_schema(found) else {
        return Ok(Some(DamageReason::ChecksumMismatch));
    };
    if !ledger_matches(store, &pinned)? {
        return Ok(Some(DamageReason::ChecksumMismatch));
    }
    if depth == InspectDepth::Startup && !intact(store, &pinned)? {
        return Ok(Some(DamageReason::IntegrityFailed));
    }
    Ok(None)
}

/// Either marked as ours, or exactly the unmarked version-1 store.
fn is_ours(store: &Connection, application_id: i64, version: i64) -> Result<bool> {
    if application_id == APPLICATION_ID {
        return Ok(true);
    }
    if application_id != 0 || version != UNMARKED_VERSION {
        return Ok(false);
    }
    let reference = Connection::open_in_memory().map_err(sql)?;
    reference.execute_batch(CHAIN[0].sql).map_err(sql)?;
    Ok(schema_fingerprint(store)? == schema_fingerprint(&reference)?)
}

fn ledger_matches(store: &Connection, pinned: &ArchiveSchema) -> Result<bool> {
    Ok(has_table(store, "schema_migration")? && ledger(store)? == expected_ledger(pinned.chain))
}

fn intact(store: &Connection, pinned: &ArchiveSchema) -> Result<bool> {
    Ok(quick_check_passes(store)? && schema_fingerprint(store)? == pinned.fingerprint)
}

fn quick_check_passes(database: &Connection) -> Result<bool> {
    let first: String = database
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(sql)?;
    Ok(first == "ok")
}

pub(crate) fn number(database: &Connection, query: &str) -> Result<i64> {
    database.query_row(query, [], |row| row.get(0)).map_err(sql)
}

pub(crate) fn has_table(database: &Connection, name: &str) -> Result<bool> {
    database
        .prepare("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1")
        .and_then(|mut statement| statement.exists([name]))
        .map_err(sql)
}

/// SQLite does not say why it cannot open a file, so the system is asked. It is
/// not asked otherwise: closing any other handle on a database drops the POSIX
/// locks this process holds on it.
pub(crate) fn open_read_only(path: &Path) -> Result<Connection> {
    connection::open(path, Access::ReadOnly).map_err(|cause| match File::open(path) {
        Err(reason) => error::io(reason),
        Ok(_) => sql(cause),
    })
}

/// `None` when there is no such file.
fn file_length(path: &Path) -> Result<Option<u64>> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata.len())),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(cause) => Err(error::io(cause)),
    }
}

fn holds_entries(directory: &Path) -> Result<bool> {
    match fs::read_dir(directory) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(cause) => Err(error::io(cause)),
    }
}

fn failure_state(failure: BackendError) -> DatasetState {
    let problem = match failure {
        BackendError::DatasetDamaged => {
            return DatasetState::Damaged(DamageReason::IntegrityFailed);
        }
        BackendError::PermissionDenied => AccessProblem::PermissionDenied,
        BackendError::DiskFull => AccessProblem::DiskFull,
        BackendError::Busy => AccessProblem::Busy,
        _ => AccessProblem::Io,
    };
    DatasetState::Inaccessible(problem)
}
