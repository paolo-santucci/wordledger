use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::{path::Path, time::Duration};
use wl_backend_api::{BackendError, Result};
use wl_domain::{DemoRecord, checked_increment};

fn open(path: &Path, read_only: bool) -> Result<Connection> {
    let flags = if read_only { OpenFlags::SQLITE_OPEN_READ_ONLY }
        else { OpenFlags::SQLITE_OPEN_READ_WRITE };
    let c = Connection::open_with_flags(path, flags).map_err(|_| BackendError::Storage)?;
    c.busy_timeout(Duration::from_secs(3)).map_err(|_| BackendError::Storage)?;
    let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|_| BackendError::Storage)?;
    if version != 1 { return Err(BackendError::Storage); }
    if !read_only {
        c.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;").map_err(|_| BackendError::Storage)?;
    }
    Ok(c)
}
pub fn initialize(path: &Path) -> Result<()> {
    if path.exists() { return open(path, false).map(|_| ()); }
    let c = Connection::open(path).map_err(|_| BackendError::Storage)?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
        BEGIN IMMEDIATE;
        CREATE TABLE IF NOT EXISTS demo(id INTEGER PRIMARY KEY CHECK(id=1), value INTEGER NOT NULL, revision INTEGER NOT NULL) STRICT;
        INSERT OR IGNORE INTO demo VALUES (1,0,0);
        PRAGMA user_version=1; COMMIT;").map_err(|_| BackendError::Storage)
}
fn read(c: &Connection) -> Result<DemoRecord> {
    c.query_row("SELECT value,revision FROM demo WHERE id=1", [], |r| Ok(DemoRecord {
        value: r.get(0)?, revision: r.get(1)?,
    })).map_err(|_| BackendError::Storage)
}
pub fn read_demo(path: &Path) -> Result<DemoRecord> { read(&open(path, true)?) }
pub fn increment(path: &Path, expected_revision: i64) -> Result<DemoRecord> {
    let mut c = open(path, false)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|_| BackendError::Storage)?;
    let previous = read(&tx)?;
    if previous.revision != expected_revision { return Err(BackendError::Conflict); }
    let value = checked_increment(previous.value).ok_or(BackendError::InvalidValue)?;
    let revision = checked_increment(previous.revision).ok_or(BackendError::InvalidValue)?;
    tx.execute("UPDATE demo SET value=?1,revision=?2 WHERE id=1", [value,revision])
        .map_err(|_| BackendError::Storage)?;
    tx.commit().map_err(|_| BackendError::Storage)?;
    Ok(DemoRecord { value, revision })
}
