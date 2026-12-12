//! Independent recovery (FR-36): a published archive is read with external tools
//! only, running the commands the recovery guide gives for this system; and the
//! two halves of the cross-OS restore that CI runs (NFR-02).
//!
//! A missing tool fails. `WL_ALLOW_MISSING_AGE=1` reports the encrypted
//! recovery as not verified, and is refused when `CI` is set.
//!
//! Each test runs again in a child process with its own `XDG_DATA_HOME`. Where
//! that is not honoured, the development profiles it made are removed at the end.

use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use wl_application::{
    ArchiveCodec, ArchiveManifest, BusinessStore, BusinessTx, ExtractLimits, ProfileCatalog,
};
use wl_backend_api::{BuildInfo, FixtureAdmin, FixtureSize, UserConfirmed};
use wl_backend_local::{ArchiveProtection, DiagnosticsBackend};
use wl_backup::ZipAgeCodec;
use wl_domain::{ColumnTotals, RecordCounts};
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog, sha256_hex};
use wl_platform::SystemClock;

const CHILD: &str = "WL_RECOVERY_CHILD";
const EXCHANGE: &str = "WL_RECOVERY_EXCHANGE";
const OPT_OUT: &str = "WL_ALLOW_MISSING_AGE";
const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "Linux" };
const SEED: u64 = 20_261_212;
const PAGE: usize = 4096;

/// Runs `body` in a child of this test binary with a data directory of its own.
fn isolated(test: &str, body: impl FnOnce(&Path)) {
    if let Some(work) = env::var_os(CHILD) {
        return body(Path::new(&work));
    }
    let work = tempfile::tempdir().unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}

/// A development profile that no other run uses, removed with all it holds.
struct Profile(String);

impl Profile {
    fn new(role: &str) -> Self {
        Self(format!("recovery-{role}-{}", std::process::id()))
    }

    fn root(&self) -> PathBuf {
        wl_platform::development_profile_dir(&self.0).unwrap()
    }

    fn diagnostics(&self) -> DiagnosticsBackend {
        let build = BuildInfo {
            git_sha: "test".to_owned(),
            toolchain: "test".to_owned(),
            profile: "debug".to_owned(),
        };
        DiagnosticsBackend::open(&self.0, build).unwrap()
    }

    fn dataset(&self) -> PathBuf {
        let active = SqliteProfileCatalog::new(self.root())
            .active()
            .unwrap()
            .expect("an active dataset");
        active.location.directory().to_path_buf()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // Best effort: only synthetic data can be left.
        let _ = fs::remove_dir_all(self.root());
    }
}

/// The command lines of one numbered step of this system's section of a guide.
fn commands(language: &str, system: &str, step: u8) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../docs/recovery/recovery.{language}.md"));
    let guide = fs::read_to_string(path).unwrap();
    let (mut in_system, mut in_step, mut in_block) = (false, false, false);
    let mut found = Vec::new();
    for line in guide.lines() {
        if line.starts_with("```") {
            in_block = !in_block;
        } else if in_block {
            if in_system && in_step {
                found.push(line.to_owned());
            }
        } else if let Some(title) = line.strip_prefix("## ") {
            (in_system, in_step) = (title == system, false);
        } else if let Some(title) = line.strip_prefix("### ") {
            in_step = title.starts_with(&format!("{step}. "));
        }
    }
    assert!(!found.is_empty(), "{language}: {system}: step {step}");
    found
}

/// A guide command, run by the shell the guide names for this system.
fn shell(directory: &Path, line: &str) -> Output {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("powershell");
        // CI starts the tests from PowerShell 7, whose module path keeps
        // Windows PowerShell from loading Get-FileHash.
        command.env_remove("PSModulePath");
        let status = "exit $(if ($null -eq $LASTEXITCODE) { 0 } else { $LASTEXITCODE })";
        command.args(["-NoProfile", "-NonInteractive", "-Command"]);
        command.arg(format!("{line}\n{status}"));
        command
    } else {
        let mut command = Command::new("sh");
        command.args(["-c", line]);
        command
    };
    command.current_dir(directory).output().unwrap()
}

/// The output of a guide command that must succeed.
fn succeeds(directory: &Path, line: &str) -> String {
    let output = shell(directory, line);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{line}: {errors}");
    String::from_utf8(output.stdout).unwrap()
}

fn runs(program: &str, arguments: &[&str]) -> bool {
    let output = Command::new(program).args(arguments).output();
    output.is_ok_and(|output| output.status.success())
}

/// Says on the real stderr, which libtest does not capture, what was left out.
fn not_verified(reason: &str) {
    let notice = format!("RECOVERY NOT VERIFIED: {reason}\n");
    std::io::stderr().write_all(notice.as_bytes()).unwrap();
}

/// The tool to decrypt with; `None` only for an allowed local run without one.
fn age_tool(
    found: Option<&'static str>,
    opt_out: bool,
    ci: bool,
) -> Result<Option<&'static str>, &'static str> {
    match found {
        _ if opt_out && ci => Err("WL_ALLOW_MISSING_AGE must not be set in CI"),
        None if !opt_out => Err("age and rage are both missing"),
        found => Ok(found),
    }
}

fn available_age() -> Option<&'static str> {
    let found = ["age", "rage"]
        .into_iter()
        .find(|tool| runs(tool, &["--version"]));
    let opt_out = env::var(OPT_OUT).is_ok_and(|value| value == "1");
    age_tool(found, opt_out, env::var_os("CI").is_some()).unwrap()
}

struct Published {
    /// Named as the guide's commands name it.
    archive: PathBuf,
    manifest: ArchiveManifest,
}

/// Seeds a small synthetic dataset and publishes one backup of it into `work`,
/// encrypted to `identity` when there is one.
fn publish(source: &Profile, work: &Path, identity: Option<&Path>) -> Published {
    let diagnostics = source.diagnostics();
    diagnostics.seed(FixtureSize::Small, SEED).unwrap();
    let (protection, name) = match identity {
        Some(identity) => {
            let codec = ZipAgeCodec::new(SystemClock);
            let recipient = codec.generate_identity(identity).unwrap();
            (ArchiveProtection::Recipient(recipient), "archive.zip.age")
        }
        None => (ArchiveProtection::Plaintext, "archive.zip"),
    };
    let destination = work.join("destination");
    fs::create_dir(&destination).unwrap();
    let backup = diagnostics.backup(&destination, protection).unwrap();
    let archive = work.join(name);
    fs::copy(destination.join(backup.file_name), &archive).unwrap();
    let manifest = manifest_of(&archive, identity, work);
    Published { archive, manifest }
}

/// The expected values, as the product reads them.
fn manifest_of(archive: &Path, identity: Option<&Path>, work: &Path) -> ArchiveManifest {
    let staging = tempfile::tempdir_in(work).unwrap();
    let codec = ZipAgeCodec::new(SystemClock);
    let plain = codec.open(archive, identity, staging.path()).unwrap();
    let extracted = staging.path().join("dataset");
    codec
        .extract(&plain, &ExtractLimits::default(), &extracted)
        .unwrap()
}

/// Step 2 of the guide with `tool`, in `work`.
fn decrypt(work: &Path, tool: &str) -> Output {
    let prefix = format!("{tool} -d ");
    let lines = commands("en", SYSTEM, 2);
    let line = lines.iter().find(|line| line.starts_with(&prefix));
    shell(work, line.expect("a decryption command"))
}

/// Whether the verification command of step 3 accepts the extracted files.
fn verified(restored: &Path, line: &str) -> bool {
    let output = shell(restored, line);
    let report = String::from_utf8_lossy(&output.stdout);
    let accepted = if cfg!(windows) {
        report.trim().is_empty()
    } else {
        report.lines().all(|line| line.ends_with(": OK"))
    };
    output.status.success() && accepted
}

/// Steps 3 and 4 of the guide over `work/archive.zip`, then a modified file.
fn recover(work: &Path, manifest: &ArchiveManifest) {
    let extract = commands("en", SYSTEM, 3);
    let (verify, extract) = extract.split_last().unwrap();
    assert_eq!(extract.last().unwrap(), "cd restored");
    for line in &extract[..extract.len() - 1] {
        succeeds(work, line);
    }
    let restored = work.join("restored");
    assert!(verified(&restored, verify), "a file does not match");
    assert_hashes(&restored, manifest);
    assert_records(&restored, manifest);

    let modified = restored.join("export/json/client.json");
    let mut bytes = fs::read(&modified).unwrap();
    bytes[0] ^= 1;
    fs::write(&modified, bytes).unwrap();
    assert!(!verified(&restored, verify), "a modified file was accepted");
}

/// Every entry of the manifest is there with its size and hash.
fn assert_hashes(restored: &Path, manifest: &ArchiveManifest) {
    let mut managed = 0;
    for entry in &manifest.entries {
        let bytes = fs::read(restored.join(&entry.path)).unwrap();
        assert_eq!(bytes.len() as u64, entry.size, "{}", entry.path);
        assert_eq!(sha256_hex(&bytes), entry.sha256, "{}", entry.path);
        managed += u64::from(entry.path.starts_with("files/"));
    }
    assert!(managed > 0);
    assert_eq!(managed, manifest.summary.files.count);
}

/// What the guide's commands do not name yet: the schema-4 tables and money
/// columns, in the same output format.
const SCHEMA_4_COUNTS: &str = "sqlite3 -readonly database/business.sqlite \"\
    SELECT 'contact', count(*) FROM contact UNION ALL \
    SELECT 'party_channel', count(*) FROM party_channel UNION ALL \
    SELECT 'client_category', count(*) FROM client_category UNION ALL \
    SELECT 'client_history', count(*) FROM client_history UNION ALL \
    SELECT 'service_group', count(*) FROM service_group UNION ALL \
    SELECT 'service', count(*) FROM service UNION ALL \
    SELECT 'unit', count(*) FROM unit UNION ALL \
    SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL \
    SELECT 'price', count(*) FROM price UNION ALL \
    SELECT 'special_status', count(*) FROM special_status UNION ALL \
    SELECT 'project', count(*) FROM project UNION ALL \
    SELECT 'quote', count(*) FROM quote UNION ALL \
    SELECT 'quote_item', count(*) FROM quote_item UNION ALL \
    SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL \
    SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL \
    SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL \
    SELECT 'idempotency_record', count(*) FROM idempotency_record;\"";
const SCHEMA_4_TOTALS: &str = "sqlite3 -readonly database/business.sqlite \"\
    SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client \
        WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL \
    SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) \
        FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL \
    SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job \
        WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL \
    SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL \
    SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i \
        JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL \
    SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i \
        JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;\"";

/// The database passes the guide's checks and holds the manifest's counts and
/// totals. A line has one field (the check), two (a count) or three (a total).
fn assert_records(restored: &Path, manifest: &ArchiveManifest) {
    let report: String = commands("en", SYSTEM, 4)
        .iter()
        .map(String::as_str)
        .chain([SCHEMA_4_COUNTS, SCHEMA_4_TOTALS])
        .map(|line| succeeds(restored, line))
        .collect();
    let mut checks = Vec::new();
    let mut counts = BTreeMap::new();
    let mut totals = ColumnTotals::default();
    for line in report.lines() {
        match line.split('|').collect::<Vec<_>>()[..] {
            [check] => checks.push(check),
            [table, rows] => {
                counts.insert(table, rows.parse::<u64>().unwrap());
            }
            [column, currency, sum] => {
                totals.add(column, currency, sum.parse().unwrap()).unwrap();
            }
            _ => panic!("unexpected line: {line}"),
        }
    }
    assert_eq!(checks, ["ok"]);
    let counted = RecordCounts {
        client: counts["client"],
        job: counts["job"],
        invoice: counts["invoice"],
        invoice_line: counts["invoice_line"],
        payment: counts["payment"],
        allocation: counts["allocation"],
        file: counts["file"],
        audit_event: counts["audit_event"],
        contact: counts["contact"],
        party_channel: counts["party_channel"],
        client_category: counts["client_category"],
        client_history: counts["client_history"],
        service_group: counts["service_group"],
        service: counts["service"],
        unit: counts["unit"],
        unit_ratio: counts["unit_ratio"],
        price: counts["price"],
        special_status: counts["special_status"],
        project: counts["project"],
        quote: counts["quote"],
        quote_item: counts["quote_item"],
        job_special_status: counts["job_special_status"],
        project_special_status: counts["project_special_status"],
        job_membership_change: counts["job_membership_change"],
        idempotency_record: counts["idempotency_record"],
    };
    assert_eq!(counted, manifest.summary.counts);
    assert_eq!(totals, manifest.summary.totals);
}

/// Decryption with the right identity, then a wrong one and a flipped byte.
fn decrypts_only_what_is_intact(work: &Path, tool: &str) {
    let output = decrypt(work, tool);
    assert!(output.status.success(), "{tool} could not decrypt");

    let identity = work.join("identity.txt");
    let archive = work.join("archive.zip.age");
    let wrong = tempfile::tempdir_in(work).unwrap();
    let other = wrong.path().join("identity.txt");
    ZipAgeCodec::new(SystemClock)
        .generate_identity(&other)
        .unwrap();
    fs::copy(&archive, wrong.path().join("archive.zip.age")).unwrap();
    assert!(!decrypt(wrong.path(), tool).status.success());

    let flipped = tempfile::tempdir_in(work).unwrap();
    fs::copy(identity, flipped.path().join("identity.txt")).unwrap();
    let mut bytes = fs::read(archive).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(flipped.path().join("archive.zip.age"), bytes).unwrap();
    assert!(!decrypt(flipped.path(), tool).status.success());
}

fn require_tools() {
    assert!(runs("unzip", &["-v"]), "unzip is missing");
    assert!(runs("sqlite3", &["--version"]), "sqlite3 is missing");
}

#[test]
fn both_guides_give_the_same_recovery_commands() {
    for system in ["Windows", "Linux"] {
        for step in 1..=6 {
            assert_eq!(
                commands("it", system, step),
                commands("en", system, step),
                "{system}: step {step}"
            );
        }
    }
}

#[test]
fn age_may_be_missing_only_outside_ci_and_when_allowed() {
    assert_eq!(age_tool(Some("age"), false, true), Ok(Some("age")));
    assert_eq!(age_tool(None, true, false), Ok(None));
    assert!(age_tool(None, false, false).is_err());
    assert!(age_tool(None, false, true).is_err());
    assert!(age_tool(None, true, true).is_err());
    assert!(age_tool(Some("age"), true, true).is_err());
}

#[test]
fn a_published_encrypted_archive_recovers_with_the_guide() {
    isolated(
        "a_published_encrypted_archive_recovers_with_the_guide",
        |work| {
            require_tools();
            let Some(tool) = available_age() else {
                return not_verified("age/rage missing");
            };
            let source = Profile::new("encrypted");
            let published = publish(&source, work, Some(&work.join("identity.txt")));
            decrypts_only_what_is_intact(work, tool);
            recover(work, &published.manifest);
        },
    );
}

/// Steps 3 and 4 do not depend on age, so they are checked without it too.
#[test]
fn a_published_plaintext_archive_recovers_with_the_guide() {
    isolated(
        "a_published_plaintext_archive_recovers_with_the_guide",
        |work| {
            require_tools();
            let source = Profile::new("plaintext");
            let published = publish(&source, work, None);
            assert!(published.archive.is_file());
            recover(work, &published.manifest);
        },
    );
}

/// The official command-line tools can `.recover`; some distributions' cannot.
#[test]
fn guide_recover_commands_read_a_damaged_database() {
    isolated("guide_recover_commands_read_a_damaged_database", |work| {
        require_tools();
        if !runs(
            "sqlite3",
            &[":memory:", "SELECT count(*) FROM sqlite_dbpage"],
        ) {
            assert!(env::var_os("CI").is_none(), "sqlite3 cannot .recover");
            return not_verified("this sqlite3 cannot .recover (no sqlite_dbpage)");
        }
        let source = Profile::new("damaged");
        source.diagnostics().seed(FixtureSize::Small, SEED).unwrap();
        let database = work.join("business.sqlite");
        fs::copy(source.dataset().join("business.sqlite"), &database).unwrap();
        damage_a_page(&database);
        let check = shell(work, "sqlite3 business.sqlite \"PRAGMA integrity_check;\"");
        assert_ne!(String::from_utf8_lossy(&check.stdout).trim(), "ok");

        let mut lines = commands("en", SYSTEM, 5);
        lines.retain(|line| line.starts_with("sqlite3 "));
        let (check, recovery) = lines.split_last().unwrap();
        assert!(check.contains("integrity_check"), "{check}");
        // Their output is not the check's: `.read` can report a setting.
        for line in recovery {
            succeeds(work, line);
        }
        let report = succeeds(work, check);
        let mut words = report.split_whitespace();
        assert_eq!(words.next(), Some("ok"));
        assert!(words.any(|table| table == "client"), "{report}");
    });
}

/// Overwrites one page in the middle of the file.
fn damage_a_page(database: &Path) {
    let mut bytes = fs::read(database).unwrap();
    let start = bytes.len() / PAGE / 2 * PAGE;
    assert!(start > 0);
    bytes[start..start + PAGE].fill(0xA5);
    fs::write(database, bytes).unwrap();
}

fn exchange() -> PathBuf {
    env::var_os(EXCHANGE)
        .map(PathBuf::from)
        .expect("WL_RECOVERY_EXCHANGE names the folder shared between systems")
}

#[test]
#[ignore = "CI cross-OS exchange: needs WL_RECOVERY_EXCHANGE"]
fn cross_os_publish() {
    isolated("cross_os_publish", |work| {
        let exchange = exchange();
        fs::create_dir_all(&exchange).unwrap();
        let identity = exchange.join("identity.txt");
        let source = Profile::new("publish");
        let published = publish(&source, work, Some(&identity));
        fs::copy(published.archive, exchange.join("archive.zip.age")).unwrap();
    });
}

/// Restores the other system's archive with the product and with the guide.
#[test]
#[ignore = "CI cross-OS exchange: needs WL_RECOVERY_EXCHANGE"]
fn cross_os_restore() {
    isolated("cross_os_restore", |work| {
        require_tools();
        let tool = available_age().expect("age or rage");
        for name in ["identity.txt", "archive.zip.age"] {
            fs::copy(exchange().join(name), work.join(name)).unwrap();
        }
        let identity = work.join("identity.txt");
        let archive = work.join("archive.zip.age");
        let manifest = manifest_of(&archive, Some(&identity), work);

        let target = Profile::new("restore");
        assert_restores(&target, &archive, &identity, &manifest);
        assert!(decrypt(work, tool).status.success());
        recover(work, &manifest);
    });
}

/// The product restores the archive with no difference in counts, totals or
/// hashes; the restored store has one audit row more.
fn assert_restores(target: &Profile, archive: &Path, identity: &Path, manifest: &ArchiveManifest) {
    let diagnostics = target.diagnostics();
    let restored = diagnostics
        .restore(archive, Some(identity), UserConfirmed::by_owner())
        .unwrap();
    assert_eq!(restored.summary, manifest.summary);
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(target.root()));
    let mut expected = manifest.summary.clone();
    expected.counts.audit_event += 1;
    assert_eq!(store.read(|tx| tx.summary()).unwrap(), expected);
    for entry in &manifest.entries {
        if entry.path.starts_with("files/") {
            let bytes = fs::read(target.dataset().join(&entry.path)).unwrap();
            assert_eq!(sha256_hex(&bytes), entry.sha256, "{}", entry.path);
        }
    }
    assert_eq!(diagnostics.check().unwrap().failures, []);
}
