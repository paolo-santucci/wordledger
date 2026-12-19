use crate::audit::append_audit;
use crate::error::PersistenceError;
use crate::migrations::{CHAIN, Migration, archive_schema, checksum, migrate_chain};
use crate::{
    SCHEMA_FINGERPRINT, SUPPORTED_SCHEMA, SqliteDatasetFiles, connection, schema_fingerprint,
};
use crate::{dictionary, records};
use rusqlite::{Connection, ffi};
use wl_application::{
    AuditAction, AuditActor, AuditEntry, AuditOutcome, AuditSubject, DatasetFiles, DatasetLocation,
    MigrationOutcome, NewDatasetInfo,
};
use wl_backend_api::BackendError;
use wl_domain::{RecordCounts, RecordId, UtcTimestamp};

const M1: &str = include_str!("../../../tests/fixtures/schema/m1.sql");
const WLGD: i64 = 1_464_616_772;
const NOW: &str = "2026-12-12T10:00:00.000Z";

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(NOW).unwrap()
}

fn upgrade_audit() -> AuditEntry {
    AuditEntry::succeeded(now(), AuditActor::Gui, AuditAction::SchemaMigrate)
}

fn new_info() -> NewDatasetInfo {
    NewDatasetInfo {
        lineage_id: RecordId::from_bytes([7; 16]),
        synthetic: true,
        created_at: now(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Cli,
    }
}

fn raw(location: &DatasetLocation) -> Connection {
    Connection::open(location.database()).unwrap()
}

fn v1_store() -> (tempfile::TempDir, DatasetLocation) {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let c = raw(&location);
    c.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))
        .unwrap();
    c.execute_batch(M1).unwrap();
    c.execute("UPDATE demo SET value=7, revision=3", [])
        .unwrap();
    (directory, location)
}

fn number(c: &Connection, query: &str) -> i64 {
    c.query_row(query, [], |row| row.get(0)).unwrap()
}

fn rows(c: &Connection, query: &str) -> Vec<String> {
    let mut statement = c.prepare(query).unwrap();
    let found = statement.query_map([], |row| row.get(0)).unwrap();
    found.map(Result::unwrap).collect()
}

/// Everything a rolled-back migration must leave alone.
fn identity(c: &Connection) -> (i64, i64, Vec<String>) {
    (
        number(c, "PRAGMA user_version"),
        number(c, "PRAGMA application_id"),
        rows(
            c,
            "SELECT name || coalesce(sql,'') FROM sqlite_schema ORDER BY type, name",
        ),
    )
}

const V3_ROWS: &str = include_str!("../../../tests/fixtures/schema/v3-rows.sql");
const V4_ROWS: &str = include_str!("../../../tests/fixtures/schema/v4-rows.sql");

fn v3_store() -> (tempfile::TempDir, DatasetLocation) {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let c = raw(&location);
    for step in &CHAIN[..3] {
        c.execute_batch(step.sql).unwrap();
    }
    c.execute_batch(V3_ROWS).unwrap();
    (directory, location)
}

fn chain_with(step: usize, sql: String) -> [Migration; SUPPORTED_SCHEMA as usize] {
    let mut chain = CHAIN;
    chain[step - 1].sql = sql.leak();
    chain
}

#[test]
fn chain_is_contiguous_and_starts_with_the_m1_schema() {
    let versions: Vec<u32> = CHAIN.iter().map(|step| step.version).collect();
    assert_eq!(versions, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(SUPPORTED_SCHEMA, 7);
    assert!(M1.starts_with(CHAIN[0].sql));
}

const M6_TABLES: [&str; 18] = [
    "act_proposal",
    "act_proposal_target",
    "ui_saved_view",
    "time_session",
    "time_interval",
    "time_entry",
    "time_entry_correction",
    "kb_article",
    "kb_attachment",
    "cal_reminder",
    "imp_run",
    "imp_row",
    "mig_run",
    "mig_source_file",
    "mig_id_map",
    "mig_payload",
    "mig_skipped",
    "mig_signoff",
];

/// The fingerprint of the first `schema` steps of the chain, built by plain SQL.
fn fingerprint_of_chain(schema: usize) -> String {
    let c = Connection::open_in_memory().unwrap();
    for step in &CHAIN[..schema] {
        c.execute_batch(&step.sql.replace("\r\n", "\n")).unwrap();
    }
    schema_fingerprint(&c).unwrap()
}

/// A schema-6 manifest: none of the schema-7 counters is written.
const SCHEMA_6_COUNTS_JSON: &str = concat!(
    r#"{"client":"1","job":"2","invoice":"3","invoice_line":"4","payment":"5","#,
    r#""allocation":"6","file":"7","audit_event":"8","contact":"0","party_channel":"0","#,
    r#""client_category":"0","client_history":"0","service_group":"0","service":"0","#,
    r#""unit":"0","unit_ratio":"0","price":"0","special_status":"0","project":"0","#,
    r#""quote":"0","quote_item":"0","job_special_status":"0","project_special_status":"0","#,
    r#""job_membership_change":"0","idempotency_record":"0","doc_issuer":"1"}"#,
);

#[test]
fn fr_arch_06_schema7() {
    assert_eq!(SUPPORTED_SCHEMA, 7);
    let versions: Vec<u32> = CHAIN.iter().map(|step| step.version).collect();
    assert_eq!(versions, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(CHAIN[6].name, "m6");

    // The pinned constants are the fingerprints of the chain, and the older
    // archive schemas keep theirs.
    assert_eq!(fingerprint_of_chain(7), SCHEMA_FINGERPRINT);
    for schema in 3..=7 {
        let pinned = archive_schema(schema).unwrap().fingerprint;
        assert_eq!(fingerprint_of_chain(schema as usize), pinned, "{schema}");
    }
    assert!(archive_schema(8).is_none());

    // A fresh store counts every new table as empty.
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    SqliteDatasetFiles.create(&location, new_info()).unwrap();
    let c = raw(&location);
    assert_eq!(number(&c, "PRAGMA user_version"), 7);
    assert_eq!(schema_fingerprint(&c).unwrap(), SCHEMA_FINGERPRINT);
    let summary = records::summary(&c).unwrap();
    let counts = serde_json::to_value(summary.counts).unwrap();
    for table in M6_TABLES {
        assert_eq!(counts[table], "0", "{table}");
    }

    // A manifest written at schema 6 reads the new counters as zero.
    let old: RecordCounts = serde_json::from_str(SCHEMA_6_COUNTS_JSON).unwrap();
    assert_eq!((old.client, old.audit_event, old.doc_issuer), (1, 8, 1));
    let read = serde_json::to_value(old).unwrap();
    for table in M6_TABLES {
        assert_eq!(read[table], "0", "{table}");
    }

    // Every table is counted (so the bulk load refuses a non-empty one) and
    // described, from schema 7 and not before.
    let counted = read.as_object().unwrap();
    let described7: Vec<&str> = dictionary::tables_at(7).map(|t| t.name).collect();
    let described6: Vec<&str> = dictionary::tables_at(6).map(|t| t.name).collect();
    for table in M6_TABLES {
        assert!(counted.contains_key(table), "{table} is not counted");
        assert!(described7.contains(&table), "{table} is not described");
        assert!(!described6.contains(&table), "{table} predates schema 7");
    }
    assert_eq!(described7.len(), described6.len() + M6_TABLES.len());
    let in_database: Vec<String> = rows(
        &c,
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite~_%' ESCAPE '~'
            ORDER BY name",
    );
    assert_eq!(in_database, described7);
}

#[test]
fn checksum_ignores_line_endings_only() {
    let lf = "CREATE TABLE a(x);\nSELECT 1;\n";
    assert_eq!(checksum(lf), checksum(&lf.replace('\n', "\r\n")));
    assert_ne!(checksum(lf), checksum(&lf.replace('1', "2")));
    assert_ne!(checksum(lf), checksum(&format!("{lf} ")));
    assert_eq!(checksum(lf).len(), 64);
}

#[test]
fn a_version_1_store_is_upgraded_keeping_its_demo_record() {
    let (_directory, location) = v1_store();
    let outcome = SqliteDatasetFiles
        .migrate(&location, upgrade_audit())
        .unwrap();
    assert_eq!(outcome, MigrationOutcome { from: 1, to: 7 });

    let c = raw(&location);
    assert_eq!(number(&c, "PRAGMA user_version"), 7);
    assert_eq!(number(&c, "PRAGMA application_id"), WLGD);
    assert_eq!(
        rows(
            &c,
            "SELECT version || ' ' || coalesce(applied_at,'NULL') FROM schema_migration ORDER BY version"
        ),
        [
            "1 NULL".to_string(),
            format!("2 {NOW}"),
            format!("3 {NOW}"),
            format!("4 {NOW}"),
            format!("5 {NOW}"),
            format!("6 {NOW}"),
            format!("7 {NOW}")
        ]
    );
    assert_eq!(
        rows(&c, "SELECT sha256 FROM schema_migration ORDER BY version"),
        CHAIN.map(|step| checksum(step.sql))
    );
    assert_eq!(
        rows(
            &c,
            "SELECT synthetic || ' ' || created_at || ' ' || length(lineage_id) FROM dataset_info"
        ),
        [format!("0 {NOW} 32")]
    );
    assert_eq!(
        rows(
            &c,
            "SELECT actor || ' ' || category || ' ' || action || ' ' || outcome FROM audit_event"
        ),
        ["gui maintenance schema.migrate succeeded"]
    );
    assert_eq!(schema_fingerprint(&c).unwrap(), SCHEMA_FINGERPRINT);
    assert_eq!(
        number(&c, "SELECT value * 10 + revision FROM demo WHERE id = 1"),
        73
    );
}

#[test]
fn create_builds_a_fresh_current_schema() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    SqliteDatasetFiles.create(&location, new_info()).unwrap();

    let c = raw(&location);
    assert_eq!(number(&c, "PRAGMA user_version"), 7);
    assert_eq!(number(&c, "PRAGMA application_id"), WLGD);
    assert_eq!(rows(&c, "PRAGMA journal_mode"), ["wal"]);
    assert_eq!(
        number(
            &c,
            "SELECT count(*) FROM schema_migration WHERE applied_at IS NOT NULL"
        ),
        7
    );
    assert_eq!(
        rows(
            &c,
            "SELECT lineage_id || ' ' || synthetic || ' ' || created_by_version FROM dataset_info"
        ),
        [format!("{} 1 9.9.9", "07".repeat(16))]
    );
    assert_eq!(
        rows(&c, "SELECT actor || ' ' || action FROM audit_event"),
        ["cli dataset.create"]
    );
    assert_eq!(schema_fingerprint(&c).unwrap(), SCHEMA_FINGERPRINT);
    assert_eq!(number(&c, "SELECT value + revision FROM demo"), 0);
}

#[cfg(unix)]
#[test]
fn a_created_database_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    SqliteDatasetFiles.create(&location, new_info()).unwrap();
    let mode = std::fs::metadata(location.database())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn create_refuses_an_existing_file_and_leaves_it_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    std::fs::write(location.database(), b"keep me").unwrap();
    assert_eq!(
        SqliteDatasetFiles.create(&location, new_info()),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(std::fs::read(location.database()).unwrap(), b"keep me");
}

/// Runs the migration that the parent kills at its armed fault point.
#[test]
fn migrate_until_killed() {
    let Some(directory) = std::env::var_os(crate::fault::DIRECTORY) else {
        return;
    };
    let _ = SqliteDatasetFiles.migrate(&DatasetLocation::new(directory), upgrade_audit());
}

fn kill_migration_at(point: &str, directory: &std::path::Path) {
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "migration_tests::migrate_until_killed"])
        .env(crate::fault::DIRECTORY, directory)
        .env(crate::fault::POINT, point)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let marker = directory.join(crate::fault::MARKER);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !marker.exists() && std::time::Instant::now() < deadline {
        assert_eq!(child.try_wait().unwrap(), None, "never reached {point}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(marker.exists(), "never reached {point}");
}

#[test]
fn a_kill_during_migration_leaves_the_old_schema_and_a_retry_succeeds() {
    for point in ["after-step-2", "after-step-3", "before-commit"] {
        let (directory, location) = v1_store();
        let before = identity(&raw(&location));

        kill_migration_at(point, directory.path());

        assert_eq!(identity(&raw(&location)), before, "{point}");
        let outcome = SqliteDatasetFiles.migrate(&location, upgrade_audit());
        assert_eq!(outcome.unwrap().to, SUPPORTED_SCHEMA, "{point}");
    }
}

#[test]
fn a_kill_before_commit_leaves_a_schema_3_store_that_can_be_upgraded() {
    for point in ["after-step-4", "before-commit"] {
        let (directory, location) = v3_store();
        let before = identity(&raw(&location));

        kill_migration_at(point, directory.path());

        assert_eq!(identity(&raw(&location)), before, "{point}");
        let outcome = SqliteDatasetFiles.migrate(&location, upgrade_audit());
        assert_eq!(outcome, Ok(MigrationOutcome { from: 3, to: 7 }), "{point}");
    }
}

fn v4_store() -> (tempfile::TempDir, DatasetLocation) {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let c = raw(&location);
    for step in &CHAIN[..4] {
        c.execute_batch(step.sql).unwrap();
    }
    c.execute_batch(V4_ROWS).unwrap();
    (directory, location)
}

#[test]
fn a_kill_during_migration_5_leaves_a_schema_4_store_that_can_be_upgraded() {
    for point in ["after-step-5", "before-commit"] {
        let (directory, location) = v4_store();
        let before = identity(&raw(&location));

        kill_migration_at(point, directory.path());

        assert_eq!(identity(&raw(&location)), before, "{point}");
        let outcome = SqliteDatasetFiles.migrate(&location, upgrade_audit());
        assert_eq!(outcome, Ok(MigrationOutcome { from: 4, to: 7 }), "{point}");
    }
}

#[test]
fn a_failure_inside_migration_5_leaves_version_4() {
    let (_directory, location) = v4_store();
    let before = identity(&raw(&location));
    let halfway = CHAIN[4].sql.find("CREATE TABLE fin_payment").unwrap();
    let chain = chain_with(
        5,
        format!(
            "{}INSERT INTO missing VALUES (1);",
            &CHAIN[4].sql[..halfway]
        ),
    );

    assert_eq!(
        migrate_chain(&location, &chain, upgrade_audit()),
        Err(BackendError::Storage)
    );

    assert_eq!(identity(&raw(&location)), before);
    assert_eq!(identity(&raw(&location)).0, 4);
}

/// A trigger refusal is a storage failure that says nothing about the row.
#[test]
fn a_trigger_refusal_maps_to_storage_unavailable_without_row_values() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    SqliteDatasetFiles.create(&location, new_info()).unwrap();
    let c = raw(&location);
    c.execute_batch(
        "INSERT INTO fin_rate_snapshot(id, currency, base_currency, rate, direction, rate_on,
            source, created_at) VALUES (printf('%032d', 1), 'USD', 'EUR', '7.25',
            'base_per_unit', '2027-03-01', 'entered', 'secret')",
    )
    .unwrap();

    let refused = c.execute("DELETE FROM fin_rate_snapshot", []).unwrap_err();

    let cause = PersistenceError::from(refused);
    let diagnostic = cause.to_string();
    assert_eq!(
        diagnostic,
        format!(
            "kind=Unclassified sqlite={}",
            ffi::SQLITE_CONSTRAINT_TRIGGER
        )
    );
    let error = BackendError::from(cause);
    assert_eq!(error, BackendError::Storage);
    assert_eq!(error.to_string(), "STORAGE_UNAVAILABLE");
}

#[test]
fn a_failed_step_leaves_the_store_unchanged() {
    let (_directory, location) = v1_store();
    let before = identity(&raw(&location));
    let chain = chain_with(
        3,
        format!("{}INSERT INTO missing VALUES (1);", CHAIN[2].sql),
    );
    assert_eq!(
        migrate_chain(&location, &chain, upgrade_audit()),
        Err(BackendError::Storage)
    );
    assert_eq!(identity(&raw(&location)), before);
}

#[test]
fn a_dangling_reference_is_not_committed() {
    let (_directory, location) = v1_store();
    let before = identity(&raw(&location));
    let dangling = "PRAGMA defer_foreign_keys=ON;
        INSERT INTO code_allocation VALUES ('XX-1','missing','now',1);";
    let chain = chain_with(3, format!("{}{dangling}", CHAIN[2].sql));
    assert_eq!(
        migrate_chain(&location, &chain, upgrade_audit()),
        Err(BackendError::DatasetDamaged)
    );
    assert_eq!(identity(&raw(&location)), before);
}

#[test]
fn a_full_disk_is_reported_and_rolls_back() {
    let (_directory, location) = v1_store();
    let before = identity(&raw(&location));
    let chain = chain_with(2, format!("PRAGMA max_page_count=1;{}", CHAIN[1].sql));
    assert_eq!(
        migrate_chain(&location, &chain, upgrade_audit()),
        Err(BackendError::DiskFull)
    );
    assert_eq!(identity(&raw(&location)), before);
}

#[test]
fn a_failed_creation_leaves_no_file() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path().join("absent"));
    assert!(SqliteDatasetFiles.create(&location, new_info()).is_err());
    assert!(!location.database().exists());
}

/// A schema-5 store with two file rows over one digest, of `lengths`.
fn v5_store_with_two_file_rows(lengths: [i64; 2]) -> (tempfile::TempDir, DatasetLocation) {
    let (directory, location) = v4_store();
    migrate_chain(&location, &CHAIN[..5], upgrade_audit()).unwrap();
    let c = raw(&location);
    for (index, byte_len) in lengths.into_iter().enumerate() {
        c.execute(
            "INSERT INTO file(id, sha256, byte_len, media_type, original_name, created_at)
                VALUES (printf('%032d', ?1), ?2, ?3, 'text/plain', 'a.txt', ?4)",
            (
                index as i64 + 900,
                "e".repeat(64),
                byte_len,
                format!("2027-01-0{}T00:00:00.000Z", 2 - index),
            ),
        )
        .unwrap();
    }
    (directory, location)
}

#[test]
fn fr_file_06_the_upgrade_registers_one_blob_per_digest() {
    let (_directory, location) = v5_store_with_two_file_rows([4, 4]);

    let outcome = SqliteDatasetFiles.migrate(&location, upgrade_audit());

    assert_eq!(outcome, Ok(MigrationOutcome { from: 5, to: 7 }));
    let c = raw(&location);
    let registered = "SELECT byte_len || ' ' || created_at FROM blob WHERE sha256 GLOB 'e*'";
    assert_eq!(rows(&c, registered), ["4 2027-01-01T00:00:00.000Z"]);
    assert_eq!(
        number(&c, "SELECT count(*) FROM blob"),
        number(&c, "SELECT count(DISTINCT sha256) FROM file")
    );
}

#[test]
fn fr_file_06_conflicting_blob_length_aborts() {
    let (_directory, location) = v5_store_with_two_file_rows([4, 5]);
    let before = identity(&raw(&location));

    let outcome = SqliteDatasetFiles.migrate(&location, upgrade_audit());

    assert_eq!(outcome, Err(BackendError::DatasetDamaged));
    assert_eq!(identity(&raw(&location)), before);
    assert_eq!(identity(&raw(&location)).0, 5);
}

#[test]
fn a_kill_during_migration_6_leaves_a_schema_5_store_that_can_be_upgraded() {
    for point in ["after-step-6", "after-step-7", "before-commit"] {
        let (directory, location) = v5_store_with_two_file_rows([4, 4]);
        let before = identity(&raw(&location));

        kill_migration_at(point, directory.path());

        assert_eq!(identity(&raw(&location)), before, "{point}");
        let outcome = SqliteDatasetFiles.migrate(&location, upgrade_audit());
        assert_eq!(outcome, Ok(MigrationOutcome { from: 5, to: 7 }), "{point}");
    }
}

#[test]
fn migrate_refuses_stores_it_must_not_touch() {
    let cases = [
        ("PRAGMA user_version=8", BackendError::SchemaTooNew),
        ("PRAGMA user_version=0", BackendError::DatasetForeign),
        ("PRAGMA application_id=99", BackendError::DatasetForeign),
    ];
    for (change, expected) in cases {
        let (_directory, location) = v1_store();
        raw(&location).execute_batch(change).unwrap();
        let before = identity(&raw(&location));
        assert_eq!(
            SqliteDatasetFiles.migrate(&location, upgrade_audit()),
            Err(expected),
            "{change}"
        );
        assert_eq!(identity(&raw(&location)), before, "{change}");
    }
    let (_directory, location) = v1_store();
    SqliteDatasetFiles
        .migrate(&location, upgrade_audit())
        .unwrap();
    assert_eq!(
        SqliteDatasetFiles.migrate(&location, upgrade_audit()),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn a_tampered_ledger_blocks_further_steps() {
    // A version 2 store whose ledger does not match the embedded chain.
    let (_directory, location) = v1_store();
    let c = raw(&location);
    c.execute_batch(CHAIN[1].sql).unwrap();
    for step in &CHAIN[..2] {
        c.execute(
            "INSERT INTO schema_migration VALUES (?1, ?2, ?3, NULL)",
            (step.version, step.name, "0".repeat(64)),
        )
        .unwrap();
    }
    c.execute_batch("PRAGMA user_version=2").unwrap();
    assert_eq!(
        SqliteDatasetFiles.migrate(&location, upgrade_audit()),
        Err(BackendError::SchemaChecksumMismatch)
    );
}

#[test]
fn every_connection_has_foreign_keys_and_the_busy_timeout() {
    let (_directory, location) = v1_store();
    for (access, synchronous) in [
        (connection::Access::ReadOnly, None),
        (connection::Access::Write, Some(2)),
    ] {
        let c = connection::open(&location.database(), access).unwrap();
        assert_eq!(number(&c, "PRAGMA foreign_keys"), 1);
        assert_eq!(number(&c, "PRAGMA busy_timeout"), 3_000);
        if let Some(expected) = synchronous {
            assert_eq!(number(&c, "PRAGMA synchronous"), expected);
        }
    }
}

#[test]
fn a_file_that_is_not_a_database_is_damaged() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    std::fs::write(location.database(), [b'x'; 4096]).unwrap();
    assert_eq!(
        SqliteDatasetFiles.migrate(&location, upgrade_audit()),
        Err(BackendError::DatasetDamaged)
    );
}

fn sqlite_failure(code: i32) -> PersistenceError {
    rusqlite::Error::SqliteFailure(
        ffi::Error::new(code),
        Some("SELECT secret FROM /home/x".into()),
    )
    .into()
}

#[test]
fn sqlite_and_io_causes_map_to_closed_errors_without_details() {
    let cases = [
        (ffi::SQLITE_FULL, BackendError::DiskFull),
        (ffi::SQLITE_PERM, BackendError::PermissionDenied),
        (ffi::SQLITE_READONLY, BackendError::PermissionDenied),
        (ffi::SQLITE_BUSY, BackendError::Busy),
        (ffi::SQLITE_LOCKED, BackendError::Busy),
        (ffi::SQLITE_CORRUPT, BackendError::DatasetDamaged),
        (ffi::SQLITE_NOTADB, BackendError::DatasetDamaged),
        (ffi::SQLITE_ERROR, BackendError::Storage),
    ];
    for (code, expected) in cases {
        let cause = sqlite_failure(code);
        let diagnostic = cause.to_string();
        assert!(
            diagnostic.ends_with(&format!("sqlite={code}")),
            "{diagnostic}"
        );
        assert!(!diagnostic.contains("secret") && !diagnostic.contains('/'));
        assert_eq!(BackendError::from(cause), expected, "{code}");
    }
    use std::io::{Error, ErrorKind};
    for (kind, expected) in [
        (ErrorKind::StorageFull, BackendError::DiskFull),
        (ErrorKind::PermissionDenied, BackendError::PermissionDenied),
        (ErrorKind::Other, BackendError::Storage),
    ] {
        assert_eq!(
            BackendError::from(PersistenceError::from(Error::from(kind))),
            expected
        );
    }
}

#[test]
fn audit_rows_keep_their_fields_and_never_reuse_a_sequence() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    SqliteDatasetFiles.create(&location, new_info()).unwrap();
    let c = raw(&location);
    let entry = AuditEntry {
        occurred_at: now(),
        actor: AuditActor::Mcp,
        action: AuditAction::DemoIncrement,
        subject: Some(AuditSubject {
            kind: "client",
            id: RecordId::from_bytes([1; 16]),
        }),
        outcome: AuditOutcome::Refused,
        detail_code: Some("ACCESS_DENIED"),
    };
    let first = append_audit(&c, &entry).unwrap();
    assert_eq!(
        rows(
            &c,
            "SELECT concat_ws('|', occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code) FROM audit_event WHERE seq = 2"
        ),
        [format!(
            "{NOW}|mcp|business|demo.increment|client|{}|refused|ACCESS_DENIED",
            "01".repeat(16)
        )]
    );
    c.execute("DELETE FROM audit_event", []).unwrap();
    assert!(append_audit(&c, &entry).unwrap() > first);
}
