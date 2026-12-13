//! Databases in a staging directory: how they are opened, and the checks a
//! restored one passes before it can be activated. Its content is untrusted.

use rusqlite::{Connection, TransactionBehavior};
use std::{fs, io, path::Path};
use wl_application::{AuditEntry, AuditSeq, DatasetLocation, OLDEST_ARCHIVE_SCHEMA, SnapshotInfo};
use wl_backend_api::{ArchiveRejection, BackendError, Result};
use wl_domain::{DatasetSummary, RecordId};

use crate::{
    audit,
    connection::{self, Access},
    error::{self, sql},
    files,
    inspection::number,
    migrations::{
        APPLICATION_ID, ArchiveSchema, SUPPORTED_SCHEMA, archive_schema, expected_ledger, ledger,
        schema_fingerprint,
    },
    records,
    snapshot::{latest_audit_seq, require_sound},
};

/// Opens for reading through a read-write connection: only there does SQLite
/// report CHECK violations, and only its close removes the WAL sidecars.
pub(crate) fn open(path: &Path) -> Result<Connection> {
    let database = connection::open(path, Access::Write).map_err(sql)?;
    database
        .execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA cell_size_check=ON; PRAGMA query_only=ON;",
        )
        .map_err(sql)?;
    Ok(database)
}

/// Folds the WAL into the database file and closes it.
pub(crate) fn close(database: Connection) -> Result<()> {
    let blocked = number(&database, "PRAGMA wal_checkpoint(TRUNCATE)")?;
    database.close().map_err(|(_, cause)| sql(cause))?;
    if blocked != 0 {
        return Err(BackendError::Busy);
    }
    Ok(())
}

pub(crate) fn identity(staged: &DatasetLocation) -> Result<(RecordId, bool)> {
    let database = open(&staged.database())?;
    let (lineage, synthetic): (String, bool) = database
        .query_row(
            "SELECT lineage_id, synthetic FROM dataset_info WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(sql)?;
    close(database)?;
    let lineage =
        RecordId::parse(&lineage).map_err(|_| rejected(ArchiveRejection::IntegrityFailed))?;
    Ok((lineage, synthetic))
}

/// The digest of the database file alone, which must therefore be all there is:
/// a journal holding anything would change what SQLite reads.
pub(crate) fn digest(staged: &DatasetLocation) -> Result<String> {
    let altered = || rejected(ArchiveRejection::HashMismatch);
    let path = staged.database();
    for suffix in ["-wal", "-journal"] {
        let mut journal = path.clone().into_os_string();
        journal.push(suffix);
        match fs::symlink_metadata(&journal) {
            Ok(found) if found.len() > 0 => return Err(altered()),
            Err(cause) if cause.kind() != io::ErrorKind::NotFound => {
                return Err(error::io(cause));
            }
            _ => {}
        }
    }
    match fs::symlink_metadata(&path) {
        Ok(found) if found.is_file() => {}
        Err(cause) if cause.kind() != io::ErrorKind::NotFound => return Err(error::io(cause)),
        _ => return Err(altered()),
    }
    let (_, sha256) = files::transfer(&path, &mut io::sink()).map_err(error::io)?;
    Ok(sha256)
}

/// The only change ever made to a verified staged store.
pub(crate) fn append_audit(staged: &DatasetLocation, entry: &AuditEntry) -> Result<()> {
    let mut database = connection::open(&staged.database(), Access::Write).map_err(sql)?;
    database
        .execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cell_size_check=ON;")
        .map_err(sql)?;
    let transaction = database
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql)?;
    audit::append_audit(&transaction, entry)?;
    transaction.commit().map_err(sql)?;
    close(database)
}

pub(crate) fn verify(
    staged: &DatasetLocation,
    expected: &DatasetSummary,
    schema: u32,
) -> Result<SnapshotInfo> {
    let path = staged.database();
    let audit_seq = check(&path, expected, schema).map_err(rejection)?;
    let (_, sha256) = files::transfer(&path, &mut io::sink()).map_err(error::io)?;
    Ok(SnapshotInfo {
        schema_version: schema,
        sha256,
        audit_seq,
    })
}

/// The schema is compared before anything evaluates its expressions.
fn check(path: &Path, expected: &DatasetSummary, schema: u32) -> Result<Option<AuditSeq>> {
    let database = open(path)?;
    let pinned = require_supported(&database, schema)?;
    require_embedded_schema(&database, &pinned)?;
    require_sound(&database)?;
    if records::summary_at(&database, schema)? != *expected {
        return Err(rejected(ArchiveRejection::ReconciliationMismatch));
    }
    let audit_seq = latest_audit_seq(&database)?;
    close(database)?;
    Ok(audit_seq)
}

/// The database is of a supported version, and of the one asked for.
fn require_supported(database: &Connection, schema: u32) -> Result<ArchiveSchema> {
    if number(database, "PRAGMA application_id")? != APPLICATION_ID {
        return Err(rejected(ArchiveRejection::ForeignDataset));
    }
    let version = number(database, "PRAGMA user_version")?;
    if version > i64::from(SUPPORTED_SCHEMA) {
        return Err(rejected(ArchiveRejection::SchemaTooNew));
    }
    if version < i64::from(OLDEST_ARCHIVE_SCHEMA) {
        return Err(rejected(ArchiveRejection::UnsupportedFormatVersion));
    }
    archive_schema(schema)
        .filter(|_| version == i64::from(schema))
        .ok_or_else(|| rejected(ArchiveRejection::IntegrityFailed))
}

fn require_embedded_schema(database: &Connection, pinned: &ArchiveSchema) -> Result<()> {
    let embedded = connection::journal_mode(database)
        .map_err(sql)?
        .eq_ignore_ascii_case("wal")
        && schema_fingerprint(database)? == pinned.fingerprint
        && ledger(database)? == expected_ledger(pinned.chain);
    if !embedded {
        return Err(rejected(ArchiveRejection::IntegrityFailed));
    }
    Ok(())
}

fn rejected(reason: ArchiveRejection) -> BackendError {
    BackendError::ArchiveRejected(reason)
}

/// Whatever the content makes fail is a rejection of the archive; a condition of
/// this machine is reported as itself.
fn rejection(failure: BackendError) -> BackendError {
    match failure {
        BackendError::Busy
        | BackendError::DiskFull
        | BackendError::PermissionDenied
        | BackendError::ArchiveRejected(_) => failure,
        _ => rejected(ArchiveRejection::IntegrityFailed),
    }
}
