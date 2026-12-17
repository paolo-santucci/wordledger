use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior, params};
use std::{path::Path, time::Duration};
use wl_backend_api::{BackendError, Exposure, PolicyRecord, Result};
use wl_domain::{AccessMode, ExternalInterface, UtcTimestamp};

/// Bounded wait for a concurrent SQLite lock. Keeps every authorization path
/// fail-closed under contention instead of blocking indefinitely.
const BUSY_TIMEOUT: Duration = Duration::from_secs(3);
/// Schema version stored in `PRAGMA user_version`. A newer/unknown version is
/// treated as incompatible and denied rather than silently migrated.
const SCHEMA_VERSION: i64 = 1;

/// A policy write that lost to a lock is `Busy`; nothing was changed.
fn write_failure(error: rusqlite::Error) -> BackendError {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy) => BackendError::Busy,
        _ => BackendError::Storage,
    }
}

/// A failed read of the store always denies. Lock contention is reported as
/// `Busy` so that a caller can retry instead of treating it as a revocation.
fn read_failure(error: rusqlite::Error) -> BackendError {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy) => BackendError::Busy,
        _ => BackendError::AccessDenied,
    }
}

fn policy(conn: &Connection, interface: ExternalInterface) -> Result<PolicyRecord> {
    let (mode, revision): (String, i64) = conn
        .query_row(
            "SELECT mode, revision FROM policy WHERE interface=?1",
            [interface.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(read_failure)?;
    if revision < 0 {
        return Err(BackendError::AccessDenied);
    }
    let mode = AccessMode::parse(&mode).ok_or(BackendError::AccessDenied)?;
    Ok(PolicyRecord {
        interface,
        mode,
        revision,
    })
}

/// Lightweight fail-closed validation shared by every entry point. It is cheap
/// (two indexed counts plus a prepared statement) and runs per operation.
///
/// The authorization store must stay in rollback-journal (`DELETE`) mode: the
/// operation guard below relies on a SHARED read lock that blocks the GUI's
/// `BEGIN EXCLUSIVE` policy write until in-flight operations finish. WAL would
/// let a revocation commit while an operation denied by the new mode is still
/// able to commit. A partially populated or inconsistently-typed store is
/// denied rather than treated as "one usable interface".
fn validate(conn: &Connection) -> Result<()> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(read_failure)?;
    let journal: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(read_failure)?;
    if version != SCHEMA_VERSION || !journal.eq_ignore_ascii_case("delete") {
        return Err(BackendError::AccessDenied);
    }
    // Both expected relations must be real tables (not views) so a later
    // transition insert cannot silently land in an unusable relation.
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type='table' AND name IN ('policy','policy_history')",
            [],
            |r| r.get(0),
        )
        .map_err(read_failure)?;
    if tables != 2 {
        return Err(BackendError::AccessDenied);
    }
    // Exactly the two required rows, both with a recognized mode and a
    // nonnegative revision. Extra/garbage rows make the store inconsistent.
    let (total, valid): (i64, i64) = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM policy),
                    (SELECT COUNT(*) FROM policy
                     WHERE interface IN ('cli','mcp')
                       AND mode IN ('disabled','read_only','read_write')
                       AND revision >= 0)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(read_failure)?;
    if total != 2 || valid != 2 {
        return Err(BackendError::AccessDenied);
    }
    // Expected history schema: preparing resolves the table and columns without
    // scanning rows, so a missing/mismatched history table fails closed.
    conn.prepare(
        "SELECT id, interface, previous_mode, new_mode, changed_at FROM policy_history LIMIT 1",
    )
    .map_err(read_failure)?;
    Ok(())
}

/// Exclusive locking mode keeps the read free of side effects when a store was
/// switched to WAL: SQLite would otherwise create `-wal` and `-shm` files, and
/// with it the open fails instead. A rollback-journal reader still takes only a
/// SHARED lock.
fn open_read_only(path: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| BackendError::AccessDenied)?;
    c.busy_timeout(BUSY_TIMEOUT)
        .map_err(|_| BackendError::AccessDenied)?;
    c.execute_batch("PRAGMA locking_mode=EXCLUSIVE")
        .map_err(read_failure)?;
    Ok(c)
}

/// A store being created may hold no grant: rows that survived in an
/// unversioned store are never adopted, and dropping the transaction leaves the
/// file as it was.
fn require_all_disabled(conn: &Connection) -> Result<()> {
    let granted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM policy WHERE mode IS NOT 'disabled'",
            [],
            |r| r.get(0),
        )
        .map_err(read_failure)?;
    if granted != 0 {
        return Err(BackendError::AccessDenied);
    }
    Ok(())
}

/// Create a fresh policy store, or validate an existing one. Existing stores are
/// never silently repaired, converted or recreated; unknown versions fail closed.
///
/// First-run races are safe: the version is re-read under `BEGIN EXCLUSIVE`, so a
/// second initializer only validates a store the first one already committed. A
/// non-`DELETE` journal is rejected before any transaction, never converted.
pub fn initialize(path: &Path) -> Result<()> {
    let mut c = Connection::open(path).map_err(|_| BackendError::Storage)?;
    c.busy_timeout(BUSY_TIMEOUT)
        .map_err(|_| BackendError::Storage)?;
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::AccessDenied)?;
    let journal: String = c
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(|_| BackendError::AccessDenied)?;
    if version != 0 {
        // Existing store: validate in place; do not write version or journal mode.
        return validate(&c);
    }
    // New or incomplete store. A fresh SQLite database defaults to DELETE; never
    // convert an unexpected journal mode.
    if !journal.eq_ignore_ascii_case("delete") {
        return Err(BackendError::AccessDenied);
    }
    c.execute_batch("PRAGMA synchronous=FULL")
        .map_err(|_| BackendError::Storage)?;
    let t = c
        .transaction_with_behavior(TransactionBehavior::Exclusive)
        .map_err(|_| BackendError::Storage)?;
    let version: i64 = t
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::AccessDenied)?;
    if version == 0 {
        t.execute_batch("CREATE TABLE IF NOT EXISTS policy(interface TEXT PRIMARY KEY CHECK(interface IN ('cli','mcp')), mode TEXT NOT NULL CHECK(mode IN ('disabled','read_only','read_write')), revision INTEGER NOT NULL DEFAULT 0) STRICT;
            CREATE TABLE IF NOT EXISTS policy_history(id INTEGER PRIMARY KEY, interface TEXT NOT NULL, previous_mode TEXT NOT NULL, new_mode TEXT NOT NULL, changed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP) STRICT;
            INSERT OR IGNORE INTO policy(interface,mode) VALUES ('cli','disabled'),('mcp','disabled');
            PRAGMA user_version=1;").map_err(|_| BackendError::Storage)?;
        require_all_disabled(&t)?;
    }
    validate(&t)?;
    t.commit().map_err(|_| BackendError::Storage)
}

/// Read-only pre-check for an external caller, run before anything touches the
/// profile (AD-12). It creates no file or directory and keeps no lock once it
/// returns. It does not authorize the operation: [`guarded`] still decides.
///
/// # Errors
///
/// `Busy` while a policy write holds the store; `AccessDenied` for a missing,
/// unrecognized or insufficient policy.
pub fn precheck(path: &Path, interface: ExternalInterface, exposure: Exposure) -> Result<()> {
    let mut c = open_read_only(path)?;
    let tx = c.transaction().map_err(read_failure)?;
    validate(&tx)?;
    if !exposure.permits(policy(&tx, interface)?.mode) {
        return Err(BackendError::AccessDenied);
    }
    Ok(())
}

/// Hold a rollback-journal SHARED read lock on the policy store for the lifetime
/// of `action`. The lock is released when the read transaction drops (including
/// on error and process crash), so a GUI policy write cannot commit until the
/// operation and its business effects are finished. `action` must stay bounded
/// and must not wait on user confirmation, slow external I/O or unbounded output.
/// Missing, unreadable or unrecognized policy fails closed; nothing is created.
/// A store locked by a policy write gives `Busy` and `action` does not run.
pub fn guarded<T>(
    path: &Path,
    interface: ExternalInterface,
    exposure: Exposure,
    action: impl FnOnce(PolicyRecord) -> Result<T>,
) -> Result<T> {
    let mut c = open_read_only(path)?;
    let tx = c.transaction().map_err(read_failure)?;
    validate(&tx)?;
    let current = policy(&tx, interface)?;
    if !exposure.permits(current.mode) {
        return Err(BackendError::AccessDenied);
    }
    let result = action(current);
    // Drop rolls back the read transaction; the business operation is already complete.
    drop(tx);
    result
}

/// GUI display path. Read-only, bounded and fail-closed; never creates the store.
pub fn read_policy(path: &Path, interface: ExternalInterface) -> Result<PolicyRecord> {
    let c = open_read_only(path)?;
    validate(&c)?;
    policy(&c, interface)
}

/// The revision of `interface`'s policy. It rises on every committed mode change,
/// so a mode switched off and on again never returns to an earlier revision.
/// Read-only and fail-closed like [`read_policy`].
pub fn policy_revision(path: &Path, interface: ExternalInterface) -> Result<i64> {
    read_policy(path, interface).map(|record| record.revision)
}

/// Composition root for the GUI only. Application-level boundary, not OS isolation.
///
/// Optimistic concurrency: `expected_revision` is the revision the caller last
/// observed. A mismatch is rejected with `REVISION_CONFLICT`, preventing a stale
/// caller from overwriting a newer decision after an ABA mode change. A no-op
/// change (same mode) succeeds without bumping the revision only when the caller
/// is current.
///
/// `changed_at` comes from the caller's clock and stamps the history row.
pub fn set_policy(
    path: &Path,
    interface: ExternalInterface,
    desired: AccessMode,
    expected_revision: i64,
    confirmed: bool,
    changed_at: UtcTimestamp,
) -> Result<PolicyRecord> {
    let mut c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|_| BackendError::Storage)?;
    c.busy_timeout(BUSY_TIMEOUT).map_err(write_failure)?;
    c.execute_batch("PRAGMA synchronous=FULL")
        .map_err(write_failure)?;
    let t = c
        .transaction_with_behavior(TransactionBehavior::Exclusive)
        .map_err(write_failure)?;
    validate(&t)?;
    let current = policy(&t, interface)?;
    if current.revision != expected_revision {
        return Err(BackendError::Conflict);
    }
    if desired.rank() > current.mode.rank() && !confirmed {
        return Err(BackendError::AccessDenied);
    }
    if desired == current.mode {
        t.commit().map_err(write_failure)?;
        return Ok(current);
    }
    let revision = current
        .revision
        .checked_add(1)
        .ok_or(BackendError::InvalidValue)?;
    t.execute(
        "UPDATE policy SET mode=?1, revision=?2 WHERE interface=?3",
        params![desired.as_str(), revision, interface.as_str()],
    )
    .map_err(write_failure)?;
    t.execute(
        "INSERT INTO policy_history(interface,previous_mode,new_mode,changed_at)
            VALUES (?1,?2,?3,?4)",
        params![
            interface.as_str(),
            current.mode.as_str(),
            desired.as_str(),
            changed_at.to_rfc3339()
        ],
    )
    .map_err(write_failure)?;
    t.commit().map_err(write_failure)?;
    Ok(PolicyRecord {
        interface,
        mode: desired,
        revision,
    })
}

#[cfg(test)]
mod hardening_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn permission_matrix() {
        for mode in [
            AccessMode::Disabled,
            AccessMode::ReadOnly,
            AccessMode::ReadWrite,
        ] {
            assert!(!Exposure::Hidden.permits(mode));
            assert_eq!(Exposure::Read.permits(mode), mode != AccessMode::Disabled);
            assert_eq!(Exposure::Write.permits(mode), mode == AccessMode::ReadWrite);
            assert_eq!(
                Exposure::Confirm.permits(mode),
                mode == AccessMode::ReadWrite
            );
        }
    }

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempStore(PathBuf);
    impl Drop for TempStore {
        fn drop(&mut self) {
            let base = self.0.display().to_string();
            for suffix in ["", "-journal", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{base}{suffix}"));
            }
        }
    }
    fn temp_store() -> TempStore {
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wl-auth-{}-{}-{}.sqlite",
            std::process::id(),
            nanos,
            unique
        ));
        let _ = std::fs::remove_file(&path);
        TempStore(path)
    }

    fn changed_at() -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339("2001-02-03T04:05:06.007Z").unwrap()
    }

    fn history(path: &Path) -> Vec<String> {
        let connection = Connection::open(path).unwrap();
        let mut statement = connection
            .prepare("SELECT changed_at FROM policy_history ORDER BY id")
            .unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.map(|row| row.unwrap()).collect()
    }

    #[test]
    fn fr_prop_02_policy_revision() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        let mcp = ExternalInterface::Mcp;
        let mut revision = policy_revision(&store.0, mcp).unwrap();
        for mode in [AccessMode::ReadOnly, AccessMode::ReadWrite] {
            revision = set_policy(&store.0, mcp, mode, revision, true, changed_at())
                .unwrap()
                .revision;
        }
        assert_eq!(policy_revision(&store.0, mcp).unwrap(), 2);
        // Off, then on again: the revision moves on and never returns to 2.
        for mode in [AccessMode::Disabled, AccessMode::ReadWrite] {
            revision = set_policy(&store.0, mcp, mode, revision, true, changed_at())
                .unwrap()
                .revision;
            assert_ne!(revision, 2);
        }
        assert_eq!(policy_revision(&store.0, mcp).unwrap(), 4);
        // An unreadable store fails closed.
        tamper(&store.0, "DROP TABLE policy");
        assert_eq!(
            policy_revision(&store.0, mcp),
            Err(BackendError::AccessDenied)
        );
    }

    #[test]
    fn history_is_stamped_with_the_supplied_time_and_skips_refusals() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        let change = |mode, revision, confirmed| {
            set_policy(
                &store.0,
                ExternalInterface::Cli,
                mode,
                revision,
                confirmed,
                changed_at(),
            )
        };

        assert!(change(AccessMode::ReadOnly, 0, false).is_err());
        change(AccessMode::ReadOnly, 0, true).unwrap();

        assert_eq!(history(&store.0), ["2001-02-03T04:05:06.007Z"]);
    }

    fn tamper(path: &Path, sql: &str) {
        Connection::open(path).unwrap().execute_batch(sql).unwrap();
    }

    /// EC-10: an operation that holds the policy past one wait is contention,
    /// which the caller may retry, never a storage fault.
    #[test]
    fn a_change_that_cannot_get_the_lock_is_busy_and_changes_nothing() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        let granted = set_policy(
            &store.0,
            ExternalInterface::Cli,
            AccessMode::ReadOnly,
            0,
            true,
            changed_at(),
        )
        .unwrap();

        let refused = guarded(&store.0, ExternalInterface::Cli, Exposure::Read, |_| {
            set_policy(
                &store.0,
                ExternalInterface::Cli,
                AccessMode::Disabled,
                granted.revision,
                false,
                changed_at(),
            )
        });

        assert_eq!(refused, Err(BackendError::Busy));
        let kept = read_policy(&store.0, ExternalInterface::Cli).unwrap();
        assert_eq!(kept.revision, granted.revision);
    }

    #[test]
    fn negative_revision_is_denied() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        tamper(
            &store.0,
            "UPDATE policy SET revision=-1 WHERE interface='cli'",
        );
        assert!(matches!(
            read_policy(&store.0, ExternalInterface::Cli),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            guarded(&store.0, ExternalInterface::Cli, Exposure::Read, |_| Ok(())),
            Err(BackendError::AccessDenied)
        ));
    }

    #[test]
    fn missing_required_row_is_denied_for_the_other_interface() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        tamper(&store.0, "DELETE FROM policy WHERE interface='mcp'");
        // `cli` still has a syntactically valid row, but the store is incomplete.
        assert!(matches!(
            read_policy(&store.0, ExternalInterface::Cli),
            Err(BackendError::AccessDenied)
        ));
    }

    #[test]
    fn extra_policy_row_is_denied() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        tamper(
            &store.0,
            "DROP TABLE policy;
             CREATE TABLE policy(interface TEXT PRIMARY KEY, mode TEXT NOT NULL, revision INTEGER NOT NULL);
             INSERT INTO policy VALUES ('cli','disabled',0),('mcp','disabled',0),('gui','read_write',0);",
        );
        assert!(matches!(
            read_policy(&store.0, ExternalInterface::Cli),
            Err(BackendError::AccessDenied)
        ));
    }

    #[test]
    fn missing_or_mismatched_history_schema_is_denied() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        tamper(&store.0, "DROP TABLE policy_history");
        assert!(matches!(
            read_policy(&store.0, ExternalInterface::Cli),
            Err(BackendError::AccessDenied)
        ));

        let store = temp_store();
        initialize(&store.0).unwrap();
        tamper(
            &store.0,
            "DROP TABLE policy_history; CREATE TABLE policy_history(id INTEGER PRIMARY KEY);",
        );
        assert!(matches!(
            read_policy(&store.0, ExternalInterface::Cli),
            Err(BackendError::AccessDenied)
        ));
    }

    /// Regression for a bug-hunter finding: a live grant with a missing history
    /// table previously kept reads and writes authorized while every restrictive
    /// update failed at the audit insert, so revocation was impossible. The store
    /// must now fail closed for all capabilities, and re-initializing an existing
    /// v1 schema must preserve data instead of recreating the missing table.
    #[test]
    fn missing_history_denies_existing_grants_without_repair() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        let created = read_policy(&store.0, ExternalInterface::Cli).unwrap();
        let granted = set_policy(
            &store.0,
            ExternalInterface::Cli,
            AccessMode::ReadWrite,
            created.revision,
            true,
            changed_at(),
        )
        .unwrap();
        assert_eq!(granted.mode, AccessMode::ReadWrite);

        // Synthetic malformed fixture: policy row is intact but audit history is gone.
        tamper(&store.0, "DROP TABLE policy_history");

        assert!(matches!(
            read_policy(&store.0, ExternalInterface::Cli),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            guarded(&store.0, ExternalInterface::Cli, Exposure::Read, |_| Ok(())),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            guarded(
                &store.0,
                ExternalInterface::Cli,
                Exposure::Write,
                |_| Ok(())
            ),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            set_policy(
                &store.0,
                ExternalInterface::Cli,
                AccessMode::Disabled,
                granted.revision,
                false,
                changed_at()
            ),
            Err(BackendError::AccessDenied)
        ));

        // Re-initializing an existing v1 store must not recreate the table or
        // rewrite the surviving grant; it fails closed.
        assert!(matches!(
            initialize(&store.0),
            Err(BackendError::AccessDenied)
        ));
        let c = Connection::open(&store.0).unwrap();
        let history_exists: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='policy_history'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            history_exists, 0,
            "initialize must not recreate missing history"
        );
        let (mode, revision): (String, i64) = c
            .query_row(
                "SELECT mode, revision FROM policy WHERE interface='cli'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(mode, "read_write");
        assert_eq!(revision, granted.revision);
    }

    #[test]
    fn reinitializing_preserves_mode_and_revision() {
        let store = temp_store();
        initialize(&store.0).unwrap();
        let created = read_policy(&store.0, ExternalInterface::Cli).unwrap();
        let enabled = set_policy(
            &store.0,
            ExternalInterface::Cli,
            AccessMode::ReadOnly,
            created.revision,
            true,
            changed_at(),
        )
        .unwrap();
        initialize(&store.0).unwrap();
        let after = read_policy(&store.0, ExternalInterface::Cli).unwrap();
        assert_eq!(after.mode, AccessMode::ReadOnly);
        assert_eq!(after.revision, enabled.revision);
    }

    #[test]
    fn existing_wal_store_is_denied_without_conversion() {
        let store = temp_store();
        let c = Connection::open(&store.0).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE policy(interface TEXT PRIMARY KEY, mode TEXT NOT NULL, revision INTEGER NOT NULL);
             CREATE TABLE policy_history(id INTEGER PRIMARY KEY, interface TEXT NOT NULL, previous_mode TEXT NOT NULL, new_mode TEXT NOT NULL, changed_at TEXT NOT NULL);
             INSERT INTO policy VALUES ('cli','disabled',0),('mcp','disabled',0);
             PRAGMA user_version=1;",
        )
        .unwrap();
        drop(c);
        assert!(matches!(
            initialize(&store.0),
            Err(BackendError::AccessDenied)
        ));
        let c = Connection::open(&store.0).unwrap();
        let journal: String = c
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            journal.to_ascii_lowercase(),
            "wal",
            "must not convert an existing store"
        );
    }

    #[test]
    fn concurrent_initialization_is_idempotent() {
        let store = temp_store();
        let path = store.0.clone();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| initialize(&path));
            let second = scope.spawn(|| initialize(&path));
            first.join().unwrap().unwrap();
            second.join().unwrap().unwrap();
        });
        let created = read_policy(&store.0, ExternalInterface::Cli).unwrap();
        assert_eq!(created.mode, AccessMode::Disabled);
        assert_eq!(created.revision, 0);
    }
}
