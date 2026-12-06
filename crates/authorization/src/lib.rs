use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::{path::Path, time::Duration};
use wl_backend_api::{BackendError, Result};
use wl_domain::{AccessMode, Capability, ExternalInterface};

fn mode(conn: &Connection, interface: ExternalInterface) -> Result<AccessMode> {
    let v: String = conn.query_row("SELECT mode FROM policy WHERE interface=?1",
        [interface.as_str()], |row| row.get(0)).map_err(|_| BackendError::AccessDenied)?;
    AccessMode::parse(&v).ok_or(BackendError::AccessDenied)
}
fn validate(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::AccessDenied)?;
    let journal: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(|_| BackendError::AccessDenied)?;
    if version != 1 || journal.to_lowercase() != "delete" {
        return Err(BackendError::AccessDenied);
    }
    Ok(())
}
pub fn initialize(path: &Path) -> Result<()> {
    if path.exists() {
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|_| BackendError::Storage)?;
        return validate(&c);
    }
    let mut c = Connection::open(path).map_err(|_| BackendError::Storage)?;
    c.busy_timeout(Duration::from_secs(3)).map_err(|_| BackendError::Storage)?;
    c.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;")
        .map_err(|_| BackendError::Storage)?;
    let t = c.transaction_with_behavior(TransactionBehavior::Exclusive)
        .map_err(|_| BackendError::Storage)?;
    t.execute_batch("CREATE TABLE IF NOT EXISTS policy(interface TEXT PRIMARY KEY CHECK(interface IN ('cli','mcp')), mode TEXT NOT NULL CHECK(mode IN ('disabled','read_only','read_write')), revision INTEGER NOT NULL DEFAULT 0) STRICT;
        CREATE TABLE IF NOT EXISTS policy_history(id INTEGER PRIMARY KEY, interface TEXT NOT NULL, previous_mode TEXT NOT NULL, new_mode TEXT NOT NULL, changed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP) STRICT;
        INSERT OR IGNORE INTO policy(interface,mode) VALUES ('cli','disabled'),('mcp','disabled');
        PRAGMA user_version=1;").map_err(|_| BackendError::Storage)?;
    t.commit().map_err(|_| BackendError::Storage)
}
/// Read transaction remains alive until the bounded operation completes.
/// Missing or unrecognized policy fails closed; no external initialization.
pub fn guarded<T>(path: &Path, interface: ExternalInterface, capability: Capability,
    action: impl FnOnce(AccessMode) -> Result<T>) -> Result<T> {
    let mut c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| BackendError::AccessDenied)?;
    c.busy_timeout(Duration::from_secs(3)).map_err(|_| BackendError::AccessDenied)?;
    let tx = c.transaction().map_err(|_| BackendError::AccessDenied)?;
    validate(&tx)?;
    let effective = mode(&tx, interface)?;
    if !capability.permitted(effective) { return Err(BackendError::AccessDenied); }
    let result = action(effective);
    // Drop rolls back the read transaction; the business operation is already complete.
    drop(tx);
    result
}
pub fn read_policy(path: &Path, interface: ExternalInterface) -> Result<AccessMode> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| BackendError::AccessDenied)?;
    validate(&c)?;
    mode(&c, interface)
}
/// Composition root for the GUI only. Application-level boundary, not OS isolation.
pub fn set_policy(path: &Path, interface: ExternalInterface, desired: AccessMode,
    expected: AccessMode, confirmed: bool) -> Result<()> {
    let mut c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|_| BackendError::Storage)?;
    c.busy_timeout(Duration::from_secs(3)).map_err(|_| BackendError::Storage)?;
    c.execute_batch("PRAGMA synchronous=FULL").map_err(|_| BackendError::Storage)?;
    let t = c.transaction_with_behavior(TransactionBehavior::Exclusive)
        .map_err(|_| BackendError::Storage)?;
    validate(&t)?;
    let previous = mode(&t, interface)?;
    if previous != expected { return Err(BackendError::Conflict); }
    if desired.rank() > previous.rank() && !confirmed { return Err(BackendError::AccessDenied); }
    if desired != previous {
        t.execute("UPDATE policy SET mode=?1, revision=revision+1 WHERE interface=?2",
            params![desired.as_str(), interface.as_str()]).map_err(|_| BackendError::Storage)?;
        t.execute("INSERT INTO policy_history(interface,previous_mode,new_mode) VALUES (?1,?2,?3)",
            params![interface.as_str(),previous.as_str(),desired.as_str()]).map_err(|_| BackendError::Storage)?;
    }
    t.commit().map_err(|_| BackendError::Storage)
}
