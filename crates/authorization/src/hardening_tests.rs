//! AD-12 and OQ-36 regressions: no side effect before authorization, busy is
//! reported as busy, and an unversioned store is never stamped over a grant.
use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "wl-auth-hardening-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("access.sqlite")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tamper(path: &Path, sql: &str) {
    Connection::open(path).unwrap().execute_batch(sql).unwrap();
}

fn grant(path: &Path, mode: AccessMode) {
    initialize(path).unwrap();
    tamper(
        path,
        &format!(
            "UPDATE policy SET mode='{}' WHERE interface='cli'",
            mode.as_str()
        ),
    );
}

#[test]
fn locked_store_is_busy_and_the_action_does_not_run() {
    let dir = TempDir::new();
    grant(&dir.store(), AccessMode::ReadWrite);
    let writer = Connection::open(dir.store()).unwrap();
    writer.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let mut ran = false;

    let outcome = guarded(
        &dir.store(),
        ExternalInterface::Cli,
        Capability::Read,
        |_| {
            ran = true;
            Ok(())
        },
    );

    assert_eq!(outcome, Err(BackendError::Busy));
    assert!(!ran);
}

#[test]
fn unversioned_store_with_permissive_rows_is_denied_and_not_rewritten() {
    let dir = TempDir::new();
    tamper(
        &dir.store(),
        "CREATE TABLE policy(interface TEXT PRIMARY KEY, mode TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 0);
         INSERT INTO policy VALUES ('cli','read_write',0),('mcp','read_write',0);",
    );
    let before = std::fs::read(dir.store()).unwrap();

    let outcome = initialize(&dir.store());

    assert_eq!(outcome, Err(BackendError::AccessDenied));
    assert_eq!(std::fs::read(dir.store()).unwrap(), before);
}

/// Every entry below `root` with its permissions, size and modification time.
fn listing(root: &Path) -> Vec<String> {
    let metadata = std::fs::symlink_metadata(root).unwrap();
    let mut entries = vec![format!(
        "{} {:?} {} {:?}",
        root.display(),
        metadata.permissions(),
        metadata.len(),
        metadata.modified().unwrap()
    )];
    if metadata.is_dir() {
        for child in std::fs::read_dir(root).unwrap() {
            entries.extend(listing(&child.unwrap().path()));
        }
    }
    entries.sort();
    entries
}

fn assert_denied_without_side_effects(dir: &TempDir, path: &Path) {
    let before = listing(&dir.0);

    let outcome = precheck(path, ExternalInterface::Cli, Exposure::Read);

    assert_eq!(outcome, Err(BackendError::AccessDenied));
    assert_eq!(listing(&dir.0), before);
}

#[test]
fn precheck_of_a_missing_store_creates_nothing() {
    let dir = TempDir::new();

    assert_denied_without_side_effects(&dir, &dir.store());
    assert_denied_without_side_effects(&dir, &dir.0.join("absent").join("access.sqlite"));
}

#[test]
fn precheck_of_a_disabled_policy_changes_nothing() {
    let dir = TempDir::new();
    initialize(&dir.store()).unwrap();

    assert_denied_without_side_effects(&dir, &dir.store());
}

#[test]
fn precheck_of_a_corrupt_store_changes_nothing() {
    let dir = TempDir::new();
    std::fs::write(dir.store(), b"not a database").unwrap();

    assert_denied_without_side_effects(&dir, &dir.store());
}

#[test]
fn precheck_of_an_unknown_mode_code_changes_nothing() {
    let dir = TempDir::new();
    initialize(&dir.store()).unwrap();
    tamper(
        &dir.store(),
        "PRAGMA ignore_check_constraints=ON; UPDATE policy SET mode='admin' WHERE interface='cli';",
    );

    assert_denied_without_side_effects(&dir, &dir.store());
}

#[test]
fn precheck_of_a_wal_store_changes_nothing() {
    let dir = TempDir::new();
    grant(&dir.store(), AccessMode::ReadWrite);
    tamper(&dir.store(), "PRAGMA journal_mode=WAL");

    assert_denied_without_side_effects(&dir, &dir.store());
}

#[test]
fn precheck_follows_the_exposure_table_without_side_effects() {
    let exposures = [
        Exposure::Hidden,
        Exposure::Read,
        Exposure::Write,
        Exposure::Confirm,
    ];
    for mode in [
        AccessMode::Disabled,
        AccessMode::ReadOnly,
        AccessMode::ReadWrite,
    ] {
        let dir = TempDir::new();
        grant(&dir.store(), mode);
        let before = listing(&dir.0);

        for exposure in exposures {
            let outcome = precheck(&dir.store(), ExternalInterface::Cli, exposure);

            let expected = if exposure.permits(mode) {
                Ok(())
            } else {
                Err(BackendError::AccessDenied)
            };
            assert_eq!(outcome, expected, "{exposure:?} under {mode:?}");
        }
        assert_eq!(listing(&dir.0), before);
    }
}

#[test]
fn precheck_of_a_locked_store_is_busy() {
    let dir = TempDir::new();
    grant(&dir.store(), AccessMode::ReadWrite);
    let writer = Connection::open(dir.store()).unwrap();
    writer.execute_batch("BEGIN EXCLUSIVE").unwrap();

    let outcome = precheck(&dir.store(), ExternalInterface::Cli, Exposure::Read);

    assert_eq!(outcome, Err(BackendError::Busy));
}
