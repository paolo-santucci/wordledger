//! Schema-3 compatibility (FR-38, FR-39): characterization of the committed
//! fixtures. `v3-rows.sql` is loaded with the `sqlite3` tool that recovery
//! already requires; `v3-plain.zip` was written by the M2 build and is restored
//! through the public backend.
//!
//! The restore runs in a child of this test binary with its own
//! `XDG_DATA_HOME`. Where that is not honoured, the development profile it made
//! is removed at the end.

#[path = "support/issuing.rs"]
mod issuing;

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
    AddDestination, BackendError, BackupAdmin, CancelToken, CivilDate, CivilDateTime, CrmBackend,
    DatasetAdmin, DatasetState, DestinationKind, DocumentKind, Execution, FinanceBackend,
    FinanceFlag, FinanceSettingsAdmin, InvoiceDetail, InvoiceId, InvoiceQuery, IssueInvoice,
    ItemPricing, NewClient, NewInvoiceDraft, NewJob, NumberingInput, OperationStage, Outcome,
    PageRequest, PartyKind, PreOperationBackup, PricingMode, ProgressSink, RateChoice, ResetPeriod,
    RestoreAdmin, RuleViolation, StageRestore, UserConfirmed, VoidDocument, WorkBackend,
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
        // REG-9: the staged copy was migrated and verified at 5.
        assert_eq!(
            profile.state(),
            DatasetState::Ready { schema: 7 },
            "the restored copy"
        );
        assert_eq!(fs::read(&archive).unwrap(), original);
        assert_eq!(
            sqlite3(&profile.database(), "SELECT sha256, byte_len FROM blob;"),
            sqlite3(
                &profile.database(),
                "SELECT DISTINCT sha256, byte_len FROM file;"
            )
        );
        assert_legacy_invoices_are_read_only(&gui, &profile);
    });
}

/// An issued-invoice plan for a new client and job of the restored dataset.
fn planned_issue(gui: &GuiBackend) -> impl Fn() -> Result<Outcome<InvoiceDetail>, BackendError> {
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic".into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    let client = gui.create_client(&client, None).unwrap().id;
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("EUR".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("100.00".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        document: issuing::options(),
        issue_on: CivilDate::parse("2026-01-10").unwrap(),
        due_on: None,
        rate: None,
    };
    move || {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            Execution::DryRun,
            &wl_backend_api::CancelToken::default(),
        )
    }
}

#[test]
fn fr_fin_03_a_legacy_code_is_kept_and_no_new_number_collides_with_it() {
    isolated(
        "fr_fin_03_a_legacy_code_is_kept_and_no_new_number_collides_with_it",
        || {
            let archive = repository("tests/fixtures/archives/v3-plain.zip");
            let profile = Profile(format!("v3-numbering-{}", std::process::id()));
            let gui = GuiBackend::open_profile(&profile.0).unwrap();
            let request = StageRestore {
                archive,
                identity: None,
            };
            let staged = gui
                .stage_restore(request, &Quiet, &CancelToken::default())
                .unwrap();
            gui.activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
                .unwrap();
            let legacy = || {
                let database = profile.database();
                sqlite3(&database, "SELECT code FROM invoice ORDER BY code;")
            };
            let codes = legacy();
            assert_eq!(codes, ["IV-000001", "IV-000002"]);
            let like_the_codes = NumberingInput {
                kind: DocumentKind::Invoice,
                client: None,
                prefix: "IV-".into(),
                suffix: String::new(),
                min_digits: 6,
                reset: ResetPeriod::Never,
            };
            let defined = gui.define_numbering(&like_the_codes).unwrap();
            issuing::ready(&gui);
            let issue = planned_issue(&gui);

            let refused = issue().map(drop);

            let collision = BackendError::Rule(RuleViolation::NumberCollision);
            assert_eq!(refused, Err(collision));
            assert_eq!(legacy(), codes);
            let other = NumberingInput {
                prefix: "WL-".into(),
                ..like_the_codes
            };
            let (id, revision) = (defined.id.unwrap(), defined.revision.unwrap());
            gui.update_numbering(id, revision, &other).unwrap();
            assert!(issue().is_ok(), "another prefix is free");
        },
    );
}

/// FR-50: each schema-3 invoice is listed as a legacy record and refuses a void.
fn assert_legacy_invoices_are_read_only(gui: &GuiBackend, profile: &Profile) {
    let before = profile.summary();
    let page = gui.list_invoices(&InvoiceQuery::default(), &PageRequest::default());
    let rows = page.unwrap().rows;
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert!(row.flags.contains(&FinanceFlag::LegacyRecord), "{row:?}");
        let void = VoidDocument {
            voided_on: CivilDate::parse("2026-12-01").unwrap(),
            reason: "Synthetic".to_owned(),
        };
        let id = InvoiceId(row.id.id);
        let voided = gui.void_invoice(id, row.revision, &void, Execution::DryRun);
        let read_only = BackendError::Rule(RuleViolation::LegacyReadOnly);
        assert_eq!(voided.map(drop), Err(read_only));
    }
    assert_eq!(profile.summary(), before);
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
                "code_series" => {
                    " WHERE series NOT IN ('project','quote','credit_note','refund','batch')"
                }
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

            assert_eq!((report.from, report.to), (3, 7));
            assert!(matches!(
                report.pre_operation,
                PreOperationBackup::Archive(_)
            ));
            assert_eq!(profile.state(), DatasetState::Ready { schema: 7 });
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
