//! Schema-3 compatibility (FR-38, FR-39): characterization of the committed
//! fixtures. `v3-rows.sql` is loaded with the `sqlite3` tool that recovery
//! already requires; `v3-plain.zip` was written by the M2 build and is restored
//! through the public backend.
//!
//! The restore runs in a child of this test binary with its own
//! `XDG_DATA_HOME`. Where that is not honoured, the development profile it made
//! is removed at the end.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use wl_application::{
    BusinessStore, BusinessTx, DatasetFiles, DatasetLocation, InspectDepth, ProfileCatalog,
};
use wl_backend_api::{
    AddDestination, BackendError, BackupAdmin, CancelToken, DatasetAdmin, DatasetState,
    DestinationKind, OperationStage, PreOperationBackup, ProgressSink, RestoreAdmin, StageRestore,
    UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_domain::{ColumnTotals, DatasetSummary, RecordCounts};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog, sha256_hex};

const ARCHIVE_SHA256: &str = "9078c89369172708c72866763e4d2129b060ec6a01b653aaea77a942a9bd4d0b";
const CHILD: &str = "WL_V3_COMPAT_CHILD";
/// The migrations that make a schema-3 store; none of them is ever edited.
const CHAIN_V3: [&str; 3] = [
    "0001_demo.sql",
    "0002_ledger_identity.sql",
    "0003_core_audit.sql",
];

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn script(path: &str) -> String {
    let path = repository(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// What the `sqlite3` tool prints for `input` run against `database`.
fn sqlite3(database: &Path, input: &str) -> Vec<String> {
    let mut child = Command::new("sqlite3")
        .arg("-bail")
        .arg(database)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("sqlite3 is missing");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "sqlite3: {errors}");
    let printed = String::from_utf8(output.stdout).unwrap();
    printed.lines().map(str::to_owned).collect()
}

/// The stored bytes of one column, in the order of `key`, as hexadecimal.
fn stored(database: &Path, table: &str, column: &str, key: &str) -> Vec<String> {
    let query = format!("SELECT hex({column}) FROM {table} ORDER BY {key};");
    sqlite3(database, &query)
}

fn hex(values: &[&str]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.bytes().map(|byte| format!("{byte:02X}")).collect())
        .collect()
}

#[test]
fn v3_rows_load_as_a_schema_3_store() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let database = location.database();
    let mut build: String = CHAIN_V3
        .iter()
        .map(|name| script(&format!("crates/persistence/migrations/{name}")))
        .collect();
    build.push_str(&script("tests/fixtures/schema/v3-rows.sql"));
    sqlite3(&database, &build);

    let state = SqliteDatasetFiles.inspect(&location, InspectDepth::Startup);

    // A later build reports the same version as one to upgrade.
    assert!(
        matches!(
            state,
            Ok(DatasetState::Ready { schema: 3 } | DatasetState::UpgradeRequired { found: 3, .. })
        ),
        "{state:?}"
    );
    for (table, rows) in [
        ("demo", 1),
        ("schema_migration", 3),
        ("dataset_info", 1),
        ("code_series", 4),
        ("code_allocation", 11),
        ("client", 3),
        ("job", 4),
        ("invoice", 2),
        ("invoice_line", 3),
        ("payment", 2),
        ("allocation", 2),
        ("file", 1),
        ("audit_event", 12),
    ] {
        let counted = sqlite3(&database, &format!("SELECT count(*) FROM {table};"));
        assert_eq!(counted, [rows.to_string()], "{table}");
    }
    assert_eq!(
        stored(&database, "client", "default_currency", "code"),
        hex(&["EUR", "USD", "ZZZ"])
    );
    assert_eq!(
        stored(&database, "job", "status", "code"),
        hex(&["open", "delivered", "on_hold", "in-r\u{e9}vision "])
    );
    assert_eq!(
        stored(&database, "job", "currency", "code"),
        hex(&["EUR", "JPY", "USD", "XBT"])
    );
    assert_eq!(
        stored(&database, "invoice", "status", "code"),
        hex(&["issued", "Disputed"])
    );
    assert_eq!(
        stored(&database, "payment", "currency", "code"),
        hex(&["EUR", "XBT"])
    );
    assert_eq!(
        stored(&database, "payment", "fee_kind", "code"),
        hex(&["bank", "crypto"])
    );
}

/// A development profile that no other run uses, removed with all it holds.
struct Profile(String);

impl Profile {
    fn root(&self) -> PathBuf {
        wl_platform::development_profile_dir(&self.0).unwrap()
    }

    fn database(&self) -> PathBuf {
        let active = SqliteProfileCatalog::new(self.root()).active();
        active.unwrap().unwrap().location.database()
    }

    fn state(&self) -> DatasetState {
        let database = self.database();
        let location = DatasetLocation::new(database.parent().unwrap());
        SqliteDatasetFiles
            .inspect(&location, InspectDepth::Startup)
            .unwrap()
    }

    fn summary(&self) -> DatasetSummary {
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(self.root()));
        store.read(|tx| tx.summary()).unwrap()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // Best effort: only synthetic data can be left.
        let _ = fs::remove_dir_all(self.root());
    }
}

/// Runs `body` in a child of this test binary with a data directory of its own.
fn isolated(test: &str, body: impl FnOnce()) {
    if env::var_os(CHILD).is_some() {
        return body();
    }
    let data = tempfile::tempdir().unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, "1")
        .env("XDG_DATA_HOME", data.path())
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}

/// The business rows of `v3-plain.zip`; its audit trail grows with each step.
fn archived_counts(audit_event: u64) -> RecordCounts {
    RecordCounts {
        client: 3,
        job: 4,
        invoice: 2,
        invoice_line: 3,
        payment: 2,
        allocation: 2,
        file: 1,
        audit_event,
        ..RecordCounts::default()
    }
}

fn archived_totals() -> ColumnTotals {
    let mut totals = ColumnTotals::default();
    for (column, currency, minor) in [
        ("job.amount_minor", "EUR", 12_000),
        ("job.amount_minor", "JPY", 4_500),
        ("job.amount_minor", "USD", 25_050),
        ("job.amount_minor", "XBT", 700),
        ("invoice.total_minor", "EUR", 12_000),
        ("invoice.total_minor", "USD", 25_050),
        ("invoice.base_total_minor", "EUR", 35_046),
        ("invoice_line.amount_minor", "EUR", 12_000),
        ("invoice_line.amount_minor", "USD", 25_050),
        ("payment.amount_minor", "EUR", 10_000),
        ("payment.amount_minor", "XBT", 500),
        ("payment.fee_minor", "EUR", 150),
        ("payment.fee_minor", "XBT", 5),
        ("allocation.amount_minor", "EUR", 10_000),
        ("allocation.amount_minor", "XBT", 500),
        ("allocation.base_amount_minor", "EUR", 10_460),
    ] {
        totals.add(column, currency, minor).unwrap();
    }
    totals
}

const ATTACHMENT: &[u8] = b"synthetic attachment of the schema-3 fixture\n";

#[test]
fn m2_archive_restores_on_the_m2_build() {
    isolated("m2_archive_restores_on_the_m2_build", || {
        let archive = repository("tests/fixtures/archives/v3-plain.zip");
        let original =
            fs::read(&archive).unwrap_or_else(|error| panic!("{}: {error}", archive.display()));
        assert_eq!(sha256_hex(&original), ARCHIVE_SHA256);
        let profile = Profile(format!("v3-compat-{}", std::process::id()));
        let gui = GuiBackend::open_profile(&profile.0).unwrap();

        let staged = gui
            .stage_restore(
                StageRestore {
                    archive: archive.clone(),
                    identity: None,
                },
                &Quiet,
                &CancelToken::default(),
            )
            .unwrap();
        let report = gui
            .activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
            .unwrap();

        assert_eq!(staged.schema_version, 3);
        assert!(staged.synthetic && !staged.encrypted);
        assert_eq!(report.retained_previous, None);
        let audited = staged.summary.counts.audit_event;
        assert_eq!(staged.summary.counts, archived_counts(12));
        assert_eq!(staged.summary.totals, archived_totals());
        assert_eq!(staged.summary.files.count, 1);
        assert_eq!(staged.summary.files.bytes, ATTACHMENT.len() as u64);
        assert_eq!(staged.summary.unknown_values, 8);

        let restored = profile.summary();
        // Activation, and any later migration, only add to the trail.
        assert!(restored.counts.audit_event > audited);
        assert_eq!(
            restored.counts,
            archived_counts(restored.counts.audit_event)
        );
        assert_eq!(restored.totals, staged.summary.totals);
        assert_eq!(restored.files, staged.summary.files);
        assert_eq!(restored.unknown_values, staged.summary.unknown_values);
        // REG-9: the staged copy was migrated and verified at 4.
        assert_eq!(
            profile.state(),
            DatasetState::Ready { schema: 4 },
            "the restored copy"
        );
        assert_eq!(fs::read(&archive).unwrap(), original);
    });
}

/// Every schema-3 column of every table, quoted by SQLite, in a stable order.
/// The audit trail only grows, so its archived rows are the first ones.
fn old_rows(database: &Path) -> Vec<String> {
    const COLUMNS: [(&str, &str); 13] = [
        ("allocation", "*"),
        ("audit_event", "*"),
        (
            "client",
            "id,code,display_name,default_currency,created_at,revision",
        ),
        ("code_allocation", "*"),
        ("code_series", "*"),
        ("dataset_info", "*"),
        ("demo", "*"),
        ("file", "*"),
        ("invoice", "*"),
        ("invoice_line", "*"),
        (
            "job",
            "id,code,client_id,title,status,currency,quantity,unit_price_minor,amount_minor,\
             created_at,revision",
        ),
        ("payment", "*"),
        ("schema_migration", "*"),
    ];
    let queries: String = COLUMNS
        .iter()
        .map(|(table, columns)| {
            let filter = match *table {
                "audit_event" => " WHERE seq <= 12",
                "code_series" => " WHERE series NOT IN ('project','quote')",
                "schema_migration" => " WHERE version <= 3",
                _ => "",
            };
            format!("SELECT '{table}';\nSELECT {columns} FROM {table}{filter} ORDER BY 1;\n")
        })
        .collect();
    sqlite3(database, &format!(".mode quote\n{queries}"))
}

/// Replaces the store of a new dataset with the schema-3 rows and their file.
fn make_schema_3(profile: &Profile) {
    let database = profile.database();
    for suffix in ["", "-wal", "-shm"] {
        let mut path = database.clone().into_os_string();
        path.push(suffix);
        let _ = fs::remove_file(path);
    }
    let mut build: String = CHAIN_V3
        .iter()
        .map(|name| script(&format!("crates/persistence/migrations/{name}")))
        .collect();
    build.push_str(&script("tests/fixtures/schema/v3-rows.sql"));
    sqlite3(&database, &build);
    let digest = sha256_hex(ATTACHMENT);
    let folder = database.with_file_name("files").join(&digest[..2]);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(digest), ATTACHMENT).unwrap();
}

/// REG-8: with a destination, the upgrade runs only after a verified archive of
/// the schema-3 store, and keeps every row.
#[test]
fn a_schema_3_store_is_archived_at_3_then_upgraded_keeping_every_row() {
    isolated(
        "a_schema_3_store_is_archived_at_3_then_upgraded_keeping_every_row",
        || {
            let profile = Profile(format!("v3-upgrade-{}", std::process::id()));
            let gui = GuiBackend::open_profile(&profile.0).unwrap();
            gui.create_dataset(UserConfirmed::by_owner()).unwrap();
            make_schema_3(&profile);
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("backups");
            fs::create_dir(&destination).unwrap();
            gui.add_destination(AddDestination {
                label: "synthetic".to_owned(),
                path: destination.clone(),
                kind: DestinationKind::External,
                separate_storage: UserConfirmed::by_owner(),
            })
            .unwrap();
            let revision = gui.backup_overview().unwrap().settings.revision;
            gui.set_plaintext(UserConfirmed::by_owner(), revision)
                .unwrap();
            let before = old_rows(&profile.database());
            let upgrade =
                || gui.upgrade_dataset(UserConfirmed::by_owner(), &Quiet, &CancelToken::default());

            // A destination that cannot be written leaves the store at 3.
            fs::remove_dir_all(&destination).unwrap();
            fs::write(&destination, b"not a folder").unwrap();
            assert_eq!(upgrade(), Err(BackendError::PreOperationBackupFailed));
            assert_eq!(
                profile.state(),
                DatasetState::UpgradeRequired {
                    found: 3,
                    legacy_layout: false
                }
            );
            assert_eq!(old_rows(&profile.database()), before);
            fs::remove_file(&destination).unwrap();
            fs::create_dir(&destination).unwrap();

            let report = upgrade().unwrap();

            assert_eq!((report.from, report.to), (3, 4));
            assert!(matches!(
                report.pre_operation,
                PreOperationBackup::Archive(_)
            ));
            assert_eq!(profile.state(), DatasetState::Ready { schema: 4 });
            assert_eq!(old_rows(&profile.database()), before);
            assert_eq!(
                sqlite3(
                    &profile.database(),
                    "SELECT workflow_mode FROM business_setting;"
                ),
                ["mixed"]
            );
            let archive = fs::read_dir(&destination).unwrap().next().unwrap();
            let staged = gui
                .stage_restore(
                    StageRestore {
                        archive: archive.unwrap().path(),
                        identity: None,
                    },
                    &Quiet,
                    &CancelToken::default(),
                )
                .unwrap();
            assert_eq!(staged.schema_version, 3, "a genuine schema-3 archive");
            assert_eq!(
                staged.summary.counts,
                archived_counts(staged.summary.counts.audit_event)
            );
            assert_eq!(staged.summary.totals, archived_totals());
            gui.discard_staged(staged.id).unwrap();
        },
    );
}
