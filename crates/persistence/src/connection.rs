//! Every connection to the business database is opened here, so none misses its
//! per-connection settings.

use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

const BUSY_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy)]
pub(crate) enum Access {
    ReadOnly,
    Write,
}

/// Opens an existing database; it never creates one.
pub(crate) fn open(path: &Path, access: Access) -> rusqlite::Result<Connection> {
    let flags = match access {
        Access::ReadOnly => OpenFlags::SQLITE_OPEN_READ_ONLY,
        Access::Write => OpenFlags::SQLITE_OPEN_READ_WRITE,
    };
    let connection = Connection::open_with_flags(path, flags)?;
    configure(&connection, access)?;
    Ok(connection)
}

pub(crate) fn configure(connection: &Connection, access: Access) -> rusqlite::Result<()> {
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.execute_batch("PRAGMA foreign_keys=ON;")?;
    if matches!(access, Access::Write) {
        connection.execute_batch("PRAGMA synchronous=FULL;")?;
    }
    Ok(())
}

pub(crate) fn journal_mode(connection: &Connection) -> rusqlite::Result<String> {
    connection.query_row("PRAGMA journal_mode", [], |row| row.get(0))
}

/// Moves the database to WAL, waiting out other initializers for up to the busy
/// timeout. Returns false when SQLite keeps another journal mode.
pub(crate) fn enable_wal(connection: &Connection) -> rusqlite::Result<bool> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        connection.busy_timeout(remaining)?;
        match connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0)) {
            Err(error)
                if matches!(
                    error.sqlite_error_code(),
                    Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
                ) && Instant::now() < deadline =>
            {
                // SQLite can skip its busy handler when concurrent initializers
                // try to upgrade their journal locks. Retry the whole statement.
                thread::sleep(Duration::from_millis(10).min(remaining));
            }
            outcome => {
                let mode = outcome?;
                connection.busy_timeout(BUSY_TIMEOUT)?;
                return Ok(mode.eq_ignore_ascii_case("wal"));
            }
        }
    }
}
