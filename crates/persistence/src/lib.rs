use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};
use wl_backend_api::{BackendError, Result};
use wl_domain::{DemoRecord, checked_increment};

const BUSY_TIMEOUT: Duration = Duration::from_secs(3);
const SCHEMA_VERSION: i64 = 1;

fn journal_mode(c: &Connection) -> Result<String> {
    c.query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(|_| BackendError::Storage)
}

/// The business database is a WAL database. A read-only open must still be able
/// to observe the WAL; a `DELETE`/`OFF` store or an unreadable WAL/SHM fails
/// closed instead of silently proceeding on a different durability model.
fn require_wal(c: &Connection) -> Result<()> {
    if journal_mode(c)?.eq_ignore_ascii_case("wal") {
        Ok(())
    } else {
        Err(BackendError::Storage)
    }
}

fn enable_wal(c: &Connection) -> Result<()> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        c.busy_timeout(remaining)
            .map_err(|_| BackendError::Storage)?;
        match c.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0)) {
            Ok(mode) if mode.eq_ignore_ascii_case("wal") => {
                return c
                    .busy_timeout(BUSY_TIMEOUT)
                    .map_err(|_| BackendError::Storage);
            }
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
            _ => return Err(BackendError::Storage),
        }
    }
}

fn open(path: &Path, read_only: bool) -> Result<Connection> {
    let flags = if read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let c = Connection::open_with_flags(path, flags).map_err(|_| BackendError::Storage)?;
    c.busy_timeout(BUSY_TIMEOUT)
        .map_err(|_| BackendError::Storage)?;
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::Storage)?;
    if version != SCHEMA_VERSION {
        return Err(BackendError::Storage);
    }
    if !read_only {
        c.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")
            .map_err(|_| BackendError::Storage)?;
    }
    require_wal(&c)?;
    Ok(c)
}

/// Initialize a new business store, or validate an existing one.
///
/// First-run races are safe: a second initializer re-reads `user_version` under
/// `BEGIN IMMEDIATE` and only validates the store the first one committed, so a
/// version, row or permission is never reset. An existing store is never
/// converted from another journal mode; only a genuinely new file moves to WAL.
pub fn initialize(path: &Path) -> Result<()> {
    let mut c = Connection::open(path).map_err(|_| BackendError::Storage)?;
    c.busy_timeout(BUSY_TIMEOUT)
        .map_err(|_| BackendError::Storage)?;
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::Storage)?;
    if version != 0 {
        // Existing store: validate in place; never rewrite version or journal mode.
        return open(path, false).map(|_| ());
    }
    let mode = journal_mode(&c)?;
    if !mode.eq_ignore_ascii_case("delete") && !mode.eq_ignore_ascii_case("wal") {
        return Err(BackendError::Storage);
    }
    enable_wal(&c)?;
    c.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")
        .map_err(|_| BackendError::Storage)?;
    require_wal(&c)?;
    let t = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| BackendError::Storage)?;
    let version: i64 = t
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::Storage)?;
    if version == 0 {
        t.execute_batch("CREATE TABLE IF NOT EXISTS demo(id INTEGER PRIMARY KEY CHECK(id=1), value INTEGER NOT NULL, revision INTEGER NOT NULL) STRICT;
            INSERT OR IGNORE INTO demo VALUES (1,0,0);
            PRAGMA user_version=1;").map_err(|_| BackendError::Storage)?;
    }
    t.commit().map_err(|_| BackendError::Storage)?;
    open(path, false).map(|_| ())
}

fn read(c: &Connection) -> Result<DemoRecord> {
    c.query_row("SELECT value,revision FROM demo WHERE id=1", [], |r| {
        Ok(DemoRecord {
            value: r.get(0)?,
            revision: r.get(1)?,
        })
    })
    .map_err(|_| BackendError::Storage)
}
pub fn read_demo(path: &Path) -> Result<DemoRecord> {
    read(&open(path, true)?)
}
pub fn increment(path: &Path, expected_revision: i64) -> Result<DemoRecord> {
    let mut c = open(path, false)?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| BackendError::Storage)?;
    let previous = read(&tx)?;
    if previous.revision != expected_revision {
        return Err(BackendError::Conflict);
    }
    let value = checked_increment(previous.value).ok_or(BackendError::InvalidValue)?;
    let revision = checked_increment(previous.revision).ok_or(BackendError::InvalidValue)?;
    tx.execute(
        "UPDATE demo SET value=?1,revision=?2 WHERE id=1",
        [value, revision],
    )
    .map_err(|_| BackendError::Storage)?;
    tx.commit().map_err(|_| BackendError::Storage)?;
    Ok(DemoRecord { value, revision })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDb(PathBuf);
    impl Drop for TempDb {
        fn drop(&mut self) {
            let base = self.0.display().to_string();
            for suffix in ["", "-journal", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{base}{suffix}"));
            }
        }
    }
    fn temp_db() -> TempDb {
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wl-demo-{}-{}-{}.sqlite",
            std::process::id(),
            nanos,
            unique
        ));
        let _ = std::fs::remove_file(&path);
        TempDb(path)
    }

    #[test]
    fn concurrent_initialization_keeps_the_first_store() {
        let db = temp_db();
        let path = db.0.clone();
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let initialize_together = || {
                start.wait();
                initialize(&path)
            };
            let first = scope.spawn(initialize_together);
            let second = scope.spawn(initialize_together);
            first.join().unwrap().unwrap();
            second.join().unwrap().unwrap();
        });
        assert_eq!(
            read_demo(&db.0).unwrap(),
            DemoRecord {
                value: 0,
                revision: 0
            }
        );
        increment(&db.0, 0).unwrap();
        // Re-initializing must not reset the committed value or revision.
        initialize(&db.0).unwrap();
        assert_eq!(
            read_demo(&db.0).unwrap(),
            DemoRecord {
                value: 1,
                revision: 1
            }
        );
    }

    #[test]
    fn non_wal_store_is_refused() {
        let db = temp_db();
        let c = Connection::open(&db.0).unwrap();
        c.execute_batch(
            "CREATE TABLE demo(id INTEGER PRIMARY KEY CHECK(id=1), value INTEGER NOT NULL, revision INTEGER NOT NULL) STRICT;
             INSERT INTO demo VALUES (1,0,0);
             PRAGMA user_version=1;",
        )
        .unwrap();
        drop(c);
        assert!(matches!(read_demo(&db.0), Err(BackendError::Storage)));
        assert!(matches!(initialize(&db.0), Err(BackendError::Storage)));
    }
}
