use crate::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};
use rusqlite::Connection;
use std::{fs, path::Path};
use wl_application::{
    AccessGate, Activation, ActiveDataset, AuditAction, AuditActor, BusinessStore, BusinessTx,
    DatasetFiles, DatasetLocation, DatasetOrigin, DemoService, Grant, HeldLock, LockKind,
    NewDatasetInfo, ProfileCatalog, ProfileLock, ProtectionRecord, ReplacedDataset, ReplacedState,
    SnapshotInfo,
};
use wl_backend_api::{
    BackendError, DemoRecord, FieldId, FormatRegion, Language, OperationId, Result,
};
use wl_domain::{FixedClock, RecordId, UtcTimestamp};

const NOW: &str = "2026-12-12T10:00:00.000Z";

struct Open;
impl ProfileLock for Open {
    fn acquire(&self, _kind: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}
impl AccessGate for Open {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        action(Grant {
            policy_revision: None,
        })
    }
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(NOW).unwrap()
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn instance(root: &Path, byte: u8) -> DatasetLocation {
    DatasetLocation::new(root.join("datasets").join(id(byte).to_string()))
}

fn activation(root: &Path, byte: u8, epoch: u32) -> Activation {
    Activation {
        instance: id(byte),
        location: instance(root, byte),
        lineage_id: id(200),
        synthetic: true,
        origin: DatasetOrigin::Created,
        epoch,
        activated_at: now(),
        replaced: None,
        staged_restore: None,
    }
}

/// Registry first, then the store, then the activation.
fn create(root: &Path, byte: u8, epoch: u32) -> ActiveDataset {
    let catalog = SqliteProfileCatalog::new(root);
    catalog.prepare().unwrap();
    let location = instance(root, byte);
    fs::create_dir_all(location.directory()).unwrap();
    SqliteDatasetFiles
        .create(
            &location,
            NewDatasetInfo {
                lineage_id: id(200),
                synthetic: true,
                created_at: now(),
                created_by_version: "9.9.9".into(),
                actor: AuditActor::Gui,
            },
        )
        .unwrap();
    catalog
        .register_and_activate(activation(root, byte, epoch))
        .unwrap()
}

fn registered(root: &Path) -> SqliteBusinessStore {
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(root))
}

fn service(root: &Path) -> DemoService<SqliteBusinessStore, Open, Open> {
    DemoService::new(
        registered(root),
        Open,
        Open,
        Box::new(FixedClock::new(now())),
        AuditActor::Mcp,
    )
}

fn raw(path: &Path) -> Connection {
    Connection::open(path).unwrap()
}

fn registry(root: &Path) -> Connection {
    raw(&root.join("profile.sqlite"))
}

fn count(database: &Connection, query: &str) -> i64 {
    database.query_row(query, [], |row| row.get(0)).unwrap()
}

fn states(root: &Path) -> Vec<(String, String)> {
    let database = registry(root);
    let mut statement = database
        .prepare("SELECT rel_path, state FROM dataset ORDER BY rel_path")
        .unwrap();
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();
    rows.map(|row| row.unwrap()).collect()
}

fn demo_audits(database: &Path) -> Vec<(String, String, String, String)> {
    let database = raw(database);
    let mut statement = database
        .prepare(
            "SELECT occurred_at, actor, category, outcome FROM audit_event
                WHERE action = 'demo.increment'",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap();
    rows.map(|row| row.unwrap()).collect()
}

const FAIL_ON_ACTIVATION: &str = "CREATE TRIGGER injected BEFORE INSERT ON active_dataset
    BEGIN SELECT RAISE(ABORT, 'injected'); END";
const FAIL_ON_AUDIT: &str = "CREATE TRIGGER injected BEFORE INSERT ON audit_event
    BEGIN SELECT RAISE(ABORT, 'injected'); END";

#[test]
fn set_language_on_a_fresh_profile_creates_the_registry_without_a_dataset() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());

    assert_eq!(catalog.language(), Ok(Language::It));
    assert_eq!(catalog.active(), Ok(None));
    assert_eq!(catalog.latest_protection_snapshot(), Ok(None));
    assert_eq!(
        fs::read_dir(root.path()).unwrap().count(),
        0,
        "reads create nothing"
    );

    catalog.set_language(Language::En).unwrap();
    assert_eq!(catalog.language(), Ok(Language::En));
    catalog.set_language(Language::It).unwrap();
    assert_eq!(catalog.language(), Ok(Language::It));
    assert_eq!(catalog.active(), Ok(None));

    let database = registry(root.path());
    assert_eq!(count(&database, "SELECT count(*) FROM dataset"), 0);
    assert_eq!(count(&database, "PRAGMA application_id"), 1_464_619_090);
    assert_eq!(count(&database, "PRAGMA user_version"), 2);
    let mode: String = database
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    assert_eq!(
        count(
            &database,
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name IN
                ('dataset','active_dataset','backup_settings','backup_destination','backup_run',
                 'backup_copy','protection_snapshot','staged_restore','maintenance_log')"
        ),
        9
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let registry = fs::metadata(root.path().join("profile.sqlite")).unwrap();
        assert_eq!(registry.permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn concurrent_first_writes_create_one_registry() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let start = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                start.wait();
                catalog.set_language(Language::En).unwrap();
            });
        }
    });
    assert_eq!(catalog.language(), Ok(Language::En));
    let names: Vec<_> = fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".new"))
        .collect();
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn an_untrusted_registry_is_refused_and_left_unchanged() {
    for content in [&b""[..], b"not a database", &[b'x'; 4096]] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("profile.sqlite");
        fs::write(&path, content).unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());

        assert_eq!(catalog.active(), Err(BackendError::DatasetDamaged));
        assert_eq!(catalog.language(), Err(BackendError::DatasetDamaged));
        assert_eq!(catalog.prepare(), Err(BackendError::DatasetDamaged));
        assert_eq!(
            catalog.set_language(Language::En),
            Err(BackendError::DatasetDamaged)
        );
        assert_eq!(fs::read(&path).unwrap(), content);
    }
}

#[test]
fn a_lost_registry_is_not_recreated_over_existing_datasets() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(instance(root.path(), 1).directory()).unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());

    assert_eq!(catalog.active(), Err(BackendError::DatasetDamaged));
    assert_eq!(
        catalog.set_language(Language::En),
        Err(BackendError::DatasetDamaged)
    );
    assert!(!root.path().join("profile.sqlite").exists());
}

#[test]
fn register_and_activate_is_one_transaction() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let first = catalog
        .register_and_activate(activation(root.path(), 1, 0))
        .unwrap();
    assert_eq!(catalog.active(), Ok(Some(first.clone())));
    registry(root.path())
        .execute_batch(FAIL_ON_ACTIVATION)
        .unwrap();

    let failed = catalog.register_and_activate(activation(root.path(), 2, 1));

    assert_eq!(failed, Err(BackendError::Storage));
    assert_eq!(catalog.active(), Ok(Some(first)));
    assert_eq!(
        states(root.path()),
        [(format!("datasets/{}", id(1)), "active".to_owned())]
    );
}

#[test]
fn replaced_datasets_keep_their_rows() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let mut adoption = activation(root.path(), 1, 0);
    adoption.origin = DatasetOrigin::Adopted;
    adoption.replaced = Some(ReplacedDataset {
        instance: id(9),
        location: DatasetLocation::new(root.path()),
        state: ReplacedState::Retained,
    });
    catalog.register_and_activate(adoption).unwrap();
    let mut replacement = activation(root.path(), 2, 1);
    replacement.replaced = Some(ReplacedDataset {
        instance: id(1),
        location: instance(root.path(), 1),
        state: ReplacedState::Damaged,
    });
    catalog.register_and_activate(replacement).unwrap();
    catalog
        .register_and_activate(activation(root.path(), 3, 2))
        .unwrap();

    assert_eq!(
        states(root.path()),
        [
            (".".to_owned(), "retained".to_owned()),
            (format!("datasets/{}", id(1)), "damaged".to_owned()),
            (format!("datasets/{}", id(2)), "retained".to_owned()),
            (format!("datasets/{}", id(3)), "active".to_owned()),
        ]
    );
    let active = catalog.active().unwrap().unwrap();
    assert_eq!((active.instance, active.epoch), (id(3), 2));
    assert_eq!(active.location, instance(root.path(), 3));
}

#[test]
fn a_dataset_outside_the_profile_is_neither_registered_nor_followed() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let mut foreign = activation(root.path(), 1, 0);
    foreign.location = instance(elsewhere.path(), 1);
    assert_eq!(
        catalog.register_and_activate(foreign),
        Err(BackendError::InvalidValue)
    );

    catalog
        .register_and_activate(activation(root.path(), 1, 0))
        .unwrap();
    registry(root.path())
        .execute("UPDATE dataset SET rel_path = '../outside'", [])
        .unwrap();
    assert_eq!(catalog.active(), Err(BackendError::DatasetDamaged));
}

#[test]
fn the_latest_protection_snapshot_is_reported_from_inside_the_profile() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let later = now().checked_add_millis(1).unwrap();
    let record = |byte, created_at| ProtectionRecord {
        id: id(byte),
        location: root
            .path()
            .join(format!("protection/{byte}/business.sqlite")),
        instance: id(1),
        operation: AuditAction::SchemaMigrate,
        snapshot: SnapshotInfo {
            schema_version: 1,
            sha256: "ab".repeat(32),
            audit_seq: None,
        },
        created_at,
    };
    for byte in [2, 3] {
        fs::create_dir_all(root.path().join(format!("protection/{byte}"))).unwrap();
    }
    catalog
        .record_protection_snapshot(record(2, later))
        .unwrap();
    catalog
        .record_protection_snapshot(record(3, now()))
        .unwrap();

    let latest = catalog.latest_protection_snapshot().unwrap().unwrap();

    assert_eq!(latest.created_at, later);
    assert!(latest.verified);
    assert_eq!(
        Path::new(&latest.location_display),
        root.path().join("protection/2/business.sqlite")
    );
}

#[test]
fn a_protection_snapshot_is_described_beside_its_database() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("protection/one");
    fs::create_dir_all(&directory).unwrap();
    let record = ProtectionRecord {
        id: id(2),
        location: directory.join("business.sqlite"),
        instance: id(1),
        operation: AuditAction::SchemaMigrate,
        snapshot: SnapshotInfo {
            schema_version: 1,
            sha256: "ab".repeat(32),
            audit_seq: None,
        },
        created_at: now(),
    };

    SqliteProfileCatalog::new(root.path())
        .record_protection_snapshot(record)
        .unwrap();

    let written = fs::read(directory.join("snapshot.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(
        manifest,
        serde_json::json!({
            "id": id(2).to_string(),
            "instance_id": id(1).to_string(),
            "operation": AuditAction::SchemaMigrate.code(),
            "schema_version": 1,
            "sha256": "ab".repeat(32),
            "audit_seq": null,
            "created_at": NOW,
        })
    );
}

#[test]
fn increment_commits_the_value_and_one_audit_row() {
    let root = tempfile::tempdir().unwrap();
    let active = create(root.path(), 1, 2);
    let database = active.location.database();
    let epoch_base = 2_i64 << 32;

    let updated = service(root.path()).increment(epoch_base).unwrap();

    assert_eq!(
        updated,
        DemoRecord {
            value: 1,
            revision: epoch_base + 1
        }
    );
    assert_eq!(service(root.path()).read(), Ok(updated));
    let row = |text: &str| text.to_owned();
    assert_eq!(
        demo_audits(&database),
        [(row(NOW), row("mcp"), row("business"), row("succeeded"))]
    );
    assert_eq!(
        service(root.path()).increment(epoch_base),
        Err(BackendError::Conflict)
    );
    assert_eq!(
        demo_audits(&database).len(),
        1,
        "a refused write logs no success"
    );
}

#[test]
fn a_failed_audit_rolls_back_the_value_and_revision() {
    let root = tempfile::tempdir().unwrap();
    let database = create(root.path(), 1, 0).location.database();
    raw(&database).execute_batch(FAIL_ON_AUDIT).unwrap();

    assert_eq!(
        service(root.path()).increment(0),
        Err(BackendError::Storage)
    );

    assert_eq!(
        service(root.path()).read(),
        Ok(DemoRecord {
            value: 0,
            revision: 0
        })
    );
    assert!(demo_audits(&database).is_empty());
    raw(&database)
        .execute_batch("DROP TRIGGER injected")
        .unwrap();
    assert_eq!(service(root.path()).increment(0).unwrap().value, 1);
}

#[test]
fn the_registered_store_refuses_every_dataset_it_cannot_use() {
    let read = |root: &Path| registered(root).read(|tx| tx.demo().map(|_| ()));

    let fresh = tempfile::tempdir().unwrap();
    assert_eq!(read(fresh.path()), Err(BackendError::DatasetNotInitialized));
    assert_eq!(fs::read_dir(fresh.path()).unwrap().count(), 0);

    let legacy = tempfile::tempdir().unwrap();
    let v1 = raw(&legacy.path().join("business.sqlite"));
    v1.execute_batch(&format!(
        "PRAGMA journal_mode=WAL; {} PRAGMA user_version=1;",
        crate::migrations::CHAIN[0].sql
    ))
    .unwrap();
    drop(v1);
    assert_eq!(
        read(legacy.path()),
        Err(BackendError::SchemaUpgradeRequired)
    );

    let lost = tempfile::tempdir().unwrap();
    let database = create(lost.path(), 1, 0).location.database();
    fs::remove_file(&database).unwrap();
    assert_eq!(read(lost.path()), Err(BackendError::DatasetDamaged));
    assert!(!database.exists());
}

/// The registry of a profile written before the format region existed.
fn version_one_registry(root: &Path) {
    let database = registry(root);
    database.pragma_update(None, "journal_mode", "WAL").unwrap();
    database
        .execute_batch(include_str!("../migrations/profile/0001_profile.sql"))
        .unwrap();
    database
        .execute_batch("PRAGMA application_id=1464619090; PRAGMA user_version=1;")
        .unwrap();
}

fn settings_row(root: &Path) -> (String, String, String, i64) {
    registry(root)
        .query_row(
            "SELECT language, encryption, onboarding, revision FROM backup_settings WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
}

#[test]
fn fr_i18n_03_independent_settings() {
    let root = tempfile::tempdir().unwrap();
    let dataset = create(root.path(), 1, 0);
    let archive = dataset.location.database();
    let catalog = SqliteProfileCatalog::new(root.path());
    assert_eq!(catalog.format_region(), Ok(FormatRegion::It));

    catalog.set_language(Language::En).unwrap();
    catalog.set_format_region(FormatRegion::It).unwrap();
    let archive_before = fs::read(&archive).unwrap();
    let row_before = settings_row(root.path());

    catalog.set_format_region(FormatRegion::EnUs).unwrap();

    assert_eq!(catalog.language(), Ok(Language::En));
    assert_eq!(catalog.format_region(), Ok(FormatRegion::EnUs));
    assert_eq!(
        settings_row(root.path()),
        row_before,
        "no other setting moves"
    );
    assert_eq!(
        fs::read(&archive).unwrap(),
        archive_before,
        "client locale, currency and every record are in the archive, which is untouched"
    );

    catalog.set_language(Language::It).unwrap();
    assert_eq!(catalog.format_region(), Ok(FormatRegion::EnUs));

    // A restore replaces the active dataset and leaves the registry settings.
    let mut restore = activation(root.path(), 2, 1);
    restore.origin = DatasetOrigin::Restored;
    restore.replaced = Some(ReplacedDataset {
        instance: id(1),
        location: instance(root.path(), 1),
        state: ReplacedState::Retained,
    });
    fs::create_dir_all(restore.location.directory()).unwrap();
    catalog.register_and_activate(restore).unwrap();
    assert_eq!(catalog.language(), Ok(Language::It));
    assert_eq!(catalog.format_region(), Ok(FormatRegion::EnUs));
}

#[test]
fn an_unknown_format_region_is_refused_by_the_type_and_by_the_check() {
    assert_eq!(FormatRegion::from_code("fr"), None);
    assert_eq!(FormatRegion::from_code("en_gb"), Some(FormatRegion::EnGb));
    assert!(serde_json::from_str::<FormatRegion>("\"fr\"").is_err());

    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    catalog.set_format_region(FormatRegion::EnGb).unwrap();
    let refused = registry(root.path()).execute(
        "UPDATE backup_settings SET format_region='fr' WHERE id=1",
        [],
    );
    assert!(refused.is_err());
    assert_eq!(catalog.format_region(), Ok(FormatRegion::EnGb));
}

#[test]
fn the_format_region_migration_upgrades_an_existing_registry_with_the_default() {
    let root = tempfile::tempdir().unwrap();
    version_one_registry(root.path());
    registry(root.path())
        .execute(
            "INSERT INTO backup_settings(id, encryption, onboarding, language, revision)
                VALUES (1, 'unset', 'not_started', 'en', 0)",
            [],
        )
        .unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    assert_eq!(
        catalog.format_region(),
        Ok(FormatRegion::It),
        "read before the upgrade"
    );
    assert_eq!(count(&registry(root.path()), "PRAGMA user_version"), 1);

    // Any write upgrades; the existing row takes the default.
    catalog.set_language(Language::It).unwrap();
    assert_eq!(count(&registry(root.path()), "PRAGMA user_version"), 2);
    assert_eq!(catalog.format_region(), Ok(FormatRegion::It));

    catalog.set_format_region(FormatRegion::EnGb).unwrap();
    assert_eq!(catalog.language(), Ok(Language::It));
    assert_eq!(catalog.format_region(), Ok(FormatRegion::EnGb));
}

#[test]
fn the_time_zone_is_not_a_stored_setting() {
    let root = tempfile::tempdir().unwrap();
    SqliteProfileCatalog::new(root.path())
        .set_format_region(FormatRegion::EnUs)
        .unwrap();
    let columns = registry(root.path())
        .prepare("SELECT name FROM pragma_table_info('backup_settings')")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|name| name.unwrap())
        .collect::<Vec<_>>();
    assert!(
        columns.iter().all(|name| !name.contains("zone")),
        "{columns:?}"
    );
}
