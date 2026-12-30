//! FR-MIG-01 and FR-MIG-02 through the composed backends: the TO3000 inventory,
//! dry run, staging and report (FR-90, FR-91, FR-93, FR-95, FR-96; NFR-M6-12).
//!
//! The oracle is tests/fixtures/to3000/expected.json, written by hand; nothing
//! here recomputes a posted amount with the code under test. The sources are
//! made read-only on disk where the platform allows it, so a write through any
//! handle the backend opens would fail the run.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use profile::{Profile, isolated};
use serde_json::{Value, json};
use wl_application::{DatasetFiles, DatasetLocation};
use wl_backend_api::{
    AccessMode, BackendError, CancelToken, CrmBackend, Execution, ExternalInterface,
    FinanceBackend, IdempotencyKey, InvoiceId, LegacyInvoiceId, MigrationAdmin, MigrationBackend,
    MigrationSource, OperationStage, PageRequest, PlanToken, PricingBackend, ProgressSink,
    QuoteBackend, ReconciliationReport, SettlementId, Signoff, SourceFile, UserChosenPath,
    UserConfirmed, WorkBackend,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_domain::{CurrencyTable, FixedClock, Money, UtcTimestamp};
use wl_migration::stage::derive_id;
use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, sha256_hex};

const SHEET_FILE: &str = "migration/to3000.v1.json";
const ROWS_FILE: &str = "staged_rows.jsonl";
const SENTINELS: [&str; 3] = ["NOT-A-SECRET", "mail.example.invalid", "synthetic-user"];

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

/// Asks to stop at the n-th notification, which the staging sends from inside
/// its load, before the commit.
struct CancelAt {
    seen: AtomicUsize,
    at: usize,
    token: CancelToken,
}

impl ProgressSink for CancelAt {
    fn stage(&self, _: OperationStage) {
        if self.seen.fetch_add(1, Ordering::SeqCst) + 1 == self.at {
            self.token.cancel();
        }
    }
}

/// Changes a source file the first time staging reports progress.
struct ChangeSource {
    path: PathBuf,
    done: AtomicBool,
}

impl ProgressSink for ChangeSource {
    fn stage(&self, _: OperationStage) {
        if !self.done.swap(true, Ordering::SeqCst) {
            let mut bytes = fs::read(&self.path).unwrap();
            bytes.extend_from_slice(b"\n");
            fs::write(&self.path, bytes).unwrap();
        }
    }
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey(text.to_owned())
}

fn owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/to3000")
}

fn json_file(name: &str) -> Value {
    serde_json::from_slice(&fs::read(fixture_dir().join(name)).unwrap()).unwrap()
}

struct Fixture {
    name: String,
    bytes: Vec<u8>,
}

/// The 14 committed source files.
fn fixtures() -> Vec<Fixture> {
    let manifest = json_file("manifest.json");
    manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["dir"] == "source")
        .map(|entry| {
            let name = entry["name"].as_str().unwrap().to_owned();
            let bytes = fs::read(fixture_dir().join("source").join(&name)).unwrap();
            Fixture { name, bytes }
        })
        .collect()
}

/// The owner's sheet for the committed files. The legacy custom column stays
/// unmapped, so it is kept as an opaque payload.
fn install_sheet(root: &Path) {
    let path = root.join(SHEET_FILE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::copy(fixture_dir().join("sheet.v1.json"), path).unwrap();
}

fn inline(fixtures: &[Fixture]) -> MigrationSource {
    MigrationSource::Inline(
        fixtures
            .iter()
            .map(|fixture| SourceFile {
                name: fixture.name.clone(),
                bytes: fixture.bytes.clone(),
            })
            .collect(),
    )
}

/// The files on disk, in a directory of their own, and the source naming them.
fn chosen(fixtures: &[Fixture]) -> (tempfile::TempDir, MigrationSource) {
    let dir = tempfile::tempdir().unwrap();
    let paths = fixtures
        .iter()
        .map(|fixture| {
            let path = dir.path().join(&fixture.name);
            fs::write(&path, &fixture.bytes).unwrap();
            UserChosenPath::new(path)
        })
        .collect();
    (dir, MigrationSource::Chosen(paths))
}

/// Read-only files in a read-only directory: any write handle fails.
#[cfg(unix)]
fn lock_down(dir: &Path, fixtures: &[Fixture]) {
    use std::os::unix::fs::PermissionsExt;
    for fixture in fixtures {
        let path = dir.join(&fixture.name);
        fs::set_permissions(path, fs::Permissions::from_mode(0o444)).unwrap();
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
}

#[cfg(not(unix))]
fn lock_down(_: &Path, _: &[Fixture]) {}

#[cfg(unix)]
fn unlock(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn unlock(_: &Path) {}

/// SHA-256 of every file under `root` (relative path to digest), leaving out
/// the top-level entries named in `skip`.
fn tree(root: &Path, skip: &[&str]) -> BTreeMap<String, String> {
    fn walk(base: &Path, dir: &Path, skip: &[&str], out: &mut BTreeMap<String, String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let relative = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if dir == base && skip.contains(&relative.as_str()) {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, skip, out);
            } else {
                out.insert(relative, sha256_hex(&fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, skip, &mut out);
    out
}

fn stage_root(root: &Path, report: &ReconciliationReport) -> PathBuf {
    root.join("imports").join(report.run.0.to_string())
}

/// Every table of the staged dataset as the export writes it: file name to
/// bytes. Equal maps are equal datasets.
fn exported(root: &Path, report: &ReconciliationReport) -> BTreeMap<String, Vec<u8>> {
    let location = DatasetLocation::new(stage_root(root, report));
    let work = tempfile::tempdir().unwrap();
    let snapshot = work.path().join("business.sqlite");
    SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
    let out = work.path().join("export");
    fs::create_dir_all(&out).unwrap();
    SqliteDatasetFiles
        .export(&snapshot, &out, SUPPORTED_SCHEMA)
        .unwrap();
    let mut files = BTreeMap::new();
    collect(&out, &out, &mut files);
    files
}

/// Every file under `dir`, by path relative to `base`.
fn collect(base: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(base, &path, files);
        } else {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            files.insert(name, fs::read(&path).unwrap());
        }
    }
}

/// Data rows of an exported table (the header line is not counted).
fn rows_of(files: &BTreeMap<String, Vec<u8>>, table: &str) -> usize {
    let name = files
        .keys()
        .find(|name| name.ends_with(&format!("{table}.csv")))
        .unwrap_or_else(|| panic!("{table}: {:?}", files.keys().collect::<Vec<_>>()));
    let text = String::from_utf8(files[name].clone()).unwrap();
    text.lines().count().saturating_sub(1)
}

fn staged_rows(root: &Path, report: &ReconciliationReport) -> Vec<Value> {
    let text = fs::read_to_string(stage_root(root, report).join(ROWS_FILE)).unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// What the staged dataset says about one cell of a staged row.
fn field(lines: &[Value], table: &str, row_key: &str, target: &str) -> Value {
    lines
        .iter()
        .filter_map(|line| line.get("row"))
        .find(|row| row["table"] == table && row["key"] == row_key)
        .and_then(|row| row["fields"].as_array())
        .and_then(|fields| fields.iter().find(|f| f["target"] == target))
        .map(|f| f["value"].clone())
        .unwrap_or_else(|| panic!("{table} {row_key} {target}"))
}

fn base_name() -> String {
    std::env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap()
}

#[test]
fn fr_mig_02_stage_end_to_end() {
    isolated("fr_mig_02_stage_end_to_end", |profile: &Profile| {
        let fixtures = fixtures();
        install_sheet(&profile.root);
        let (dir, source) = chosen(&fixtures);
        lock_down(dir.path(), &fixtures);
        let gui = &profile.gui;
        let cancel = CancelToken::default();
        let sources_before = tree(dir.path(), &[]);
        let live_before = tree(&profile.root, &["imports"]);

        let inventory = gui.migration_inventory(&source).unwrap();
        assert_eq!(inventory.files.len(), 14);
        assert!(inventory.unknown_files.is_empty());
        let mapping = gui.migration_dry_run(&source, &cancel).unwrap();
        assert_eq!(mapping.tables.len(), 14);
        assert!(
            !profile.root.join("imports").exists(),
            "a dry run writes nothing"
        );

        // The confirmation is the report shown by a dry run.
        let run_key = key("stage-0001");
        let go =
            |execution| gui.migration_stage(&source, run_key.clone(), execution, &cancel, &Quiet);
        assert_eq!(
            go(Execution::Unconfirmed),
            Err(BackendError::ConfirmationRequired)
        );
        let shown = go(Execution::DryRun).unwrap();
        assert!(
            !profile.root.join("imports").exists(),
            "a dry run writes nothing"
        );
        let wrong = Execution::Confirm(PlanToken("0".repeat(64)));
        assert_eq!(go(wrong), Err(BackendError::PlanStale));
        assert!(!profile.root.join("imports").exists());
        let report = go(Execution::Confirm(PlanToken(shown.report_sha256.clone()))).unwrap();
        assert_eq!(report, shown);

        // Counts and totals are the hand-written oracle's.
        let expected = json_file("expected.json");
        assert!(!report.has_discrepancies(), "{:?}", report.discrepancies);
        let mut table_rows: Vec<(String, u64)> = Vec::new();
        for group in ["staged_rows", "opaque_rows"] {
            for (table, rows) in expected[group].as_object().unwrap() {
                table_rows.push((table.clone(), rows.as_u64().unwrap()));
            }
        }
        assert_eq!(report.counts.len(), table_rows.len());
        for (table, rows) in &table_rows {
            let line = report
                .counts
                .iter()
                .find(|line| &line.table == table)
                .unwrap();
            assert_eq!((line.source, line.staged), (*rows, *rows), "{table}");
        }
        for (currency, minor) in expected["posted_invoice_totals_minor"].as_object().unwrap() {
            let line = report
                .totals
                .iter()
                .find(|l| &l.currency == currency)
                .unwrap();
            let minor = minor.as_i64().unwrap();
            assert_eq!(
                (line.source_minor, line.staged_minor),
                (minor, minor),
                "{currency}"
            );
        }
        assert_eq!(report.skipped.len(), 2);
        let counts: Vec<(&str, u64)> = report
            .skipped
            .iter()
            .map(|s| (s.table.as_str(), s.count))
            .collect();
        assert_eq!(counts, [("CACCESSPOLICY", 2), ("CMAILACCOUNT", 3)]);

        // The staged dataset holds the provenance of every row and no secret.
        let files = exported(&profile.root, &report);
        let staged_total: u64 = table_rows.iter().map(|(_, rows)| rows).sum();
        assert_eq!(rows_of(&files, "mig_id_map") as u64, staged_total);
        assert_eq!(rows_of(&files, "mig_run"), 1);
        assert_eq!(rows_of(&files, "mig_source_file"), 14);
        assert_eq!(rows_of(&files, "mig_skipped"), 2);
        assert!(rows_of(&files, "mig_payload") > 40);
        let run_csv = String::from_utf8(
            files[files.keys().find(|n| n.ends_with("mig_run.csv")).unwrap()].clone(),
        )
        .unwrap();
        assert!(run_csv.contains("reconciled"), "{run_csv}");
        assert!(run_csv.contains(&report.report_sha256));
        let mut dataset = tree(&stage_root(&profile.root, &report), &[]);
        dataset.retain(|name, _| !name.contains("blob-tmp"));
        for secret in SENTINELS {
            for name in dataset.keys() {
                let bytes = fs::read(stage_root(&profile.root, &report).join(name)).unwrap();
                assert!(
                    !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
                    "{secret} found in {name}"
                );
            }
        }

        // The report reads back; a second stage under the same key changes nothing.
        assert_eq!(gui.migration_report(report.run).unwrap(), report);
        let again = go(owner()).unwrap();
        assert_eq!(again, report);
        assert_eq!(exported(&profile.root, &report), files);

        // The live dataset and the sources are exactly as they were.
        assert_eq!(tree(&profile.root, &["imports"]), live_before);
        assert_eq!(tree(dir.path(), &[]), sources_before);
        unlock(dir.path());
    });
}

#[test]
fn fr_mig_02_retry() {
    isolated("fr_mig_02_retry", |profile: &Profile| {
        let fixtures = fixtures();
        install_sheet(&profile.root);
        let source = inline(&fixtures);
        let at = UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap();

        // Interrupted: the load is stopped from inside, before its commit.
        let killed = GuiBackend::open_profile(&base_name())
            .unwrap()
            .with_clock(Arc::new(FixedClock::new(at)));
        let token = CancelToken::default();
        let progress = CancelAt {
            seen: AtomicUsize::new(0),
            at: 3,
            token: token.clone(),
        };
        let run_key = key("retry-0001");
        let first = killed.migration_stage(&source, run_key.clone(), owner(), &token, &progress);
        assert_eq!(first, Err(BackendError::Cancelled));
        assert!(
            profile.root.join("imports").is_dir(),
            "the stop came mid-run"
        );

        // Retried under the same key, then a clean run in a profile of its own.
        let retried = killed
            .migration_stage(
                &source,
                run_key.clone(),
                owner(),
                &CancelToken::default(),
                &Quiet,
            )
            .unwrap();
        let clean_name = format!("clean-{}", std::process::id());
        let clean = GuiBackend::open_profile(&clean_name)
            .unwrap()
            .with_clock(Arc::new(FixedClock::new(at)));
        let clean_root = wl_platform::development_profile_dir(&clean_name).unwrap();
        install_sheet(&clean_root);
        let once = clean
            .migration_stage(&source, run_key, owner(), &CancelToken::default(), &Quiet)
            .unwrap();

        assert_eq!(retried, once);
        assert_eq!(
            exported(&profile.root, &retried),
            exported(&clean_root, &once),
            "table by table"
        );
        let content = |root: &Path, report: &ReconciliationReport| {
            tree(&stage_root(root, report), &[])
                .into_iter()
                .filter(|(name, _)| name.starts_with("files/"))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(
            content(&profile.root, &retried),
            content(&clean_root, &once)
        );
        for name in [ROWS_FILE, "report.json"] {
            assert_eq!(
                fs::read(stage_root(&profile.root, &retried).join(name)).unwrap(),
                fs::read(stage_root(&clean_root, &once).join(name)).unwrap(),
                "{name}"
            );
        }
        let _ = fs::remove_dir_all(&clean_root);
    });
}

#[test]
fn fr_mig_01_nulls() {
    isolated("fr_mig_01_nulls", |profile: &Profile| {
        let fixtures = fixtures();
        install_sheet(&profile.root);
        let source = inline(&fixtures);
        let report = profile
            .gui
            .migration_stage(
                &source,
                key("nulls-0001"),
                owner(),
                &CancelToken::default(),
                &Quiet,
            )
            .unwrap();
        let lines = staged_rows(&profile.root, &report);
        let unknown = |state: &str| json!({"kind": "unknown", "state": state});

        // The oracle's source value cases: three states stay three states.
        assert_eq!(
            field(&lines, "CCLIENT", "C-0004", "vat_number"),
            unknown("null")
        );
        assert_eq!(
            field(&lines, "CCLIENT", "C-0006", "vat_number"),
            unknown("empty")
        );
        assert_eq!(
            field(&lines, "CPAYMENT", "PAY-0029", "rate"),
            unknown("marker")
        );
        assert_eq!(field(&lines, "CQUOTE", "Q-0012", "total"), unknown("null"));
        assert_eq!(field(&lines, "CQUOTE", "Q-0020", "total"), unknown("empty"));
        // An unknown code is kept verbatim, not mapped to a default.
        assert_eq!(
            field(&lines, "CCLIENT", "C-0013", "status"),
            json!({"kind": "text", "text": "X9"})
        );
        // None of them became zero or a date.
        for case in [
            ("CCLIENT", "C-0004", "vat_number"),
            ("CCLIENT", "C-0006", "vat_number"),
            ("CQUOTE", "Q-0012", "total"),
            ("CQUOTE", "Q-0020", "total"),
        ] {
            let value = field(&lines, case.0, case.1, case.2);
            assert_eq!(value["kind"], "unknown", "{case:?}");
            assert!(value.get("minor").is_none() && value.get("text").is_none());
        }
        // A skipped credential table yields counts only.
        assert!(
            lines
                .iter()
                .filter_map(|line| line.get("row"))
                .all(|row| row["table"] != "CMAILACCOUNT" && row["table"] != "CACCESSPOLICY")
        );
        let text = fs::read_to_string(stage_root(&profile.root, &report).join(ROWS_FILE)).unwrap();
        for secret in SENTINELS {
            assert!(!text.contains(secret), "{secret}");
        }
        let skipped: Vec<(&str, u64)> = report
            .skipped
            .iter()
            .map(|s| (s.table.as_str(), s.count))
            .collect();
        assert_eq!(skipped, [("CACCESSPOLICY", 2), ("CMAILACCOUNT", 3)]);
    });
}

#[test]
fn fr_mig_02_changed_source() {
    isolated("fr_mig_02_changed_source", |profile: &Profile| {
        let fixtures = fixtures();
        install_sheet(&profile.root);
        let (dir, source) = chosen(&fixtures);
        let progress = ChangeSource {
            path: dir.path().join("CJOB.csv"),
            done: AtomicBool::new(false),
        };
        let stage = profile.gui.migration_stage(
            &source,
            key("changed-01"),
            owner(),
            &CancelToken::default(),
            &progress,
        );
        assert_eq!(stage, Err(BackendError::MigrationSourceChanged));
        assert!(!profile.root.join("imports").exists(), "nothing is staged");
    });
}

#[test]
fn fr_mig_02_external_access() {
    isolated("fr_mig_02_external_access", |profile: &Profile| {
        let fixtures = fixtures();
        install_sheet(&profile.root);
        let source = inline(&fixtures);
        let cli = LocalBackend::cli().unwrap();
        let cancel = CancelToken::default();
        let stage =
            |execution| cli.migration_stage(&source, key("external-1"), execution, &cancel, &Quiet);

        assert_eq!(
            cli.migration_inventory(&source),
            Err(BackendError::AccessDenied)
        );
        assert_eq!(stage(Execution::DryRun), Err(BackendError::AccessDenied));

        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        assert!(cli.migration_inventory(&source).is_ok());
        assert!(cli.migration_dry_run(&source, &cancel).is_ok());
        assert_eq!(stage(Execution::DryRun), Err(BackendError::AccessDenied));

        // Read-write offers it with a confirmation, which the owner alone gives.
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        assert_eq!(
            stage(Execution::Unconfirmed),
            Err(BackendError::ConfirmationRequired)
        );
        assert_eq!(stage(owner()), Err(BackendError::AccessDenied));
        assert!(!profile.root.join("imports").exists());
        let shown = stage(Execution::DryRun).unwrap();
        let staged = stage(Execution::Confirm(PlanToken(shown.report_sha256.clone()))).unwrap();
        assert_eq!(staged, shown);
        assert_eq!(cli.migration_report(staged.run).unwrap(), staged);
    });
}

/// A request of the backend from its serialized form.
macro_rules! query {
    ($value:expr) => {
        serde_json::from_value($value.clone()).unwrap()
    };
}

/// Every row of a list, page by page, as the adapters print it.
macro_rules! all {
    ($backend:ident.$list:ident($query:expr)) => {{
        let query = query!($query);
        let mut rows: Vec<Value> = Vec::new();
        let mut page = PageRequest::default();
        loop {
            let read = $backend.$list(&query, &page).unwrap();
            rows.extend(read.rows.iter().map(|r| serde_json::to_value(r).unwrap()));
            page.cursor = read.next;
            if page.cursor.is_none() {
                break rows;
            }
        }
    }};
}

/// Minor units of the oracle as an amount is printed.
fn printed(currency: &str, minor: i64) -> Value {
    let currency = CurrencyTable::builtin().get(currency).unwrap();
    json!({"currency": currency.code().as_str(),
        "amount": Money::from_minor(currency, minor).to_canonical_string()})
}

/// The figure of a view, when it is known.
fn available(figure: &Value) -> Option<&Value> {
    (figure["state"] == "available").then(|| &figure["value"])
}

/// What an amount in a view is worth in minor units.
fn minor(amount: &Value) -> i64 {
    let currency = CurrencyTable::builtin()
        .get(amount["currency"].as_str().unwrap())
        .unwrap();
    Money::parse(currency, amount["amount"].as_str().unwrap())
        .unwrap()
        .minor()
}

/// The accepted import is the live dataset: every client, contact, job, quote,
/// invoice, payment and price of the source can be read, with the oracle's
/// posted amounts and exchange differences.
#[test]
fn fr_mig_02_activated_records_are_browsable() {
    isolated(
        "fr_mig_02_activated_records_are_browsable",
        |profile: &Profile| {
            let gui = &profile.gui;
            install_sheet(&profile.root);
            let cancel = CancelToken::default();
            let source = inline(&fixtures());
            let report = gui
                .migration_stage(&source, key("browse-001"), owner(), &cancel, &Quiet)
                .unwrap();
            assert!(!report.has_discrepancies(), "{:?}", report.discrepancies);
            let hash = report.report_sha256.clone();
            let by_owner = UserConfirmed::by_owner();
            gui.migration_signoff(report.run, hash, Signoff::Accept, by_owner, &cancel, &Quiet)
                .unwrap();

            let expected = json_file("expected.json");
            let any = json!({"archived": "all"});
            let clients = all!(gui.list_clients(any));
            assert_eq!(clients.len(), 40);
            let contacts: usize = clients
                .iter()
                .map(|client| {
                    let of = json!({"client": client["id"], "archived": "all"});
                    all!(gui.list_contacts(of)).len()
                })
                .sum();
            assert_eq!(contacts, 50);
            assert_eq!(all!(gui.list_jobs(json!({}))).len(), 120);
            assert_eq!(all!(gui.list_quotes(json!({}))).len(), 30);
            // One of the 20 price items has no price.
            assert_eq!(all!(gui.list_prices(any)).len(), 19);

            let invoices = all!(gui.list_invoices(json!({})));
            assert_eq!(invoices.len(), 60);
            let payments = all!(gui.list_payments(json!({})));
            assert_eq!(payments.len(), 22);
            for (rows, field, oracle) in [
                (&invoices, "total", "posted_invoice_totals_minor"),
                (&payments, "gross", "payment_gross_minor"),
            ] {
                for (currency, total) in expected[oracle].as_object().unwrap() {
                    let sum: i64 = rows
                        .iter()
                        .filter(|row| row["currency"] == currency.as_str())
                        .map(|row| minor(available(&row[field]).unwrap_or(&row[field])))
                        .sum();
                    assert_eq!(Some(sum), total.as_i64(), "{oracle} {currency}");
                }
            }

            for (link, facts) in expected["fx_links"].as_object().unwrap() {
                let id = SettlementId(derive_id("CFINLINKS", link));
                if facts["invoice"] == "INV-0009" {
                    // Without a rate the invoice is a read-only record.
                    let invoice = LegacyInvoiceId(derive_id("CINVOICE", "INV-0009"));
                    let view = gui.legacy_invoice(invoice).unwrap();
                    let text = serde_json::to_string(&view).unwrap();
                    assert!(text.contains("A-9"), "{text}");
                    assert_eq!(gui.settlement(id).unwrap_err(), BackendError::NotFound);
                    continue;
                }
                let view = serde_json::to_value(gui.settlement(id).unwrap()).unwrap();
                let posted = &view["posted_difference"];
                match (facts["legacy_fx_minor"].as_i64(), &facts["evidence"]) {
                    (Some(0), _) => {
                        let none = available(posted).is_none_or(|a| minor(a) == 0);
                        assert!(none, "{link} {view}");
                    }
                    (Some(fx), _) => {
                        assert_eq!(
                            available(posted),
                            Some(&printed("EUR", fx)),
                            "{link} {view}"
                        );
                    }
                    (None, evidence) if evidence == "missing" => {
                        assert!(available(posted).is_none(), "{link} {view}");
                    }
                    (None, _) => {}
                }
            }

            // The reports take records whose base value is unknown.
            for client in &clients {
                let of = json!({"client": client["id"], "as_of": null});
                gui.client_account(&query!(of)).unwrap();
                all!(gui.account_activity(of));
            }
            let period = json!({"from": "2019-01-01", "to": "2026-12-31", "client": null});
            gui.financial_summary(&query!(period)).unwrap();
            all!(gui.realized_fx(period));
            gui.valuation(&query!(json!({"as_of": "2026-12-31", "client": null})))
                .unwrap();
        },
    );
}

/// The sheet the application ships, over synthetic files with the tables and
/// columns of a TO3000 5D database.
#[test]
fn fr_mig_01_the_bundled_sheet_loads_the_5d_tables() {
    isolated(
        "fr_mig_01_the_bundled_sheet_loads_the_5d_tables",
        |profile: &Profile| {
            let gui = &profile.gui;
            let cancel = CancelToken::default();
            let dir =
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/to30005d");
            let mut files: Vec<SourceFile> = fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap())
                .map(|entry| SourceFile {
                    name: entry.file_name().into_string().unwrap(),
                    bytes: fs::read(entry.path()).unwrap(),
                })
                .collect();
            let source = MigrationSource::Inline(files.clone());
            gui.migration_dry_run(&source, &cancel).unwrap();
            let report = gui
                .migration_stage(&source, key("bundled-01"), owner(), &cancel, &Quiet)
                .unwrap();
            assert!(!report.has_discrepancies(), "{:?}", report.discrepancies);
            assert_eq!(report.review, []);
            gui.migration_signoff(
                report.run,
                report.report_sha256.clone(),
                Signoff::Accept,
                UserConfirmed::by_owner(),
                &cancel,
                &Quiet,
            )
            .unwrap();

            let none = json!({});
            assert_eq!(all!(gui.list_clients(none)).len(), 3);
            assert_eq!(all!(gui.list_projects(none)).len(), 2);
            assert_eq!(all!(gui.list_jobs(none)).len(), 6);
            assert_eq!(all!(gui.list_quotes(none)).len(), 1);
            assert_eq!(all!(gui.list_prices(none)).len(), 3);
            let services = all!(gui.list_services(none));
            let mut names: Vec<_> = services.iter().map(|s| s["name"].clone()).collect();
            names.sort_by_key(ToString::to_string);
            assert_eq!(names, ["Proofreading / EN>IT", "Translation / EN>IT"]);

            // FIN-T03: 1000 - 100 - 50 + 34 + 187 + 15, each amount on its own.
            let invoice = |id: &str| {
                let view = gui.invoice(InvoiceId(derive_id("CINVOICES", id))).unwrap();
                serde_json::to_value(view).unwrap()
            };
            let first = invoice("1");
            let text = first.to_string();
            for posted in ["1086.00", "221.00", "IVA 22%", "Sconto volume", "0001"] {
                assert!(text.contains(posted), "{posted} {text}");
            }
            // Every client has its own invoice 0001.
            for id in ["1", "2", "3"] {
                assert_eq!(invoice(id)["number"], "0001", "{id}");
            }
            // FIN-T05B: 1000 dollars at 0.92, paid at 0.95.
            let link = SettlementId(derive_id("CFINLINKS", "2\u{1f}1"));
            let settled = serde_json::to_value(gui.settlement(link).unwrap()).unwrap();
            assert_eq!(
                available(&settled["posted_difference"]),
                Some(&printed("EUR", 3000))
            );
            // FIN-T08: 997 paid and 3 settled without a payment.
            let last = invoice("4").to_string();
            assert!(last.contains("\"settled\""), "{last}");
            // Yen have no minor unit, whatever the source column holds.
            assert!(invoice("3").to_string().contains("\"1000\""));

            // A table read through another one is refused without it.
            files.retain(|file| file.name != "CURR.csv");
            let refused = gui.migration_dry_run(&MigrationSource::Inline(files), &cancel);
            assert!(matches!(
                refused,
                Err(BackendError::ImportMappingInvalid(_))
            ));
        },
    );
}
