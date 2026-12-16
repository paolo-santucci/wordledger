//! Schema-4 compatibility (M4 FR-50, NFR-05): `v4-plain.zip`, written by the M3
//! build from `v4-rows.sql`, restores through the public backend, is upgraded to
//! schema 6 and keeps every legacy row byte for byte.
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
use wl_application::ProfileCatalog;
use wl_application::{BusinessStore, BusinessTx, DatasetFiles, DatasetLocation, InspectDepth};
use wl_backend_api::{
    AllocationInput, BackendError, BillableQuery, CancelToken, CashAmounts, CivilDate, ClientId,
    CreditScope, DatasetState, DocumentTarget, ExclusionReason, Execution, FinanceBackend,
    FinanceFlag, InvoiceId, InvoiceQuery, InvoiceRow, LegacyPaymentId, NewCashMovement,
    NewCreditNoteDraft, NewInvoiceDraft, OperationStage, PageRequest, PaymentId, ProgressSink,
    RecordId, RestoreAdmin, Reversal, RuleViolation, SettlementState, StageRestore, UserConfirmed,
    VoidDocument,
};
use wl_backend_local::GuiBackend;
use wl_domain::{ColumnTotals, DatasetSummary, RecordCounts};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog, sha256_hex};

const ARCHIVE_SHA256: &str = "d208771e199e70dbb2742164378fff90be8b545ed6e9d77b5f194fabf70bb55d";
const CHILD: &str = "WL_V4_COMPAT_CHILD";
/// The migrations that make a schema-4 store; none of them is ever edited.
const CHAIN_V4: [&str; 4] = [
    "0001_demo.sql",
    "0002_ledger_identity.sql",
    "0003_core_audit.sql",
    "0004_business_core.sql",
];
/// The audit rows of the archive.
const AUDITED: u64 = 15;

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

/// The business rows of the archive, hand-counted from `v4-rows.sql`.
fn archived_counts(audit_event: u64) -> RecordCounts {
    RecordCounts {
        client: 3,
        job: 5,
        invoice: 3,
        invoice_line: 6,
        payment: 3,
        allocation: 2,
        audit_event,
        ..RecordCounts::default()
    }
}

fn archived_totals() -> ColumnTotals {
    let mut totals = ColumnTotals::default();
    for (column, currency, minor) in [
        ("job.amount_minor", "EUR", 22_500),
        ("job.amount_minor", "USD", 25_050),
        ("job.amount_minor", "XBT", 700),
        ("invoice.total_minor", "EUR", 26_500),
        ("invoice.total_minor", "USD", 25_050),
        ("invoice.base_total_minor", "EUR", 49_546),
        ("invoice_line.amount_minor", "EUR", 26_500),
        ("invoice_line.amount_minor", "USD", 25_050),
        ("payment.amount_minor", "EUR", 12_000),
        ("payment.amount_minor", "USD", 5_000),
        ("payment.amount_minor", "XBT", 500),
        ("payment.fee_minor", "EUR", 150),
        ("payment.fee_minor", "XBT", 5),
        ("allocation.amount_minor", "EUR", 12_000),
        ("allocation.amount_minor", "XBT", 500),
        ("allocation.base_amount_minor", "EUR", 12_460),
    ] {
        totals.add(column, currency, minor).unwrap();
    }
    totals
}

/// Every row of every schema-4 table, quoted by SQLite, in a stable order. What
/// the upgrade only adds (audit rows, code series, ledger steps) is left out.
fn legacy_rows(database: &Path, tables: &[String]) -> Vec<String> {
    let queries: String = tables
        .iter()
        .map(|table| {
            let filter = match table.as_str() {
                "audit_event" => format!(" WHERE seq <= {AUDITED}"),
                "code_series" => " WHERE series NOT IN ('credit_note','refund','batch')".to_owned(),
                "schema_migration" => " WHERE version <= 4".to_owned(),
                _ => String::new(),
            };
            format!("SELECT '{table}';\nSELECT * FROM {table}{filter} ORDER BY 1;\n")
        })
        .collect();
    sqlite3(database, &format!(".mode quote\n{queries}"))
}

#[test]
fn the_m3_archive_restores_reconciled_and_keeps_every_legacy_row() {
    isolated(
        "the_m3_archive_restores_reconciled_and_keeps_every_legacy_row",
        || {
            let archive = repository("tests/fixtures/archives/v4-plain.zip");
            let original = fs::read(&archive).unwrap();
            assert_eq!(sha256_hex(&original), ARCHIVE_SHA256);
            let directory = tempfile::tempdir().unwrap();
            let source = DatasetLocation::new(directory.path()).database();
            let mut build: String = CHAIN_V4
                .iter()
                .map(|name| script(&format!("crates/persistence/migrations/{name}")))
                .collect();
            build.push_str(&script("tests/fixtures/schema/v4-rows.sql"));
            sqlite3(&source, &build);
            let tables = sqlite3(
                &source,
                "SELECT name FROM sqlite_schema WHERE type = 'table'
                    AND name NOT LIKE 'sqlite~_%' ESCAPE '~' ORDER BY name;",
            );
            assert_eq!(tables.len(), 31);
            let profile = Profile(format!("v4-compat-{}", std::process::id()));
            let gui = GuiBackend::open_profile(&profile.0).unwrap();

            let request = StageRestore {
                archive: archive.clone(),
                identity: None,
            };
            let staged = gui
                .stage_restore(request, &Quiet, &CancelToken::default())
                .unwrap();
            gui.activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
                .unwrap();

            assert_eq!(staged.schema_version, 4);
            assert_eq!(staged.summary.counts, archived_counts(AUDITED));
            assert_eq!(staged.summary.totals, archived_totals());
            assert_eq!(staged.summary.unknown_values, 7);
            assert_eq!(profile.state(), DatasetState::Ready { schema: 6 });
            let restored = profile.summary();
            assert_eq!(
                restored.counts,
                archived_counts(restored.counts.audit_event)
            );
            assert_eq!(restored.totals, staged.summary.totals);
            assert_eq!(restored.unknown_values, staged.summary.unknown_values);
            assert_eq!(
                legacy_rows(&profile.database(), &tables),
                legacy_rows(&source, &tables)
            );
            let audited = "SELECT count(*) FROM audit_event WHERE action = 'schema.migrate';";
            assert_eq!(sqlite3(&profile.database(), audited), ["1"]);
            // The archive holds no file, so the upgrade registers no blob.
            let blobs = "SELECT count(*) FROM blob;";
            assert_eq!(sqlite3(&profile.database(), blobs), ["0"]);
            assert_eq!(fs::read(&archive).unwrap(), original);
        },
    );
}

/// Restores the archive into `profile` and returns the backend over it.
fn restore(profile: &Profile) -> GuiBackend {
    let gui = GuiBackend::open_profile(&profile.0).unwrap();
    let request = StageRestore {
        archive: repository("tests/fixtures/archives/v4-plain.zip"),
        identity: None,
    };
    let staged = gui
        .stage_restore(request, &Quiet, &CancelToken::default())
        .unwrap();
    gui.activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
        .unwrap();
    gui
}

/// The invoice list row of the legacy invoice `code`.
fn listed(gui: &GuiBackend, code: &str) -> InvoiceRow {
    let page = gui.list_invoices(&InvoiceQuery::default(), &PageRequest::default());
    let rows = page.unwrap().rows;
    let found = rows
        .into_iter()
        .find(|row| row.id.code.as_deref() == Some(code));
    found.unwrap_or_else(|| panic!("{code} is not listed"))
}

fn refused(rule: RuleViolation) -> Result<(), BackendError> {
    Err(BackendError::Rule(rule))
}

#[test]
fn restored_legacy_invoices_are_flagged_and_a_paid_status_reads_settled() {
    isolated(
        "restored_legacy_invoices_are_flagged_and_a_paid_status_reads_settled",
        || {
            use FinanceFlag as Flag;
            let profile = Profile(format!("v4-flags-{}", std::process::id()));
            let gui = restore(&profile);

            let [paid, rebilled, disputed] =
                ["IV-000001", "IV-000002", "IV-000003"].map(|code| listed(&gui, code));

            assert_eq!(
                paid.flags,
                [
                    Flag::LegacyRecord,
                    Flag::LegacyPaidStatus,
                    Flag::DuplicateBilling
                ]
            );
            assert_eq!(
                rebilled.flags,
                [
                    Flag::LegacyRecord,
                    Flag::DuplicateBilling,
                    Flag::BilledWhileCancelled
                ]
            );
            assert_eq!(disputed.flags, [Flag::LegacyRecord, Flag::UnknownCode]);
            assert_eq!(paid.settlement, Some(SettlementState::Settled));
            assert_eq!(rebilled.settlement, None);
        },
    );
}

/// A new EUR payment of the first client that names a legacy invoice.
fn payment_of(client: ClientId, invoice: InvoiceId) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: "EUR".into(),
        date: date(),
        amounts: CashAmounts::Gross("1.00".into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: vec![AllocationInput {
            document: DocumentTarget::Invoice(invoice),
            document_amount: "1.00".into(),
            cash_amount: None,
            effective_on: None,
        }],
    }
}

/// After the restored invoice dates, and never after today.
fn date() -> CivilDate {
    CivilDate::parse("2026-12-01").unwrap()
}

#[test]
fn every_write_on_a_legacy_record_is_refused_and_changes_nothing() {
    isolated(
        "every_write_on_a_legacy_record_is_refused_and_changes_nothing",
        || {
            let profile = Profile(format!("v4-writes-{}", std::process::id()));
            let gui = restore(&profile);
            let row = listed(&gui, "IV-000001");
            let invoice = InvoiceId(row.id.id);
            let before = profile.summary();
            let void = VoidDocument {
                voided_on: date(),
                reason: "Synthetic".into(),
            };
            let credit = NewCreditNoteDraft {
                invoice,
                scope: CreditScope::Remainder,
                notes: None,
            };
            // `f0…01`, PM-000001 of `v4-rows.sql`.
            let mut id = [0; 16];
            (id[0], id[15]) = (0xf0, 1);
            let id = RecordId::from_bytes(id);
            let payment = gui.legacy_payment(LegacyPaymentId(id)).unwrap();
            let reversal = Reversal {
                effective_on: date(),
                reason: "Synthetic".into(),
            };

            let voided = gui.void_invoice(invoice, row.revision, &void, Execution::DryRun);
            let discarded = gui.discard_invoice_draft(invoice, row.revision);
            let credited = gui.create_credit_note_draft(&credit, None);
            let allocated =
                gui.record_payment(&payment_of(row.client, invoice), None, Execution::DryRun);
            let reversed = gui.reverse_payment(
                PaymentId(id),
                payment.revision,
                &reversal,
                Execution::DryRun,
            );

            let read_only = refused(RuleViolation::LegacyReadOnly);
            assert_eq!(voided.map(drop), read_only, "void");
            assert_eq!(discarded.map(drop), read_only, "discard");
            assert_eq!(credited.map(drop), read_only, "credit");
            assert_eq!(allocated.map(drop), read_only, "allocation");
            assert_eq!(reversed.map(drop), read_only, "reversal");
            assert_eq!(profile.summary(), before);
        },
    );
}

#[test]
fn a_job_billed_before_the_upgrade_cannot_be_billed_again() {
    isolated(
        "a_job_billed_before_the_upgrade_cannot_be_billed_again",
        || {
            let profile = Profile(format!("v4-billed-{}", std::process::id()));
            let gui = restore(&profile);
            let client = listed(&gui, "IV-000001").client;
            let query = BillableQuery {
                client: Some(client),
                include_excluded: true,
                ..BillableQuery::default()
            };
            let jobs = gui
                .billable_jobs(&query, &PageRequest::default())
                .unwrap()
                .rows;
            let job = |code: &str| jobs.iter().find(|job| job.code == code).unwrap();
            let before = profile.summary();

            assert_eq!(job("JB-000001").reason, Some(ExclusionReason::LegacyBilled));
            assert_eq!(job("JB-000002").reason, Some(ExclusionReason::Cancelled));
            assert_eq!(job("JB-000005").reason, None);
            let draft = NewInvoiceDraft {
                client,
                currency: "EUR".into(),
                jobs: vec![job("JB-000001").job],
                components: Vec::new(),
                notes: None,
                due_on: None,
            };
            let drafted = gui.create_invoice_draft(&draft, None);
            assert_eq!(drafted.map(drop), refused(RuleViolation::JobLegacyBilled));
            assert_eq!(profile.summary(), before);
        },
    );
}
