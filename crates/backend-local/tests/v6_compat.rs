//! Schema-6 compatibility (SP-spec M6 FR-08, NFR-M6-09; EC-59): `v6-plain.zip`
//! restores through the public backend and is upgraded to schema 7, which adds
//! empty tables only and one `schema.migrate` audit row.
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
    CancelToken, DatasetState, OperationStage, ProgressSink, RestoreAdmin, StageRestore,
    UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_domain::{DatasetSummary, RecordCounts};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog, sha256_hex};

const ARCHIVE_SHA256: &str = "343a272ad07967d3c1e51b50fef322f067727ca7a285b87b0bafb7157629b49b";
/// The tables schema 7 adds; a restored schema-6 archive has no row in any.
const NEW_TABLES: [&str; 18] = [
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
const CHILD: &str = "WL_V6_COMPAT_CHILD";
struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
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

/// The counts recorded by hand in `v6-plain.README.txt`, before the restore.
const PINNED: [(&str, u64); 8] = [
    ("client", 20),
    ("job", 200),
    ("file", 60),
    ("fin_invoice", 44),
    ("fin_payment", 25),
    ("fin_settlement_leg", 66),
    ("fin_numbering_counter", 2),
    ("audit_event", 2),
];

fn count_of(counts: &RecordCounts, name: &str) -> u64 {
    let counts = serde_json::to_value(counts).unwrap();
    let text = counts[name].as_str().expect("a counted table");
    text.parse().unwrap()
}

#[test]
fn v6_compat_archive_upgrades_to_schema_7() {
    isolated("v6_compat_archive_upgrades_to_schema_7", || {
        let archive = repository("tests/fixtures/archives/v6-plain.zip");
        let original = fs::read(&archive).unwrap();
        assert_eq!(sha256_hex(&original), ARCHIVE_SHA256);
        let profile = Profile(format!("v6-compat-{}", std::process::id()));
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

        assert_eq!(staged.schema_version, 6);
        for (name, expected) in PINNED {
            assert_eq!(count_of(&staged.summary.counts, name), expected, "{name}");
        }
        assert_eq!(profile.state(), DatasetState::Ready { schema: 7 });
        let restored = profile.summary();
        let counted = RecordCounts {
            audit_event: restored.counts.audit_event,
            ..staged.summary.counts
        };
        assert_eq!(restored.counts, counted);
        assert_eq!(restored.totals, staged.summary.totals);
        assert_eq!(restored.files, staged.summary.files);
        assert_eq!(restored.unknown_values, staged.summary.unknown_values);
        let database = profile.database();
        for table in NEW_TABLES {
            let query = format!("SELECT count(*) FROM {table};");
            assert_eq!(sqlite3(&database, &query), ["0"], "{table}");
        }
        let audited = "SELECT count(*) FROM audit_event WHERE action = 'schema.migrate';";
        assert_eq!(sqlite3(&database, audited), ["1"]);
        assert_eq!(fs::read(&archive).unwrap(), original);
    });
}
