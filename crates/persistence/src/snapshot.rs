//! Consistent copies of a live database, taken only through the Backup API.

use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
};
use std::{
    fs::OpenOptions,
    io,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use wl_application::{AuditSeq, DatasetLocation, SnapshotInfo};
use wl_backend_api::{BackendError, Result};

use crate::{
    connection::{self, Access},
    error::{self, sql},
    files,
    inspection::{has_table, number, open_read_only},
};

const RETRY_PAUSE: Duration = Duration::from_millis(50);
const RETRY_LIMIT: Duration = Duration::from_secs(3);

pub(crate) fn snapshot(source: &DatasetLocation, target: &Path) -> Result<SnapshotInfo> {
    snapshot_into(source, target, |_| Ok(()))
}

/// Reopens the copy read-only and checks it before describing it.
pub(crate) fn verify(snapshot: &Path) -> Result<SnapshotInfo> {
    require_sound(&open_read_only(snapshot)?)?;
    let info = describe(snapshot)?;
    // An empty file is a valid, empty database.
    if info.schema_version == 0 {
        return Err(BackendError::DatasetDamaged);
    }
    Ok(info)
}

/// `prepare` adjusts the destination before the copy; tests inject faults there.
fn snapshot_into(
    source: &DatasetLocation,
    target: &Path,
    prepare: impl FnOnce(&Connection) -> Result<()>,
) -> Result<SnapshotInfo> {
    let from = open_read_only(&source.database())?;
    files::claim(target)?;
    copy(&from, target, prepare)
        .and_then(|()| describe(target))
        .inspect_err(|_| files::discard(target))
}

fn copy(
    from: &Connection,
    target: &Path,
    prepare: impl FnOnce(&Connection) -> Result<()>,
) -> Result<()> {
    let mut to =
        Connection::open_with_flags(target, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql)?;
    connection::configure(&to, Access::Write).map_err(sql)?;
    prepare(&to)?;
    copy_all_pages(&Backup::new(from, &mut to).map_err(sql)?)?;
    to.close().map_err(|(_, cause)| sql(cause))?;
    sync(target).map_err(error::io)
}

/// One step for the whole database, so that concurrent writers cannot restart
/// the copy; they keep writing to the WAL meanwhile.
fn copy_all_pages(backup: &Backup<'_, '_>) -> Result<()> {
    let deadline = Instant::now() + RETRY_LIMIT;
    while backup.step(-1).map_err(sql)? != StepResult::Done {
        if Instant::now() >= deadline {
            return Err(BackendError::Busy);
        }
        thread::sleep(RETRY_PAUSE);
    }
    Ok(())
}

fn sync(target: &Path) -> io::Result<()> {
    // Windows flushes only through a handle with write access.
    OpenOptions::new().write(true).open(target)?.sync_all()?;
    target.parent().map_or(Ok(()), files::sync_directory)
}

pub(crate) fn require_sound(database: &Connection) -> Result<()> {
    let integrity: String = database
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(sql)?;
    let dangling = database
        .prepare("PRAGMA foreign_key_check")
        .and_then(|mut statement| statement.exists([]))
        .map_err(sql)?;
    if integrity != "ok" || dangling {
        return Err(BackendError::DatasetDamaged);
    }
    Ok(())
}

fn describe(snapshot: &Path) -> Result<SnapshotInfo> {
    let (schema_version, audit_seq) = contents(snapshot)?;
    // Hashed after the connection is closed.
    let (_, sha256) = files::transfer(snapshot, &mut io::sink()).map_err(error::io)?;
    Ok(SnapshotInfo {
        schema_version,
        sha256,
        audit_seq,
    })
}

fn contents(snapshot: &Path) -> Result<(u32, Option<AuditSeq>)> {
    let database = open_read_only(snapshot)?;
    let version = number(&database, "PRAGMA user_version")?;
    let version = u32::try_from(version).map_err(|_| BackendError::DatasetDamaged)?;
    let latest = if has_table(&database, "audit_event")? {
        latest_audit_seq(&database)?
    } else {
        None
    };
    Ok((version, latest))
}

pub(crate) fn latest_audit_seq(database: &Connection) -> Result<Option<AuditSeq>> {
    let latest: Option<i64> = database
        .query_row("SELECT max(seq) FROM audit_event", [], |row| row.get(0))
        .map_err(sql)?;
    Ok(latest.map(AuditSeq))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_target_disk_leaves_no_partial_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let location = DatasetLocation::new(directory.path());
        Connection::open(location.database())
            .unwrap()
            .execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE t(a); INSERT INTO t VALUES (zeroblob(65536))",
            )
            .unwrap();
        let target = directory.path().join("snapshot.sqlite");

        let taken = snapshot_into(&location, &target, |to| {
            to.query_row("PRAGMA max_page_count=1", [], |_| Ok(()))
                .map_err(sql)
        });

        assert_eq!(taken, Err(BackendError::DiskFull));
        for suffix in ["", "-journal", "-wal", "-shm"] {
            assert!(
                !directory
                    .path()
                    .join(format!("snapshot.sqlite{suffix}"))
                    .exists()
            );
        }
    }
}
