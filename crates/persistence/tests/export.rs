//! Exports of a snapshot and verification of a staged database. Synthetic data only.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::Connection;
use serde_json::Value;
use sha2::{Digest, Sha256};
use wl_application::{
    AuditActor, DatasetFiles, DatasetLocation, ExportReport, NewDatasetInfo, SnapshotInfo,
};
use wl_backend_api::{ArchiveRejection, BackendError, Result};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles};

const TABLES: [&str; 87] = [
    "act_proposal",
    "act_proposal_target",
    "allocation",
    "audit_event",
    "blob",
    "business_setting",
    "cal_reminder",
    "client",
    "client_category",
    "client_history",
    "code_allocation",
    "code_series",
    "contact",
    "dataset_info",
    "demo",
    "doc_facts",
    "doc_issue_journal",
    "doc_issuer",
    "doc_rendition",
    "file",
    "fin_bank_fee",
    "fin_batch_item",
    "fin_batch_run",
    "fin_cash_reversal",
    "fin_component",
    "fin_credit_note",
    "fin_credit_note_line",
    "fin_document_number",
    "fin_exchange_rate",
    "fin_invoice",
    "fin_invoice_line",
    "fin_job_billing",
    "fin_numbering_counter",
    "fin_numbering_sequence",
    "fin_payment",
    "fin_rate_snapshot",
    "fin_refund",
    "fin_reversal",
    "fin_settlement",
    "fin_settlement_leg",
    "fin_share_adjustment",
    "fs_entry",
    "fs_entry_version",
    "fs_folder_template",
    "fs_incident",
    "fs_operation",
    "fs_operation_step",
    "fs_record_folder",
    "idempotency_record",
    "imp_row",
    "imp_run",
    "invoice",
    "invoice_line",
    "job",
    "job_membership_change",
    "job_special_status",
    "kb_article",
    "kb_attachment",
    "mig_id_map",
    "mig_payload",
    "mig_run",
    "mig_signoff",
    "mig_skipped",
    "mig_source_file",
    "party_channel",
    "payment",
    "price",
    "project",
    "project_special_status",
    "quote",
    "quote_item",
    "schema_migration",
    "service",
    "service_group",
    "special_status",
    "time_entry",
    "time_entry_correction",
    "time_interval",
    "time_session",
    "tpl_default",
    "tpl_legacy_source",
    "tpl_template",
    "tpl_version",
    "tpl_version_file",
    "ui_saved_view",
    "unit",
    "unit_ratio",
];
const AWKWARD: &str = "Riga \"uno\", due\r\ntre\nquattro\rcinque; 東京";
const FORMULA: &str = "=1+1";

/// Inserted directly, so that unknown codes and extreme values can be stored.
const RECORDS: &str = "
    INSERT INTO code_allocation VALUES
        ('CL-000001','client','2026-01-01T00:00:00.000Z',1),
        ('JB-000001','job','2026-01-01T00:00:00.000Z',1),
        ('IV-000001','invoice','2026-01-01T00:00:00.000Z',1),
        ('PM-000001','payment','2026-01-01T00:00:00.000Z',1);
    INSERT INTO client(id,code,display_name,default_currency,created_at,revision) VALUES ('11111111111111111111111111111111','CL-000001','=1+1','XXQ',
        '2026-01-01T00:00:00.000Z',0);
    INSERT INTO job(id,code,client_id,title,status,currency,quantity,unit_price_minor,
            amount_minor,created_at,revision) VALUES ('22222222222222222222222222222222','JB-000001',
        '11111111111111111111111111111111','',' legacy-x','EUR','1.5',
        9223372036854775807,9223372036854775807,'2026-01-01T00:00:00.000Z',0);
    INSERT INTO invoice VALUES ('33333333333333333333333333333333','IV-000001',
        '11111111111111111111111111111111','Open','EUR','2026-01-02',1200,'EUR',1200,NULL,
        '2026-01-02T00:00:00.000Z',0);
    INSERT INTO invoice_line VALUES ('44444444444444444444444444444444',
        '33333333333333333333333333333333',1,NULL,'Riga','1',1200,1200);
    INSERT INTO payment VALUES ('55555555555555555555555555555555','PM-000001',
        '11111111111111111111111111111111','EUR',1200,'2026-01-03',NULL,NULL,
        '2026-01-03T00:00:00.000Z',0);
    INSERT INTO allocation VALUES ('66666666666666666666666666666666',
        '55555555555555555555555555555555','33333333333333333333333333333333','EUR',1200,1200,
        '2026-01-03T00:00:00.000Z');
";

/// A live dataset and the staging tree holding its snapshot.
struct Staging {
    directory: tempfile::TempDir,
    live: DatasetLocation,
}

impl Staging {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        for name in ["live", "tree/database"] {
            fs::create_dir_all(directory.path().join(name)).unwrap();
        }
        let live = DatasetLocation::new(directory.path().join("live"));
        let info = NewDatasetInfo {
            lineage_id: lineage(),
            synthetic: true,
            created_at: UtcTimestamp::parse_rfc3339("2026-01-01T00:00:00.000Z").unwrap(),
            created_by_version: "0.1.0".to_owned(),
            actor: AuditActor::Diagnostics,
        };
        SqliteDatasetFiles.create(&live, info).unwrap();
        let staging = Self { directory, live };
        staging.change_live(RECORDS);
        staging.change_live(&format!(
            "UPDATE invoice_line SET description = '{AWKWARD}'"
        ));
        staging
    }

    fn change_live(&self, sql: &str) {
        change(&self.live.database(), sql);
    }

    fn tree(&self) -> PathBuf {
        self.directory.path().join("tree")
    }

    fn staged(&self) -> DatasetLocation {
        DatasetLocation::new(self.tree().join("database"))
    }

    fn snapshot(&self) -> SnapshotInfo {
        SqliteDatasetFiles
            .snapshot(&self.live, &self.staged().database())
            .unwrap()
    }

    fn export(&self) -> Result<ExportReport> {
        SqliteDatasetFiles.export(&self.staged().database(), &self.tree(), SUPPORTED_SCHEMA)
    }

    /// Snapshots and exports, so the staged database has a known summary.
    fn exported(&self) -> ExportReport {
        self.snapshot();
        self.export().unwrap()
    }

    fn json(&self, table: &str) -> Value {
        read_json(&self.tree().join(format!("export/json/{table}.json")))
    }

    fn csv(&self, table: &str) -> Vec<u8> {
        fs::read(self.tree().join(format!("export/csv/{table}.csv"))).unwrap()
    }
}

fn lineage() -> RecordId {
    RecordId::parse("0123456789abcdef0123456789abcdef").unwrap()
}

fn change(database: &Path, sql: &str) {
    let connection = Connection::open(database).unwrap();
    connection
        .execute_batch("PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON;")
        .unwrap();
    connection.execute_batch(sql).unwrap();
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn files_below(root: &Path, directory: &Path, found: &mut BTreeSet<String>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_below(root, &path, found);
        } else {
            let relative = path.strip_prefix(root).unwrap();
            found.insert(relative.to_str().unwrap().replace('\\', "/"));
        }
    }
}

fn csv_rows(bytes: &[u8]) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(bytes)
        .records()
        .map(|record| record.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

#[test]
fn export_writes_every_table_and_nothing_else() {
    let staging = Staging::new();
    staging.exported();

    let mut expected: BTreeSet<String> = [
        "database/business.sqlite",
        "schema/schema.sql",
        "schema/data-dictionary.json",
    ]
    .map(str::to_owned)
    .into();
    for table in TABLES {
        expected.insert(format!("export/json/{table}.json"));
        expected.insert(format!("export/csv/{table}.csv"));
    }
    let mut found = BTreeSet::new();
    files_below(&staging.tree(), &staging.tree(), &mut found);
    assert_eq!(found, expected);
}

#[test]
fn export_reads_the_snapshot_only() {
    let staging = Staging::new();
    let snapshot = staging.snapshot();
    staging.change_live("UPDATE client SET display_name = 'later'");

    let report = staging.export().unwrap();

    assert_eq!(staging.json("client")["rows"][0]["display_name"], FORMULA);
    assert_eq!(report.lineage_id, lineage());
    assert!(report.synthetic);
    assert_eq!(report.summary.counts.client, 1);
    assert_eq!(report.summary.unknown_values, 3);
    let bytes = fs::read(staging.staged().database()).unwrap();
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(digest, snapshot.sha256);
}

#[test]
fn json_values_are_strings_or_null_and_verbatim() {
    let staging = Staging::new();
    staging.exported();

    for table in TABLES {
        let document = staging.json(table);
        assert_eq!(document["table"], table);
        let columns = document["columns"].as_array().unwrap();
        for row in document["rows"].as_array().unwrap() {
            let row = row.as_object().unwrap();
            assert_eq!(row.len(), columns.len());
            assert!(
                row.values()
                    .all(|value| value.is_string() || value.is_null())
            );
        }
    }
    let job = &staging.json("job")["rows"][0];
    assert_eq!(job["amount_minor"], "9223372036854775807");
    assert_eq!(job["title"], "");
    assert_eq!(job["status"], " legacy-x");
    assert!(staging.json("payment")["rows"][0]["fee_kind"].is_null());
    assert_eq!(
        staging.json("invoice_line")["rows"][0]["description"],
        AWKWARD
    );
}

#[test]
fn rows_are_ordered_by_primary_key() {
    let staging = Staging::new();
    staging.change_live(
        "INSERT INTO file VALUES ('bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
            '0000000000000000000000000000000000000000000000000000000000000000',1,'t','b',
            NULL,NULL,'2026-01-01T00:00:00.000Z');
         INSERT INTO file VALUES ('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
            '0000000000000000000000000000000000000000000000000000000000000000',1,'t','a',
            NULL,NULL,'2026-01-01T00:00:00.000Z');",
    );
    staging.exported();

    assert_eq!(staging.json("file")["rows"][0]["original_name"], "a");
    assert_eq!(csv_rows(&staging.csv("file"))[2][4], "b");
}

#[test]
fn csv_is_crlf_rfc_4180_with_values_verbatim() {
    let staging = Staging::new();
    staging.exported();

    let lines = staging.csv("invoice_line");
    assert!(lines.ends_with(b"\r\n"));
    let header =
        b"id,invoice_id,line_no,job_id,description,quantity,unit_price_minor,amount_minor\r\n";
    assert!(lines.starts_with(header));
    let quoted = format!(",\"{}\",", AWKWARD.replace('"', "\"\""));
    assert!(String::from_utf8(lines.clone()).unwrap().contains(&quoted));
    assert_eq!(csv_rows(&lines)[1][4], AWKWARD);
    assert_eq!(csv_rows(&staging.csv("client"))[1][2], FORMULA);
    assert_eq!(csv_rows(&staging.csv("job"))[1][8], "9223372036854775807");
    let payment = String::from_utf8(staging.csv("payment")).unwrap();
    assert!(payment.contains(",2026-01-03,,,2026-01-03T00:00:00.000Z,0\r\n"));
}

#[test]
fn schema_and_dictionary_describe_every_column_of_the_live_schema() {
    let staging = Staging::new();
    staging.exported();

    let schema = fs::read_to_string(staging.tree().join("schema/schema.sql")).unwrap();
    assert!(!schema.contains('\r'));
    assert!(!schema.contains("sqlite_sequence"));
    assert!(schema.find("CREATE INDEX allocation_invoice") < schema.find("CREATE TABLE client"));

    let dictionary = read_json(&staging.tree().join("schema/data-dictionary.json"));
    let tables = dictionary["tables"].as_array().unwrap();
    assert_eq!(
        tables
            .iter()
            .map(|table| &table["name"])
            .collect::<Vec<_>>(),
        TABLES
    );
    let live = Connection::open(staging.live.database()).unwrap();
    for table in tables {
        let described = table["columns"].as_array().unwrap();
        let mut statement = live
            .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
            .unwrap();
        let columns: Vec<String> = statement
            .query_map([table["name"].as_str().unwrap()], |row| row.get(0))
            .unwrap()
            .map(|name| name.unwrap())
            .collect();
        let names: Vec<_> = described
            .iter()
            .map(|column| column["name"].clone())
            .collect();
        assert_eq!(names, columns);
        for entry in described.iter().chain([table]) {
            for language in ["it", "en"] {
                assert!(!entry["meaning"][language].as_str().unwrap().is_empty());
            }
        }
    }
    let columns_of = |name: &str| {
        let table = tables.iter().find(|table| table["name"] == name);
        &table.unwrap()["columns"]
    };
    let job = columns_of("job");
    assert_eq!(job[0]["nullable"], false);
    assert_eq!(job[8]["type"], "INTEGER");
    assert_eq!(job[8]["unit"], "minor currency units");
    assert_eq!(columns_of("payment")[6]["nullable"], true);
}

#[test]
fn an_undocumented_column_or_table_is_refused() {
    for sql in [
        "ALTER TABLE client ADD COLUMN nickname TEXT",
        "CREATE TABLE extra(a TEXT PRIMARY KEY) STRICT",
    ] {
        let staging = Staging::new();
        staging.change_live(sql);
        staging.snapshot();

        assert_eq!(staging.export(), Err(BackendError::DatasetDamaged), "{sql}");
    }
}

#[test]
fn export_never_overwrites() {
    let staging = Staging::new();
    staging.exported();

    assert_eq!(staging.export(), Err(BackendError::InvalidValue));
}

#[test]
fn a_sound_staged_database_is_verified_and_left_self_contained() {
    let staging = Staging::new();
    let snapshot = staging.snapshot();
    let report = staging.export().unwrap();

    let verified = SqliteDatasetFiles
        .verify_staged(&staging.staged(), &report.summary, SUPPORTED_SCHEMA)
        .unwrap();

    assert_eq!(verified, snapshot);
    let entries: Vec<_> = fs::read_dir(staging.staged().directory())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(entries, ["business.sqlite"]);
}

/// The rejection of a staged database altered after its summary was taken.
fn rejection(alter: impl FnOnce(&Path)) -> Result<SnapshotInfo> {
    let staging = Staging::new();
    let report = staging.exported();
    alter(&staging.staged().database());
    SqliteDatasetFiles.verify_staged(&staging.staged(), &report.summary, SUPPORTED_SCHEMA)
}

fn rejected(reason: ArchiveRejection) -> Result<SnapshotInfo> {
    Err(BackendError::ArchiveRejected(reason))
}

#[test]
fn each_alteration_of_a_staged_database_has_its_rejection() {
    use ArchiveRejection::{
        ForeignDataset, IntegrityFailed, ReconciliationMismatch, SchemaTooNew,
        UnsupportedFormatVersion,
    };
    let cases = [
        ("PRAGMA application_id = 7", ForeignDataset),
        ("PRAGMA user_version = 8", SchemaTooNew),
        ("PRAGMA user_version = 2", UnsupportedFormatVersion),
        ("PRAGMA journal_mode = DELETE", IntegrityFailed),
        (
            "UPDATE job SET client_id = 'ffffffffffffffffffffffffffffffff'",
            IntegrityFailed,
        ),
        ("INSERT INTO demo VALUES (2,0,0)", IntegrityFailed),
        (
            "UPDATE job SET amount_minor = amount_minor - 1",
            ReconciliationMismatch,
        ),
        ("DELETE FROM allocation", ReconciliationMismatch),
        (
            "CREATE TRIGGER t AFTER UPDATE ON client BEGIN DELETE FROM job; END",
            IntegrityFailed,
        ),
        ("CREATE VIEW v AS SELECT 1", IntegrityFailed),
        ("CREATE INDEX i ON client(display_name)", IntegrityFailed),
        ("CREATE TABLE extra(a)", IntegrityFailed),
        (
            "UPDATE schema_migration SET name = 'x' WHERE version = 3",
            IntegrityFailed,
        ),
        (
            "UPDATE schema_migration SET sha256 = replace(sha256, 'a', 'b')",
            IntegrityFailed,
        ),
        (
            "UPDATE job SET amount_minor = 0, currency = CAST(x'ff' AS TEXT)",
            IntegrityFailed,
        ),
    ];
    for (sql, reason) in cases {
        let outcome = rejection(|database| change(database, sql));

        assert_eq!(outcome, rejected(reason), "{sql}");
    }
}

#[test]
fn a_damaged_or_unreadable_staged_database_is_rejected() {
    let not_a_database = rejection(|database| fs::write(database, [b'x'; 4096]).unwrap());
    let empty = rejection(|database| fs::write(database, []).unwrap());
    let missing = rejection(|database| fs::remove_file(database).unwrap());
    let corrupt_page = rejection(|database| {
        let root: i64 = Connection::open(database)
            .unwrap()
            .query_row(
                "SELECT rootpage FROM sqlite_schema WHERE name = 'client'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let mut bytes = fs::read(database).unwrap();
        let start = usize::try_from(root - 1).unwrap() * 4096;
        bytes[start..start + 4096].fill(0xA5);
        fs::write(database, bytes).unwrap();
    });

    let integrity_failed = rejected(ArchiveRejection::IntegrityFailed);
    assert_eq!(not_a_database, integrity_failed);
    assert_eq!(missing, integrity_failed);
    assert_eq!(corrupt_page, integrity_failed);
    assert_eq!(empty, rejected(ArchiveRejection::ForeignDataset));
}
