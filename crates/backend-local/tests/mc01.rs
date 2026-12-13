//! MC-01: seed, back up and restore into a second profile, then reconcile; and
//! the synthetic guard of diagnostics backup and restore.
//!
//! The data directory is redirected through `XDG_DATA_HOME` by running each test
//! again in a child process, so only Linux runs these.
#![cfg(target_os = "linux")]

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use wl_application::{
    ArchiveCodec, ArchiveManifest, BusinessStore, BusinessTx, ExtractLimits, ProfileCatalog,
};
use wl_backend_api::{
    AddDestination, BackendError, BackupAdmin, BackupTrigger, BuildInfo, CancelToken, DatasetAdmin,
    DestinationKind, FixtureAdmin, FixtureSize, OperationStage, ProgressSink, UserConfirmed,
};
use wl_backend_local::{ArchiveProtection, DiagnosticsBackend, GuiBackend};
use wl_backup::ZipAgeCodec;
use wl_domain::{DatasetSummary, FileSummary};
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog, sha256_hex};
use wl_platform::SystemClock;

const CHILD: &str = "WL_MC01_CHILD";
const SEED: u64 = 20_261_212;

/// Runs `body` in a child of this test binary whose data directory is its own.
fn isolated(test: &str, body: impl FnOnce(&Path)) {
    if let Some(work) = std::env::var_os(CHILD) {
        return body(Path::new(&work));
    }
    let work = tempfile::tempdir().unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}

fn diagnostics(profile: &str) -> DiagnosticsBackend {
    let build = BuildInfo {
        git_sha: "test".to_owned(),
        toolchain: "test".to_owned(),
        profile: "debug".to_owned(),
    };
    DiagnosticsBackend::open(profile, build).unwrap()
}

fn root(profile: &str) -> PathBuf {
    wl_platform::development_profile_dir(profile).unwrap()
}

fn dataset(profile: &str) -> PathBuf {
    let active = SqliteProfileCatalog::new(root(profile))
        .active()
        .unwrap()
        .expect("an active dataset");
    active.location.directory().to_path_buf()
}

fn summary(profile: &str) -> DatasetSummary {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root(profile)));
    store.read(|tx| tx.summary()).unwrap()
}

/// Every file below `directory` but locks and SQLite's side files, with bytes.
fn contents(directory: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with(".lock") || name.ends_with("-shm") || name.ends_with("-wal") {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// The digest of the managed files on disk, as the manifest defines it.
fn files_on_disk(profile: &str) -> FileSummary {
    let mut summary = FileSummary::default();
    let mut lines = Vec::new();
    for bytes in contents(&dataset(profile).join("files")).values() {
        summary.count += 1;
        summary.bytes += bytes.len() as u64;
        lines.push(format!("{} {}\n", sha256_hex(bytes), bytes.len()));
    }
    lines.sort_unstable();
    summary.digest = sha256_hex(lines.concat().as_bytes());
    summary
}

fn manifest_of(archive: &Path, identity: Option<&Path>, work: &Path) -> ArchiveManifest {
    let staging = tempfile::tempdir_in(work).unwrap();
    let codec = ZipAgeCodec::new(SystemClock);
    let plain = codec.open(archive, identity, staging.path()).unwrap();
    let extracted = staging.path().join("dataset");
    codec
        .extract(&plain, &ExtractLimits::default(), &extracted)
        .unwrap()
}

fn folder(work: &Path, name: &str) -> PathBuf {
    let path = work.join(name);
    fs::create_dir(&path).unwrap();
    path
}

fn round_trip(work: &Path, size: FixtureSize) {
    let source = diagnostics("source");
    source.seed(size, SEED).unwrap();
    let identity = work.join("identity.txt");
    let owner = GuiBackend::open_profile("source").unwrap();
    let revision = owner.backup_overview().unwrap().settings.revision;
    let settings = owner.generate_identity(identity.clone(), revision).unwrap();
    let destination = folder(work, "destination");

    let recipient = ArchiveProtection::Recipient(settings.recipient.unwrap());
    let backup = source.backup(&destination, recipient).unwrap();

    let archive = destination.join(&backup.file_name);
    assert!(backup.encrypted);
    let manifest = manifest_of(&archive, Some(&identity), work);
    assert!(manifest.synthetic);
    let second = diagnostics("second");
    let restored = second
        .restore(&archive, Some(&identity), UserConfirmed::by_owner())
        .unwrap();

    assert!(restored.encrypted && !restored.replaced_previous);
    assert_eq!(restored.summary, manifest.summary);
    let mut expected = manifest.summary.clone();
    expected.counts.audit_event += 1;
    assert_eq!(summary("second"), expected);
    assert_eq!(files_on_disk("second"), manifest.summary.files);
    let fixture = |profile| fs::read(dataset(profile).join("fixture-manifest.json")).unwrap();
    assert_eq!(fixture("second"), fixture("source"));
    let report = second.check().unwrap();
    assert_eq!(report.failures, []);
    assert_eq!((report.size, report.seed), (size, SEED));

    // Restoring over a synthetic dataset keeps the one it replaces.
    let again = second
        .restore(&archive, Some(&identity), UserConfirmed::by_owner())
        .unwrap();
    assert!(again.replaced_previous);
    assert_eq!(second.check().unwrap().failures, []);
}

#[test]
fn a_small_fixture_survives_backup_and_restore() {
    isolated("a_small_fixture_survives_backup_and_restore", |work| {
        round_trip(work, FixtureSize::Small);
    });
}

#[test]
#[ignore = "medium fixture: run explicitly"]
fn mc01_a_medium_fixture_survives_backup_and_restore() {
    isolated(
        "mc01_a_medium_fixture_survives_backup_and_restore",
        |work| {
            round_trip(work, FixtureSize::Medium);
        },
    );
}

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _stage: OperationStage) {}
}

/// An owner's (non-synthetic) profile and a plaintext archive of it.
fn owners_archive(work: &Path) -> PathBuf {
    let gui = GuiBackend::open_profile("owner").unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    let destination = folder(work, "owner-copies");
    gui.add_destination(AddDestination {
        label: "copies".to_owned(),
        path: destination.clone(),
        kind: DestinationKind::Local,
        separate_storage: UserConfirmed::by_owner(),
    })
    .unwrap();
    let revision = gui.backup_overview().unwrap().settings.revision;
    gui.set_plaintext(UserConfirmed::by_owner(), revision)
        .unwrap();
    gui.run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())
        .unwrap();
    let mut published = fs::read_dir(destination).unwrap();
    published.next().unwrap().unwrap().path()
}

#[test]
fn backup_and_restore_refuse_everything_that_is_not_synthetic() {
    isolated(
        "backup_and_restore_refuse_everything_that_is_not_synthetic",
        |work| {
            let archive = owners_archive(work);
            let refused = BackendError::SyntheticRequired;
            let owner = diagnostics("owner");
            let destination = folder(work, "destination");
            let synthetic = diagnostics("synthetic");
            synthetic.seed(FixtureSize::Small, SEED).unwrap();
            let protected = || {
                [
                    contents(&root("owner")),
                    contents(&root("synthetic").join("datasets")),
                    contents(&work.join("owner-copies")),
                    contents(&destination),
                ]
            };
            let before = protected();

            let backup = owner.backup(&destination, ArchiveProtection::Plaintext);
            assert_eq!(backup.map(drop), Err(refused));
            // Over the owner's data, even with an archive of that same data.
            let over = owner.restore(&archive, None, UserConfirmed::by_owner());
            assert_eq!(over.map(drop), Err(refused));
            // The owner's archive, into a synthetic and into an empty profile.
            for target in ["synthetic", "empty"] {
                let into = diagnostics(target).restore(&archive, None, UserConfirmed::by_owner());
                assert_eq!(into.map(drop), Err(refused), "{target}");
            }

            assert_eq!(protected(), before);
            assert!(!root("empty").join("datasets").exists());
            assert!(!root("empty").join("profile.sqlite").exists());
        },
    );
}
