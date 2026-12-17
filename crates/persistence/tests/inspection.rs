//! Inspection, snapshot and copy-aside over real files: nothing here may change
//! a byte of the store it looks at.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicI64, Ordering},
};

use rusqlite::Connection;
use wl_application::{AuditActor, DatasetFiles, DatasetLocation, InspectDepth, NewDatasetInfo};
use wl_backend_api::{BackendError, DamageReason, DatasetState};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::SqliteDatasetFiles;

const M1: &str = include_str!("../../../tests/fixtures/schema/m1.sql");
const REGISTRY_ID: i64 = 0x574C_5052;
const DEPTHS: [InspectDepth; 2] = [InspectDepth::Ordinary, InspectDepth::Startup];

struct Profile {
    directory: tempfile::TempDir,
}

impl Profile {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn root(&self) -> &Path {
        self.directory.path()
    }

    fn legacy(&self) -> DatasetLocation {
        DatasetLocation::new(self.root())
    }

    fn instance_directory(&self) -> PathBuf {
        self.root().join("datasets").join("0".repeat(31) + "1")
    }

    /// An empty directory for the active instance of a registered profile.
    fn instance(&self) -> DatasetLocation {
        fs::create_dir_all(self.instance_directory()).unwrap();
        self.registry(REGISTRY_ID, 1);
        DatasetLocation::new(self.instance_directory())
    }

    fn registry(&self, application_id: i64, user_version: i64) {
        let c = Connection::open(self.root().join("profile.sqlite")).unwrap();
        c.execute_batch(&format!(
            "PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS dataset(x);
             PRAGMA application_id={application_id}; PRAGMA user_version={user_version};"
        ))
        .unwrap();
    }

    /// An active instance at the current schema.
    fn current(&self) -> DatasetLocation {
        let location = self.instance();
        SqliteDatasetFiles.create(&location, info()).unwrap();
        location
    }
}

fn info() -> NewDatasetInfo {
    NewDatasetInfo {
        lineage_id: RecordId::from_bytes([7; 16]),
        synthetic: true,
        created_at: UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Gui,
    }
}

fn execute(location: &DatasetLocation, sql: &str) {
    Connection::open(location.database())
        .unwrap()
        .execute_batch(sql)
        .unwrap();
}

fn v1(location: &DatasetLocation) {
    execute(location, "PRAGMA journal_mode=WAL");
    execute(location, M1);
}

/// Overwrites the root page of one table, leaving the header and schema whole.
fn corrupt_a_page(database: &Path) {
    let c = Connection::open(database).unwrap();
    let number = |query: &str| c.query_row(query, [], |row| row.get::<_, u32>(0)).unwrap() as usize;
    let page = number("PRAGMA page_size");
    let root = number("SELECT rootpage FROM sqlite_schema WHERE name='client'");
    drop(c);
    let mut bytes = fs::read(database).unwrap();
    bytes[(root - 1) * page..root * page].fill(0xff);
    fs::write(database, bytes).unwrap();
}

fn inspect(location: &DatasetLocation, depth: InspectDepth) -> DatasetState {
    SqliteDatasetFiles.inspect(location, depth).unwrap()
}

/// Both depths agree on the state and the main file keeps every byte.
fn assert_state(location: &DatasetLocation, expected: DatasetState) {
    let before = fs::read(location.database()).ok();
    for depth in DEPTHS {
        assert_eq!(inspect(location, depth), expected, "{depth:?}");
    }
    assert_eq!(fs::read(location.database()).ok(), before, "{expected:?}");
}

fn names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    found
}

#[test]
fn a_fresh_profile_is_not_initialized_and_stays_empty() {
    let profile = Profile::new();
    assert_state(&profile.legacy(), DatasetState::NotInitialized);
    assert!(names(profile.root()).is_empty());

    profile.registry(REGISTRY_ID, 1);
    assert_state(&profile.legacy(), DatasetState::NotInitialized);
}

#[test]
fn a_version_1_store_requires_an_upgrade() {
    let profile = Profile::new();
    v1(&profile.legacy());
    assert_state(
        &profile.legacy(),
        DatasetState::UpgradeRequired {
            found: 1,
            legacy_layout: true,
        },
    );
}

#[test]
fn a_new_store_is_ready() {
    let profile = Profile::new();
    let location = profile.current();
    assert_state(&location, DatasetState::Ready { schema: 7 });
}

#[test]
fn a_registered_store_without_its_file_is_missing() {
    let profile = Profile::new();
    let location = profile.instance();
    assert_state(&location, DatasetState::Damaged(DamageReason::Missing));
    fs::remove_dir(location.directory()).unwrap();
    assert_state(&location, DatasetState::Damaged(DamageReason::Missing));
    assert!(!location.directory().exists());
}

#[test]
fn a_zero_length_file_is_truncated_and_its_wal_is_left_alone() {
    let profile = Profile::new();
    let location = profile.legacy();
    let wal = profile.root().join("business.sqlite-wal");
    fs::write(location.database(), b"").unwrap();
    fs::write(&wal, b"leftover").unwrap();
    assert_state(&location, DatasetState::Damaged(DamageReason::Truncated));
    assert_eq!(fs::read(wal).unwrap(), b"leftover");
}

#[test]
fn a_file_without_the_sqlite_header_is_not_sqlite() {
    let profile = Profile::new();
    let location = profile.legacy();
    for content in [vec![b'x'], vec![b'x'; 40], vec![b'x'; 8192]] {
        fs::write(location.database(), content).unwrap();
        assert_state(&location, DatasetState::Damaged(DamageReason::NotSqlite));
    }
}

#[test]
fn foreign_stores_are_left_as_they_were() {
    for mode in ["WAL", "DELETE"] {
        for sql in [
            "PRAGMA application_id=42;",
            "CREATE TABLE theirs(a); INSERT INTO theirs VALUES (1);",
            "CREATE TABLE demo(id INTEGER); PRAGMA user_version=1;",
            "CREATE TABLE demo(id INTEGER); CREATE TABLE theirs(a); PRAGMA user_version=1;",
        ] {
            let profile = Profile::new();
            let location = profile.legacy();
            execute(&location, &format!("PRAGMA journal_mode={mode}"));
            execute(&location, sql);
            assert_state(&location, DatasetState::Foreign);
        }
    }
}

#[test]
fn a_store_outside_wal_is_damaged() {
    let profile = Profile::new();
    execute(&profile.legacy(), M1);
    assert_state(
        &profile.legacy(),
        DatasetState::Damaged(DamageReason::NotWal),
    );
}

#[test]
fn a_newer_schema_is_too_new() {
    let profile = Profile::new();
    let location = profile.current();
    execute(&location, "PRAGMA user_version=8");
    assert_state(&location, DatasetState::TooNew { found: 8 });
}

#[test]
fn an_older_ledger_store_requires_an_upgrade() {
    let profile = Profile::new();
    let location = profile.current();
    execute(&location, "PRAGMA user_version=2");
    assert_state(
        &location,
        DatasetState::UpgradeRequired {
            found: 2,
            legacy_layout: false,
        },
    );
}

#[test]
fn an_edited_or_absent_ledger_is_a_checksum_mismatch() {
    for sql in [
        "UPDATE schema_migration SET sha256 = printf('%064d', 0) WHERE version=3",
        "DROP TABLE schema_migration",
    ] {
        let profile = Profile::new();
        let location = profile.current();
        execute(&location, sql);
        assert_state(
            &location,
            DatasetState::Damaged(DamageReason::ChecksumMismatch),
        );
    }
}

#[test]
fn integrity_and_fingerprint_are_checked_only_at_startup() {
    let faults: [fn(&DatasetLocation); 2] = [
        |location| corrupt_a_page(&location.database()),
        |location| execute(location, "CREATE TABLE extra(a)"),
    ];
    for inject in faults {
        let profile = Profile::new();
        let location = profile.current();
        inject(&location);
        let before = fs::read(location.database()).unwrap();
        assert_eq!(
            inspect(&location, InspectDepth::Ordinary),
            DatasetState::Ready { schema: 7 }
        );
        assert_eq!(
            inspect(&location, InspectDepth::Startup),
            DatasetState::Damaged(DamageReason::IntegrityFailed)
        );
        assert_eq!(fs::read(location.database()).unwrap(), before);
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_store_or_registry_is_inaccessible() {
    use std::os::unix::fs::PermissionsExt;

    for registry in [false, true] {
        let profile = Profile::new();
        let location = profile.current();
        let path = if registry {
            profile.root().join("profile.sqlite")
        } else {
            location.database()
        };
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        // A privileged user reads it anyway.
        if fs::File::open(&path).is_ok() {
            return;
        }
        for depth in DEPTHS {
            assert_eq!(
                inspect(&location, depth),
                DatasetState::Inaccessible(wl_backend_api::AccessProblem::PermissionDenied)
            );
        }
    }
}

#[test]
fn datasets_without_a_registry_mean_a_damaged_registry() {
    let profile = Profile::new();
    fs::create_dir_all(profile.instance_directory()).unwrap();
    let damaged = DatasetState::Damaged(DamageReason::RegistryDamaged);
    assert_state(&profile.legacy(), damaged);
    assert_state(&DatasetLocation::new(profile.instance_directory()), damaged);
    assert!(!profile.root().join("profile.sqlite").exists());
}

#[test]
fn a_corrupt_or_foreign_registry_is_damaged() {
    let damaged = DatasetState::Damaged(DamageReason::RegistryDamaged);
    let registries: [&dyn Fn(&Profile); 4] = [
        &|p| fs::write(p.root().join("profile.sqlite"), b"").unwrap(),
        &|p| fs::write(p.root().join("profile.sqlite"), vec![b'x'; 4096]).unwrap(),
        &|p| p.registry(42, 1),
        &|p| p.registry(REGISTRY_ID, 3),
    ];
    for write_registry in registries {
        let profile = Profile::new();
        write_registry(&profile);
        let before = fs::read(profile.root().join("profile.sqlite")).unwrap();
        assert_state(&profile.legacy(), damaged);
        assert_eq!(
            fs::read(profile.root().join("profile.sqlite")).unwrap(),
            before
        );
    }
}

fn demo_value(database: &Path) -> i64 {
    Connection::open(database)
        .unwrap()
        .query_row("SELECT value FROM demo", [], |row| row.get(0))
        .unwrap()
}

#[cfg_attr(not(unix), allow(unused_variables))]
fn assert_owner_only(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{path:?}");
    }
}

#[test]
fn a_snapshot_holds_rows_still_only_in_the_wal() {
    let profile = Profile::new();
    let location = profile.current();
    let writer = Connection::open(location.database()).unwrap();
    writer
        .execute_batch("PRAGMA wal_autocheckpoint=0; UPDATE demo SET value=41")
        .unwrap();
    let main = fs::read(location.database()).unwrap();
    let target = profile.root().join("snapshot.sqlite");

    let taken = SqliteDatasetFiles.snapshot(&location, &target).unwrap();

    assert_eq!(fs::read(location.database()).unwrap(), main);
    assert_eq!(SqliteDatasetFiles.verify_snapshot(&target).unwrap(), taken);
    assert_eq!(taken.schema_version, 7);
    assert_eq!(taken.audit_seq.map(|seq| seq.0), Some(1));
    assert_eq!(taken.sha256.len(), 64);
    assert_eq!(demo_value(&target), 41);
    assert_owner_only(&target);
}

#[test]
fn a_snapshot_under_a_concurrent_writer_is_consistent() {
    let profile = Profile::new();
    let location = profile.current();
    let acknowledged = AtomicI64::new(0);
    let stop = AtomicBool::new(false);
    let target = profile.root().join("snapshot.sqlite");

    let (before, after) = std::thread::scope(|scope| {
        scope.spawn(|| {
            let writer = Connection::open(location.database()).unwrap();
            while !stop.load(Ordering::SeqCst) {
                let value: i64 = writer
                    .query_row("UPDATE demo SET value=value+1 RETURNING value", [], |row| {
                        row.get(0)
                    })
                    .unwrap();
                acknowledged.store(value, Ordering::SeqCst);
            }
        });
        while acknowledged.load(Ordering::SeqCst) < 10 {
            std::thread::yield_now();
        }
        let before = acknowledged.load(Ordering::SeqCst);
        let taken = SqliteDatasetFiles.snapshot(&location, &target);
        stop.store(true, Ordering::SeqCst);
        taken.unwrap();
        (before, acknowledged.load(Ordering::SeqCst))
    });

    SqliteDatasetFiles.verify_snapshot(&target).unwrap();
    let copied = demo_value(&target);
    assert!(
        (before..=after + 1).contains(&copied),
        "{before} {copied} {after}"
    );
}

#[test]
fn a_version_1_snapshot_has_no_audit_cut() {
    let profile = Profile::new();
    v1(&profile.legacy());
    let target = profile.root().join("snapshot.sqlite");
    let taken = SqliteDatasetFiles
        .snapshot(&profile.legacy(), &target)
        .unwrap();
    assert_eq!((taken.schema_version, taken.audit_seq), (1, None));
}

#[test]
fn a_snapshot_never_replaces_an_existing_file() {
    let profile = Profile::new();
    let location = profile.current();
    let target = profile.root().join("snapshot.sqlite");
    fs::write(&target, b"keep").unwrap();
    assert_eq!(
        SqliteDatasetFiles.snapshot(&location, &target),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(fs::read(target).unwrap(), b"keep");
}

#[test]
fn a_busy_or_damaged_source_leaves_no_partial_snapshot() {
    let profile = Profile::new();
    let location = profile.current();
    let target = profile.root().join("snapshot.sqlite");
    let holder = Connection::open(location.database()).unwrap();
    holder
        .execute_batch("PRAGMA locking_mode=EXCLUSIVE; UPDATE demo SET value=1")
        .unwrap();
    assert_eq!(
        SqliteDatasetFiles.snapshot(&location, &target),
        Err(BackendError::Busy)
    );
    assert!(!target.exists());
    drop(holder);

    fs::write(location.database(), vec![b'x'; 8192]).unwrap();
    assert_eq!(
        SqliteDatasetFiles.snapshot(&location, &target),
        Err(BackendError::DatasetDamaged)
    );
    assert!(!target.exists());
}

#[test]
fn a_damaged_snapshot_fails_verification() {
    let profile = Profile::new();
    let location = profile.current();
    let target = profile.root().join("snapshot.sqlite");
    SqliteDatasetFiles.snapshot(&location, &target).unwrap();
    corrupt_a_page(&target);
    assert_eq!(
        SqliteDatasetFiles.verify_snapshot(&target),
        Err(BackendError::DatasetDamaged)
    );
    assert!(
        SqliteDatasetFiles
            .verify_snapshot(&profile.root().join("absent"))
            .is_err()
    );
    assert!(!profile.root().join("absent").exists());
}

/// name -> (status, sha256) of one `copy.json`.
fn manifest(copy: &Path) -> BTreeMap<String, (String, Option<String>)> {
    let text = fs::read(copy.join("copy.json")).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&text).unwrap();
    let field = |entry: &serde_json::Value, name: &str| entry[name].as_str().map(str::to_owned);
    json["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                field(entry, "name").unwrap(),
                (field(entry, "status").unwrap(), field(entry, "sha256")),
            )
        })
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A quarantine directory with one empty slot for a copy.
fn slot(profile: &Profile, name: &str) -> (PathBuf, PathBuf) {
    let quarantine = profile.root().join("quarantine");
    let target = quarantine.join(name);
    fs::create_dir_all(&target).unwrap();
    (quarantine, target)
}

#[test]
fn copy_aside_lists_hashes_and_leaves_the_originals() {
    let profile = Profile::new();
    let location = profile.instance();
    let database = vec![b'x'; 5000];
    fs::write(location.database(), &database).unwrap();
    fs::write(location.directory().join("business.sqlite-wal"), b"wal").unwrap();
    let blobs = location.directory().join("files").join("ab");
    fs::create_dir_all(&blobs).unwrap();
    fs::write(blobs.join("abcd"), b"blob").unwrap();
    let (quarantine, target) = slot(&profile, "one");
    let copied_aside = || {
        SqliteDatasetFiles
            .copied_aside(&location, &quarantine)
            .unwrap()
    };
    assert!(!copied_aside());

    let report = SqliteDatasetFiles.copy_aside(&location, &target).unwrap();

    assert_eq!((report.files, report.bytes), (3, 5007));
    assert_eq!(report.location_display, target.display().to_string());
    let listed = manifest(&target);
    let copied = |content: &[u8]| ("copied".to_owned(), Some(sha256(content)));
    assert_eq!(listed["business.sqlite"], copied(&database));
    assert_eq!(listed["business.sqlite-wal"], copied(b"wal"));
    assert_eq!(listed["files/ab/abcd"], copied(b"blob"));
    assert_eq!(listed["business.sqlite-shm"], ("missing".to_owned(), None));
    assert_eq!(fs::read(target.join("business.sqlite")).unwrap(), database);
    assert_eq!(fs::read(target.join("files/ab/abcd")).unwrap(), b"blob");
    assert_eq!(fs::read(location.database()).unwrap(), database);
    assert_eq!(fs::read(blobs.join("abcd")).unwrap(), b"blob");
    for file in ["business.sqlite", "files", "files/ab/abcd", "copy.json"] {
        assert_owner_only(&target.join(file));
    }
    assert!(copied_aside());

    // Inspection may touch the shared-memory index; that is not a change.
    fs::write(location.directory().join("business.sqlite-shm"), b"index").unwrap();
    assert!(copied_aside());
    fs::write(target.join("files/ab/abcd"), b"lost").unwrap();
    assert!(!copied_aside(), "the copy itself changed");
    fs::write(target.join("files/ab/abcd"), b"blob").unwrap();
    fs::write(blobs.join("abcd"), b"new!").unwrap();
    assert!(!copied_aside(), "the source changed");
}

#[test]
fn copy_aside_of_a_missing_database_completes_and_matches_only_its_source() {
    let profile = Profile::new();
    let location = profile.instance();
    let (quarantine, target) = slot(&profile, "one");

    let report = SqliteDatasetFiles.copy_aside(&location, &target).unwrap();

    assert_eq!((report.files, report.bytes), (0, 0));
    let listed = manifest(&target);
    for name in [
        "business.sqlite",
        "business.sqlite-wal",
        "business.sqlite-shm",
        "files",
    ] {
        assert_eq!(listed[name], ("missing".to_owned(), None), "{name}");
    }
    let copied_aside = |source: &DatasetLocation| {
        SqliteDatasetFiles
            .copied_aside(source, &quarantine)
            .unwrap()
    };
    assert!(copied_aside(&location));
    let other = DatasetLocation::new(profile.root().join("datasets").join("2".repeat(32)));
    assert!(!copied_aside(&other));
}

#[test]
fn copy_aside_of_a_damaged_registry_copies_the_registry() {
    let profile = Profile::new();
    fs::write(profile.root().join("profile.sqlite"), b"not a database").unwrap();
    v1(&profile.legacy());
    let (quarantine, target) = slot(&profile, "one");

    SqliteDatasetFiles
        .copy_aside(&profile.legacy(), &target)
        .unwrap();

    let listed = manifest(&target);
    assert_eq!(listed["profile.sqlite"].0, "copied");
    assert!(!listed.contains_key("business.sqlite"));
    assert!(
        SqliteDatasetFiles
            .copied_aside(&profile.legacy(), &quarantine)
            .unwrap()
    );
}

#[test]
fn copy_aside_never_overwrites_and_a_failed_copy_does_not_count() {
    let profile = Profile::new();
    let location = profile.current();
    let (quarantine, target) = slot(&profile, "one");
    fs::write(target.join("business.sqlite"), b"keep").unwrap();

    assert_eq!(
        SqliteDatasetFiles.copy_aside(&location, &target),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(fs::read(target.join("business.sqlite")).unwrap(), b"keep");
    assert!(!target.join("copy.json").exists());
    assert!(
        !SqliteDatasetFiles
            .copied_aside(&location, &quarantine)
            .unwrap()
    );
}

/// The one permitted file copy of a database is copy-aside; everything else
/// goes through the Backup API.
#[test]
fn only_copy_aside_copies_files() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pending = vec![sources];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(names(&path).iter().map(|name| path.join(name)));
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap();
        if name == "copy_aside.rs" || name.ends_with("tests.rs") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for call in ["fs::copy", "io::copy"] {
            assert!(!text.contains(call), "{name} calls {call}");
        }
    }
}
