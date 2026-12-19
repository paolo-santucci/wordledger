//! The table-catalogue guard (NFR-M6-09, FR-08, FR-25; EC-59) and the export of
//! the schema-7 tables. Every table of the live schema must be counted, exported
//! and listed in the bulk-load emptiness check, or be named here as exempt. A new
//! table that none of them knows fails the guard naming the table. Synthetic data only.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::Connection;
use wl_application::{AuditActor, DatasetFiles, DatasetLocation, NewDatasetInfo};
use wl_domain::{RecordCounts, RecordId, UtcTimestamp};
use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles};

/// The text of the emptiness check, which is private to the crate.
const BULK_LOAD: &str = include_str!("../src/bulk_load.rs");

/// Tables that hold no business rows: store identity, the ledger, the content
/// registry and settings. They are exported but neither counted nor required empty.
const INFRASTRUCTURE: [&str; 6] = [
    "blob",
    "business_setting",
    "code_series",
    "dataset_info",
    "demo",
    "schema_migration",
];
/// Allocated codes can never be issued again, so they are required empty without being counted.
const UNCOUNTED: &str = "code_allocation";
/// The audit trail of the store itself is counted but is never empty.
const NOT_REQUIRED_EMPTY: &str = "audit_event";

/// The schema-7 columns that hold JSON text, exported as is.
const JSON_TEXT: [(&str, &str); 4] = [
    ("act_proposal", "payload"),
    ("ui_saved_view", "definition"),
    ("imp_run", "mapping"),
    ("act_proposal", "plan"),
];

fn counted() -> BTreeSet<String> {
    let counts = serde_json::to_value(RecordCounts::default()).unwrap();
    counts.as_object().unwrap().keys().cloned().collect()
}

/// The tables the bulk load requires empty, read from the list itself.
fn must_be_empty() -> BTreeSet<String> {
    let list = BULK_LOAD
        .split("const MUST_BE_EMPTY")
        .nth(1)
        .and_then(|rest| rest.split("];").next())
        .expect("MUST_BE_EMPTY is in bulk_load.rs");
    list.lines()
        .filter_map(|line| line.split("FROM ").nth(1))
        .filter_map(|rest| rest.split(')').next())
        .map(str::to_owned)
        .collect()
}

fn tables_of(database: &Path) -> BTreeSet<String> {
    let connection = Connection::open(database).unwrap();
    let mut statement = connection
        .prepare(
            "SELECT name FROM sqlite_master
              WHERE type = 'table' AND name NOT LIKE 'sqlite~_%' ESCAPE '~'",
        )
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// Every way the tables of `present` escape the three catalogues, naming the table.
fn gaps(
    present: &BTreeSet<String>,
    counted: &BTreeSet<String>,
    exported: &BTreeSet<String>,
    empty: &BTreeSet<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    for table in present {
        let name = table.as_str();
        let infrastructure = INFRASTRUCTURE.contains(&name);
        if !infrastructure && name != UNCOUNTED && !counted.contains(name) {
            found.push(format!("{name}: not in the counted catalogue"));
        }
        if !exported.contains(name) {
            found.push(format!("{name}: not in the export list"));
        }
        if !infrastructure && name != NOT_REQUIRED_EMPTY && !empty.contains(name) {
            found.push(format!("{name}: not in MUST_BE_EMPTY"));
        }
    }
    found
}

struct Store {
    directory: tempfile::TempDir,
    live: DatasetLocation,
}

impl Store {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        for name in ["live", "tree/database"] {
            fs::create_dir_all(directory.path().join(name)).unwrap();
        }
        let live = DatasetLocation::new(directory.path().join("live"));
        let info = NewDatasetInfo {
            lineage_id: RecordId::parse("0123456789abcdef0123456789abcdef").unwrap(),
            synthetic: true,
            created_at: UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap(),
            created_by_version: "0.1.0".to_owned(),
            actor: AuditActor::Diagnostics,
        };
        SqliteDatasetFiles.create(&live, info).unwrap();
        Self { directory, live }
    }

    fn change_live(&self, sql: &str) {
        Connection::open(self.live.database())
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }

    fn tree(&self) -> PathBuf {
        self.directory.path().join("tree")
    }

    fn staged(&self) -> DatasetLocation {
        DatasetLocation::new(self.tree().join("database"))
    }

    fn export(&self) -> wl_application::ExportReport {
        SqliteDatasetFiles
            .snapshot(&self.live, &self.staged().database())
            .unwrap();
        SqliteDatasetFiles
            .export(&self.staged().database(), &self.tree(), SUPPORTED_SCHEMA)
            .unwrap()
    }

    fn exported_tables(&self) -> BTreeSet<String> {
        let csv = self.tree().join("export/csv");
        fs::read_dir(csv)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| name.strip_suffix(".csv").map(str::to_owned))
            .collect()
    }
}

#[test]
fn m6_catalogue_guard_passes_on_the_real_schema() {
    let store = Store::new();
    store.export();

    let found = gaps(
        &tables_of(&store.live.database()),
        &counted(),
        &store.exported_tables(),
        &must_be_empty(),
    );

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn m6_catalogue_guard_fails_naming_a_seeded_extra_table() {
    let store = Store::new();
    store.export();
    store.change_live("CREATE TABLE zz_test(id TEXT PRIMARY KEY) STRICT");

    let found = gaps(
        &tables_of(&store.live.database()),
        &counted(),
        &store.exported_tables(),
        &must_be_empty(),
    );

    assert_eq!(
        found,
        [
            "zz_test: not in the counted catalogue",
            "zz_test: not in the export list",
            "zz_test: not in MUST_BE_EMPTY",
        ]
    );
}

#[test]
fn m6_catalogue_guard_reads_every_catalogue_in_full() {
    let store = Store::new();
    store.export();
    let tables = tables_of(&store.live.database());

    assert_eq!(tables.len(), 87);
    assert_eq!(store.exported_tables(), tables);
    assert_eq!(counted().len(), 80);
    assert_eq!(must_be_empty().len(), 80);
}

const PROPOSAL: &str = "INSERT INTO act_proposal(id, kind, payload, payload_sha256, plan,
        plan_sha256, source, source_policy_revision, origin_instance, idempotency_key, state,
        created_at, expires_at)
    VALUES ('11111111111111111111111111111111', 'payment.record',
        '{\"amount\":\"12.50\",\"note\":\"a,b\"}', '0000000000000000000000000000000000000000000000000000000000000001',
        '{\"steps\":[]}', '0000000000000000000000000000000000000000000000000000000000000002',
        'mcp', 1, 'instance', 'key-1', 'prepared', '2027-03-01T10:00:00.000Z',
        '2027-03-02T10:00:00.000Z')";

fn csv_rows(path: &Path) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_path(path)
        .unwrap()
        .records()
        .map(|record| record.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

#[test]
fn fr_arch_06_export_new_tables() {
    let store = Store::new();
    store.change_live(PROPOSAL);

    let report = store.export();

    let rows = csv_rows(&store.tree().join("export/csv/act_proposal.csv"));
    assert_eq!(rows.len(), 2);
    let payload = rows[0].iter().position(|name| name == "payload").unwrap();
    assert_eq!(rows[1][payload], r#"{"amount":"12.50","note":"a,b"}"#);
    assert_eq!(report.summary.counts.act_proposal, 1);
    let verified = SqliteDatasetFiles
        .verify_staged(&store.staged(), &report.summary, SUPPORTED_SCHEMA)
        .unwrap();
    assert_eq!(verified.schema_version, SUPPORTED_SCHEMA);
}

#[test]
fn every_schema_7_table_exports_a_csv_with_its_json_columns() {
    let store = Store::new();
    store.export();

    for (table, column) in JSON_TEXT {
        let rows = csv_rows(&store.tree().join(format!("export/csv/{table}.csv")));
        assert!(
            rows[0].iter().any(|name| name == column),
            "{table}.{column}"
        );
    }
}
