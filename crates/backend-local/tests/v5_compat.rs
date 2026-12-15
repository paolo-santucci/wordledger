//! Schema-5 compatibility (SP-spec M5 AD-20, FR-11): `v5-plain.zip` restores
//! through the public backend and is upgraded to schema 6, which registers each
//! distinct file content as a blob and seeds no counted row.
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

const ARCHIVE_SHA256: &str = "a4ae25701cb9ecfa5e7300baf2b7ce969eedd907968e0f66052a295b20cb6869";
const CHILD: &str = "WL_V5_COMPAT_CHILD";
/// 61 file rows, two of them over one content.
const FILE_ROWS: u64 = 61;
const BLOBS: &str = "60";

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

#[test]
fn fr_file_06_v5_archive_upgrades() {
    isolated("fr_file_06_v5_archive_upgrades", || {
        let archive = repository("tests/fixtures/archives/v5-plain.zip");
        let original = fs::read(&archive).unwrap();
        assert_eq!(sha256_hex(&original), ARCHIVE_SHA256);
        let profile = Profile(format!("v5-compat-{}", std::process::id()));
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

        assert_eq!(staged.schema_version, 5);
        assert_eq!(staged.summary.files.count, FILE_ROWS);
        assert_eq!(profile.state(), DatasetState::Ready { schema: 6 });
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
        let audited = "SELECT count(*) FROM audit_event WHERE action = 'schema.migrate';";
        assert_eq!(sqlite3(&database, audited), ["1"]);
        let registered = "SELECT sha256, byte_len FROM blob ORDER BY sha256;";
        let referenced = "SELECT DISTINCT sha256, byte_len FROM file ORDER BY sha256;";
        assert_eq!(
            sqlite3(&database, registered),
            sqlite3(&database, referenced)
        );
        assert_eq!(sqlite3(&database, "SELECT count(*) FROM blob;"), [BLOBS]);
        assert_eq!(fs::read(&archive).unwrap(), original);
    });
}
