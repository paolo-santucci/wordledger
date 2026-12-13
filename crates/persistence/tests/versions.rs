//! Export, summary and staged verification of a store at a named schema version
//! (FR-38, FR-39, FR-40). Synthetic data only: the committed schema-3 rows.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use rusqlite::Connection;
use wl_application::{DatasetFiles, DatasetLocation, OLDEST_ARCHIVE_SCHEMA};
use wl_backend_api::{ArchiveRejection, BackendError};
use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles};

/// The tables of the M2 build, which is schema 3.
const TABLES: [&str; 13] = [
    "allocation",
    "audit_event",
    "client",
    "code_allocation",
    "code_series",
    "dataset_info",
    "demo",
    "file",
    "invoice",
    "invoice_line",
    "job",
    "payment",
    "schema_migration",
];

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// A snapshot, in its staging tree, of a store built from the schema-3 rows.
struct Staged {
    directory: tempfile::TempDir,
}

impl Staged {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        for name in ["live", "tree/database"] {
            fs::create_dir_all(directory.path().join(name)).unwrap();
        }
        let live = DatasetLocation::new(directory.path().join("live"));
        let database = Connection::open(live.database()).unwrap();
        for script in [
            "crates/persistence/migrations/0001_demo.sql",
            "crates/persistence/migrations/0002_ledger_identity.sql",
            "crates/persistence/migrations/0003_core_audit.sql",
            "tests/fixtures/schema/v3-rows.sql",
        ] {
            let text = fs::read_to_string(repository(script)).unwrap();
            database.execute_batch(&text.replace("\r\n", "\n")).unwrap();
        }
        drop(database);
        let staged = Self { directory };
        SqliteDatasetFiles
            .snapshot(&live, &staged.location().database())
            .unwrap();
        staged
    }

    fn tree(&self) -> PathBuf {
        self.directory.path().join("tree")
    }

    fn location(&self) -> DatasetLocation {
        DatasetLocation::new(self.tree().join("database"))
    }

    fn change(&self, sql: &str) {
        let database = Connection::open(self.location().database()).unwrap();
        database.execute_batch(sql).unwrap();
    }

    /// Exports into a fresh directory, so that refusals can be repeated.
    fn export(&self, schema: u32) -> Result<wl_application::ExportReport, BackendError> {
        let out = self.tree().join(format!("out-{schema}"));
        fs::create_dir_all(&out).unwrap();
        SqliteDatasetFiles.export(&self.location().database(), &out, schema)
    }

    fn exported_tables(&self, schema: u32) -> BTreeSet<String> {
        fs::read_dir(self.tree().join(format!("out-{schema}/export/json")))
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                path.file_stem().unwrap().to_string_lossy().into_owned()
            })
            .collect()
    }
}

#[test]
fn a_schema_3_store_is_exported_and_summarised_at_its_own_version() {
    let staged = Staged::new();

    let report = staged.export(3).unwrap();

    assert_eq!(OLDEST_ARCHIVE_SCHEMA, 3);
    assert_eq!(staged.exported_tables(3), TABLES.map(str::to_owned).into());
    let counts = report.summary.counts;
    assert_eq!(
        (counts.client, counts.job, counts.invoice, counts.payment),
        (3, 4, 2, 2)
    );
    let verified = SqliteDatasetFiles
        .verify_staged(&staged.location(), &report.summary, 3)
        .unwrap();
    assert_eq!(verified.schema_version, 3);
}

#[test]
fn versions_outside_the_archive_range_are_refused() {
    let staged = Staged::new();
    let summary = staged.export(3).unwrap().summary;

    assert_eq!(staged.export(2), Err(BackendError::SchemaUpgradeRequired));
    assert_eq!(
        staged.export(SUPPORTED_SCHEMA + 1),
        Err(BackendError::SchemaTooNew)
    );
    for schema in [2, SUPPORTED_SCHEMA + 1] {
        assert_eq!(
            SqliteDatasetFiles.verify_staged(&staged.location(), &summary, schema),
            Err(BackendError::ArchiveRejected(
                ArchiveRejection::IntegrityFailed
            )),
            "{schema}"
        );
    }
}

#[test]
fn a_staged_copy_whose_ledger_is_not_the_version_prefix_is_rejected() {
    let staged = Staged::new();
    let summary = staged.export(3).unwrap().summary;
    staged.change("UPDATE schema_migration SET sha256 = hex(zeroblob(32)) WHERE version = 3");

    assert_eq!(
        SqliteDatasetFiles.verify_staged(&staged.location(), &summary, 3),
        Err(BackendError::ArchiveRejected(
            ArchiveRejection::IntegrityFailed
        ))
    );
}

#[test]
fn an_export_refuses_a_store_that_is_not_the_version_it_names() {
    let ledger = Staged::new();
    ledger.change("UPDATE schema_migration SET sha256 = hex(zeroblob(32)) WHERE version = 3");
    assert_eq!(ledger.export(3), Err(BackendError::SchemaChecksumMismatch));

    let schema = Staged::new();
    schema.change("CREATE INDEX extra ON job(title)");
    assert_eq!(schema.export(3), Err(BackendError::DatasetDamaged));

    let version = Staged::new();
    version.change("PRAGMA user_version = 2");
    assert_eq!(version.export(3), Err(BackendError::DatasetDamaged));
}
