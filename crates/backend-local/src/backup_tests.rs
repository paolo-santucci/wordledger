//! Backups through the composed GUI backend, over real files in a temporary
//! profile with destinations and identity outside it.

use super::*;
use std::{fs, path::Path, sync::Mutex, time::Instant};
use wl_application::{
    ArchiveCodec, ArchiveManifest, DatasetFiles, DatasetLocation, ExtractLimits, InspectDepth,
    MigrationOutcome, NewDatasetInfo, PlainArchive, PreOperationArchive, SealedArchive,
    SnapshotInfo,
};
use wl_application::{AuditEntry, BusinessStore, BusinessTx};
use wl_application::{BackupWorkspace, FixtureArtifacts};
use wl_backend_api::{
    AddDestination, BackupAdmin, BackupHealth, BackupRunId, BackupTrigger, BuildInfo, CopyFailure,
    CopyStatus, DestinationKind, DestinationStatus, EncryptionSetting, FixtureAdmin, FixtureSize,
    OnboardingState, OperationStage, PathRejection, PreOperationBackup, RunOutcome,
};
use wl_backend_api::{RestoreAdmin, StageRestore};
use wl_backup::{FolderPublisher, ZipAgeCodec};
use wl_domain::FixedClock;
use wl_persistence::{SqliteDatasetFiles, sha256_hex};
use wl_platform::ProfileLayout;

use crate::{artifacts::ProfileArtifacts, backups::ProfileWorkspace};

const HOUR: i64 = 3_600_000;

/// Records the stages, and runs `react` as each one is entered.
pub(crate) struct Stages<F: Fn(&OperationStage) + Send + Sync> {
    seen: Mutex<Vec<OperationStage>>,
    react: F,
}

impl<F: Fn(&OperationStage) + Send + Sync> ProgressSink for Stages<F> {
    fn stage(&self, stage: OperationStage) {
        (self.react)(&stage);
        self.seen.lock().unwrap().push(stage);
    }
}

pub(crate) fn on<F: Fn(&OperationStage) + Send + Sync>(react: F) -> Stages<F> {
    Stages {
        seen: Mutex::new(Vec::new()),
        react,
    }
}

pub(crate) fn quiet() -> Stages<fn(&OperationStage)> {
    on(|_| {})
}

pub(crate) struct Profile {
    directory: tempfile::TempDir,
    pub(crate) clock: Arc<FixedClock>,
}

impl Profile {
    pub(crate) fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        for folder in ["profile", "first", "second", "keys"] {
            fs::create_dir(directory.path().join(folder)).unwrap();
        }
        let now = UtcTimestamp::parse_rfc3339("2027-01-20T12:00:00.000Z").unwrap();
        let profile = Self {
            directory,
            clock: Arc::new(FixedClock::new(now)),
        };
        profile
            .gui()
            .create_dataset(UserConfirmed::by_owner())
            .unwrap();
        profile
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    pub(crate) fn root(&self) -> PathBuf {
        self.path("profile")
    }

    pub(crate) fn gui(&self) -> GuiBackend {
        GuiBackend::initialize(&self.root(), self.clock.clone()).unwrap()
    }

    pub(crate) fn add(&self, folder: &str) -> DestinationStatus {
        self.gui()
            .add_destination(AddDestination {
                label: folder.to_owned(),
                path: self.path(folder),
                kind: DestinationKind::External,
                separate_storage: UserConfirmed::by_owner(),
            })
            .unwrap()
    }

    pub(crate) fn revision(&self) -> i64 {
        self.gui().backup_overview().unwrap().settings.revision
    }

    pub(crate) fn identity(&self) {
        self.gui()
            .generate_identity(self.path("keys/identity.txt"), self.revision())
            .unwrap();
    }

    /// Two destinations and a recipient.
    pub(crate) fn configured() -> Self {
        let profile = Self::new();
        profile.add("first");
        profile.add("second");
        profile.identity();
        profile
    }

    pub(crate) fn run(&self) -> Result<wl_backend_api::BackupRunReport> {
        self.gui()
            .run_backup(BackupTrigger::Manual, &quiet(), &CancelToken::default())
    }

    /// Published and partial files of a destination.
    pub(crate) fn files(&self, folder: &str) -> Vec<PathBuf> {
        let mut files: Vec<_> = fs::read_dir(self.path(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        files
    }

    pub(crate) fn staging_is_empty(&self) -> bool {
        fs::read_dir(self.root().join("staging"))
            .map_or(true, |mut entries| entries.next().is_none())
    }
}

pub(crate) fn tree(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| {
            if path.is_dir() {
                tree(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

fn audit_rows(profile: &Profile) -> u64 {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(profile.root()));
    store.read(|tx| tx.summary()).unwrap().counts.audit_event
}

#[test]
fn two_destinations_receive_identical_verified_bytes_and_staging_is_left_empty() {
    let profile = Profile::configured();
    let audits = audit_rows(&profile);
    let stages = quiet();

    let report = profile
        .gui()
        .run_backup(BackupTrigger::Manual, &stages, &CancelToken::default())
        .unwrap();

    assert_eq!(report.outcome, RunOutcome::Succeeded);
    assert!(
        report
            .copies
            .iter()
            .all(|copy| copy.copy == CopyStatus::LocallyVerified)
    );
    let (first, second) = (profile.files("first"), profile.files("second"));
    assert_eq!((first.len(), second.len()), (1, 1));
    assert!(first[0].to_string_lossy().ends_with(".zip.age"));
    assert_eq!(fs::read(&first[0]).unwrap(), fs::read(&second[0]).unwrap());
    assert!(profile.staging_is_empty());
    assert_eq!(audit_rows(&profile), audits + 1);

    let codec = ZipAgeCodec::new(SystemClock);
    let restored = tempfile::tempdir().unwrap();
    let plain = codec
        .open(
            &first[0],
            Some(&profile.path("keys/identity.txt")),
            restored.path(),
        )
        .unwrap();
    codec.verify(&plain).unwrap();

    let [one, two] = [report.copies[0].id, report.copies[1].id];
    use OperationStage::*;
    assert_eq!(
        *stages.seen.lock().unwrap(),
        [
            WaitingForLock,
            Snapshotting,
            CheckingIntegrity,
            Exporting,
            Packaging,
            VerifyingArchive,
            Encrypting,
            Publishing(one),
            VerifyingCopy(one),
            Pruning(one),
            Publishing(two),
            VerifyingCopy(two),
            Pruning(two),
        ]
    );
    let overview = profile.gui().backup_overview().unwrap();
    assert_eq!(overview.health, BackupHealth::Healthy);
    assert_eq!(overview.settings.onboarding, OnboardingState::Configured);
    assert_eq!(overview.last_verified_at, Some(profile.clock.now()));
    assert_eq!(
        overview.next_due_at,
        profile.clock.now().checked_add_millis(24 * HOUR)
    );
    assert!(!overview.overdue);
    assert_eq!(overview.last_run.unwrap().id, report.id);
    let status = profile.gui().dataset_status().unwrap();
    assert_eq!(status.last_verified_backup, Some(profile.clock.now()));
}

#[test]
fn one_failing_destination_makes_the_run_partial_and_leaves_earlier_copies() {
    let profile = Profile::configured();
    profile.run().unwrap();
    let earlier = fs::read(&profile.files("second")[0]).unwrap();
    fs::rename(profile.path("second"), profile.path("unplugged")).unwrap();
    profile.clock.advance(25 * HOUR).unwrap();

    let report = profile.run().unwrap();

    assert_eq!(report.outcome, RunOutcome::Partial);
    assert_eq!(
        report.copies[1].copy,
        CopyStatus::Failed(CopyFailure::DestinationMissing)
    );
    assert_eq!(profile.files("first").len(), 2);
    assert_eq!(fs::read(&profile.files("unplugged")[0]).unwrap(), earlier);
    let overview = profile.gui().backup_overview().unwrap();
    assert_eq!(overview.health, BackupHealth::Failing);
    assert_eq!(overview.missed_runs, 1);

    fs::rename(profile.path("unplugged"), profile.path("second")).unwrap();
    assert_eq!(profile.run().unwrap().outcome, RunOutcome::Succeeded);
    assert_eq!(profile.gui().backup_overview().unwrap().missed_runs, 0);
}

#[test]
fn a_missing_recipient_is_refused_before_any_write() {
    let profile = Profile::new();
    profile.add("first");
    let audits = audit_rows(&profile);

    assert_eq!(profile.run().unwrap_err(), BackendError::RecipientInvalid);

    assert!(profile.files("first").is_empty());
    assert!(profile.staging_is_empty());
    // Only the refusal is audited.
    assert_eq!(audit_rows(&profile), audits + 1);
    let overview = profile.gui().backup_overview().unwrap();
    assert_eq!(overview.last_run, None);
    assert_eq!(overview.health, BackupHealth::NotConfigured);
    assert_eq!((overview.next_due_at, overview.overdue), (None, false));
}

/// The real codec, except that encryption fails.
struct FailingSeal(ZipAgeCodec<SystemClock>);

impl ArchiveCodec for FailingSeal {
    fn build(&self, staging: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive> {
        self.0.build(staging, manifest)
    }
    fn verify(&self, plain: &PlainArchive) -> Result<ArchiveManifest> {
        self.0.verify(plain)
    }
    fn seal(&self, _: &PlainArchive, _: &[String]) -> Result<SealedArchive> {
        Err(BackendError::Storage)
    }
    fn open(&self, a: &Path, i: Option<&Path>, s: &Path) -> Result<PlainArchive> {
        self.0.open(a, i, s)
    }
    fn extract(&self, p: &PlainArchive, l: &ExtractLimits, d: &Path) -> Result<ArchiveManifest> {
        self.0.extract(p, l, d)
    }
    fn generate_identity(&self, save_to: &Path) -> Result<String> {
        self.0.generate_identity(save_to)
    }
}

#[test]
fn a_failed_encryption_publishes_no_plaintext() {
    let profile = Profile::configured();
    let gui = profile.gui();
    let backups = gui
        .0
        .backups_with(
            FailingSeal(ZipAgeCodec::new(SystemClock)),
            FolderPublisher::new(SystemClock),
        )
        .unwrap();

    let failed = backups.run_backup(BackupTrigger::Manual, &quiet(), &CancelToken::default());

    assert_eq!(failed.unwrap_err(), BackendError::Storage);
    assert!(profile.files("first").is_empty() && profile.files("second").is_empty());
    assert!(profile.staging_is_empty());
    let overview = gui.backup_overview().unwrap();
    let run = overview.last_run.unwrap();
    assert_eq!(run.outcome, RunOutcome::Failed);
    assert_eq!(run.copies[0].copy, CopyStatus::Failed(CopyFailure::Io));
}

#[test]
fn a_cancel_before_the_first_copy_leaves_no_copy_and_no_staging() {
    let profile = Profile::configured();
    let cancel = CancelToken::default();
    let token = cancel.clone();
    let stages = on(move |stage| {
        if matches!(stage, OperationStage::Publishing(_)) {
            token.cancel();
        }
    });

    let cancelled = profile
        .gui()
        .run_backup(BackupTrigger::Manual, &stages, &cancel);

    assert_eq!(cancelled.unwrap_err(), BackendError::Cancelled);
    assert!(profile.files("first").is_empty() && profile.files("second").is_empty());
    assert!(profile.staging_is_empty());
    let overview = profile.gui().backup_overview().unwrap();
    assert_eq!(overview.health, BackupHealth::NeverVerified);
}

#[test]
fn no_private_identity_reaches_the_profile_or_a_destination() {
    let profile = Profile::configured();
    profile.run().unwrap();
    let identity = fs::read_to_string(profile.path("keys/identity.txt")).unwrap();
    let secret = identity.lines().last().unwrap();
    assert!(secret.starts_with("AGE-SECRET-KEY-"));
    let gui = profile.gui();

    assert_eq!(
        gui.set_recipient(secret.to_owned(), profile.revision()),
        Err(BackendError::RecipientInvalid)
    );
    assert_eq!(
        gui.generate_identity(profile.path("first/identity.txt"), profile.revision()),
        Err(BackendError::IdentityLocationRejected(
            PathRejection::InsideDestination
        ))
    );
    for folder in ["profile", "first", "second"] {
        for file in tree(&profile.path(folder)) {
            let bytes = fs::read(&file).unwrap();
            assert!(
                !bytes.windows(14).any(|window| window == b"AGE-SECRET-KEY"),
                "{}",
                file.display()
            );
        }
    }
}

#[test]
fn a_stale_revision_writes_no_identity_file() {
    let profile = Profile::new();

    let refused = profile
        .gui()
        .generate_identity(profile.path("keys/identity.txt"), 7);

    assert_eq!(refused, Err(BackendError::Conflict));
    assert!(profile.files("keys").is_empty());
}

#[test]
fn work_and_policy_changes_go_on_while_a_backup_exports_and_publishes() {
    let profile = Profile::configured();
    let other = profile.gui();
    let stages = on(|stage| {
        if *stage == OperationStage::Exporting {
            other.increment_demo(0).unwrap();
            let started = Instant::now();
            let revision = other.policy(ExternalInterface::Cli).unwrap().revision;
            other
                .set_policy(ExternalInterface::Cli, AccessMode::ReadOnly, revision, true)
                .unwrap();
            assert!(started.elapsed().as_secs() < 3);
        }
    });

    let report = profile
        .gui()
        .run_backup(BackupTrigger::Manual, &stages, &CancelToken::default());

    assert_eq!(report.unwrap().outcome, RunOutcome::Succeeded);
}

#[test]
fn settings_and_deferral_persist_across_a_restart() {
    let profile = Profile::new();
    let deferred = profile.gui().defer_onboarding().unwrap();
    assert_eq!(deferred.onboarding, OnboardingState::Deferred);
    let gui = profile.gui();
    let changed = gui.set_schedule(6, deferred.revision).unwrap();
    assert_eq!(
        gui.set_schedule(12, deferred.revision),
        Err(BackendError::Conflict)
    );
    for hours in [0, 169] {
        assert_eq!(
            gui.set_schedule(hours, changed.revision),
            Err(BackendError::InvalidValue)
        );
    }

    let overview = profile.gui().backup_overview().unwrap();

    assert_eq!(overview.settings.interval_hours, 6);
    assert_eq!(overview.health, BackupHealth::Deferred);
}

#[test]
fn the_acknowledged_plaintext_choice_publishes_an_unencrypted_zip() {
    let profile = Profile::new();
    profile.add("first");
    let settings = profile
        .gui()
        .set_plaintext(UserConfirmed::by_owner(), profile.revision())
        .unwrap();
    assert_eq!(
        settings.encryption,
        EncryptionSetting::PlaintextAcknowledged
    );

    assert_eq!(profile.run().unwrap().outcome, RunOutcome::Succeeded);

    let files = profile.files("first");
    assert!(files[0].to_string_lossy().ends_with(".zip"));
    assert!(fs::read(&files[0]).unwrap().starts_with(b"PK"));
}

#[test]
fn retention_prunes_an_older_copy_of_the_same_day() {
    let profile = Profile::configured();
    profile.run().unwrap();
    profile.clock.advance(HOUR).unwrap();

    profile.run().unwrap();

    assert_eq!(profile.files("first").len(), 1);
    assert_eq!(profile.files("second").len(), 1);
}

#[test]
fn a_scheduled_run_that_finds_the_profile_busy_is_counted_after_a_restart() {
    let profile = Profile::configured();
    profile.run().unwrap();
    profile.clock.advance(25 * HOUR).unwrap();
    {
        let layout = profile.gui().0.layout().unwrap();
        let _held = layout
            .locks()
            .acquire(LockKind::MaintenanceExclusive)
            .unwrap();
        let busy = GuiBackend(profile.gui().0.clone()).run_backup(
            BackupTrigger::Scheduled,
            &quiet(),
            &CancelToken::default(),
        );
        assert_eq!(busy.unwrap_err(), BackendError::Busy);
    }

    let overview = profile.gui().backup_overview().unwrap();

    assert_eq!(overview.missed_runs, 1);
    assert_eq!(overview.health, BackupHealth::Healthy);
    assert_eq!(
        overview.next_due_at,
        profile.clock.now().checked_add_millis(HOUR)
    );
}

#[test]
fn the_pre_operation_backup_runs_under_the_locks_already_held() {
    let profile = Profile::new();
    let gui = profile.gui();
    let layout = gui.0.layout().unwrap();
    let locks = layout.locks();
    let _maintenance = locks.acquire(LockKind::MaintenanceExclusive).unwrap();
    let _dataset = locks.acquire(LockKind::DatasetExclusive).unwrap();
    let backups = gui.0.backups().unwrap();
    let token = CancelToken::default();
    assert_eq!(backups.archive(&quiet(), &token), Ok(None));

    let catalog = SqliteProfileCatalog::new(profile.root());
    catalog
        .add_destination(wl_application::NewDestination {
            id: wl_backend_api::DestinationId(wl_domain::RecordId::from_bytes([7; 16])),
            label: "first".to_owned(),
            path: profile.path("first"),
            kind: DestinationKind::External,
            added_at: profile.clock.now(),
        })
        .unwrap();
    catalog
        .update_settings(
            wl_application::SettingsChange::Plaintext {
                acknowledged_at: profile.clock.now(),
            },
            0,
        )
        .unwrap();

    let archived = backups.archive(&quiet(), &token).unwrap();
    assert!(matches!(archived, Some(BackupRunId(_))));
    assert_eq!(profile.files("first").len(), 1);

    fs::rename(profile.path("first"), profile.path("unplugged")).unwrap();
    assert_eq!(
        backups.archive(&quiet(), &token),
        Err(BackendError::PreOperationBackupFailed)
    );
}

/// The real files, reporting a schema-3 store that needs a later schema. No
/// such source exists before schema 4.
struct OutdatedFiles;

impl DatasetFiles for OutdatedFiles {
    fn inspect(&self, _: &DatasetLocation, _: InspectDepth) -> Result<DatasetState> {
        Ok(DatasetState::UpgradeRequired {
            found: 3,
            legacy_layout: false,
        })
    }
    fn create(&self, l: &DatasetLocation, info: NewDatasetInfo) -> Result<()> {
        SqliteDatasetFiles.create(l, info)
    }
    fn migrate(&self, _: &DatasetLocation, _: AuditEntry) -> Result<MigrationOutcome> {
        Ok(MigrationOutcome { from: 3, to: 4 })
    }
    fn snapshot(&self, s: &DatasetLocation, t: &Path) -> Result<SnapshotInfo> {
        SqliteDatasetFiles.snapshot(s, t)
    }
    fn verify_snapshot(&self, s: &Path) -> Result<SnapshotInfo> {
        SqliteDatasetFiles.verify_snapshot(s)
    }
    fn copy_aside(&self, s: &DatasetLocation, t: &Path) -> Result<CopyAsideReport> {
        SqliteDatasetFiles.copy_aside(s, t)
    }
    fn copied_aside(&self, s: &DatasetLocation, q: &Path) -> Result<bool> {
        SqliteDatasetFiles.copied_aside(s, q)
    }
}

#[test]
fn an_upgrade_from_an_archivable_schema_takes_a_full_backup_when_configured() {
    let profile = Profile::configured();
    let gui = profile.gui();
    let layout = gui.0.layout().unwrap();
    let datasets = DatasetService::new(
        OutdatedFiles,
        gui.0.catalog(),
        layout.locks(),
        gui.0.environment(layout),
    )
    .with_archive(Box::new(gui.0.backups().unwrap()));

    let report = datasets
        .upgrade(UserConfirmed::by_owner(), &quiet(), &CancelToken::default())
        .unwrap();

    assert!(matches!(
        report.pre_operation,
        PreOperationBackup::Archive(_)
    ));
    assert_eq!(profile.files("first").len(), 1);
}

#[test]
fn a_legacy_upgrade_takes_a_snapshot_and_publishes_nothing() {
    let profile = Profile::new();
    fs::remove_dir_all(profile.root()).unwrap();
    fs::create_dir(profile.root()).unwrap();
    fs::write(profile.root().join("business.sqlite"), M1_STORE).unwrap();
    profile.add("first");
    profile.identity();

    let report = profile
        .gui()
        .upgrade_dataset(UserConfirmed::by_owner(), &quiet(), &CancelToken::default())
        .unwrap();

    assert!(matches!(
        report.pre_operation,
        PreOperationBackup::ProtectionSnapshot(_)
    ));
    assert!(profile.files("first").is_empty());
}

#[test]
fn a_synthetic_dataset_is_archived_with_its_files_and_fixture_manifest() {
    let profile = Profile::new();
    fs::remove_dir_all(profile.root()).unwrap();
    let build = BuildInfo {
        git_sha: "0".to_owned(),
        toolchain: "stable".to_owned(),
        profile: "debug".to_owned(),
    };
    DiagnosticsBackend::at(profile.root(), build, profile.clock.clone())
        .seed(FixtureSize::Small, 1)
        .unwrap();
    profile.add("first");
    profile.identity();
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(profile.root()));
    let summary = store.read(|tx| tx.summary()).unwrap();

    assert_eq!(profile.run().unwrap().outcome, RunOutcome::Succeeded);

    let codec = ZipAgeCodec::new(SystemClock);
    let opened = tempfile::tempdir().unwrap();
    let plain = codec
        .open(
            &profile.files("first")[0],
            Some(&profile.path("keys/identity.txt")),
            opened.path(),
        )
        .unwrap();
    let manifest = codec.verify(&plain).unwrap();
    assert!(manifest.synthetic);
    assert_eq!(manifest.summary, summary);
    let entries: Vec<&str> = manifest.entries.iter().map(|e| e.path.as_str()).collect();
    let managed = entries.iter().filter(|path| path.starts_with("files/"));
    assert!(managed.count() > 0);
    for expected in [
        "database/business.sqlite",
        "export/csv/client.csv",
        "export/json/client.json",
        "fixtures/fixture-manifest.json",
        "schema/data-dictionary.json",
        "schema/schema.sql",
        "settings/profile-settings.json",
    ] {
        assert!(entries.contains(&expected), "{expected}");
    }
}

/// The committed schema-5 archive: two identical file rows over one blob.
const V5_ARCHIVE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/archives/v5-plain.zip"
);
const V5_FILE_ROWS: u64 = 61;
const V5_BLOBS: usize = 60;

fn restore(profile: &Profile, archive: PathBuf, identity: Option<PathBuf>) -> u64 {
    let gui = profile.gui();
    let staged = gui
        .stage_restore(
            StageRestore { archive, identity },
            &quiet(),
            &CancelToken::default(),
        )
        .unwrap();
    gui.activate_restore(staged.id, UserConfirmed::by_owner(), &quiet())
        .unwrap();
    staged.summary.files.count
}

fn active(profile: &Profile) -> DatasetLocation {
    let found = SqliteProfileCatalog::new(profile.root()).active();
    found.unwrap().unwrap().location
}

/// The v5 data with a recipient and one destination, chosen after the restore.
fn with_v5_data() -> Profile {
    let profile = Profile::new();
    assert_eq!(restore(&profile, V5_ARCHIVE.into(), None), V5_FILE_ROWS);
    profile.add("first");
    profile.identity();
    profile
}

fn blob_names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = tree(directory)
        .iter()
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

/// A blob no row refers to, as a file added after the snapshot is.
fn add_unreferenced_blob(dataset: &Path) -> String {
    let bytes = b"synthetic content without a row";
    let sha256 = sha256_hex(bytes);
    let shard = dataset.join("files").join(&sha256[..2]);
    fs::create_dir_all(&shard).unwrap();
    fs::write(shard.join(&sha256), bytes).unwrap();
    sha256
}

#[test]
fn fr_file_06_backup_restores_duplicate_orphan_and_partial_files() {
    let profile = with_v5_data();
    let dataset = active(&profile).directory().to_path_buf();
    let referenced = blob_names(&dataset.join("files"));
    assert_eq!(referenced.len(), V5_BLOBS);
    add_unreferenced_blob(&dataset);
    fs::create_dir_all(dataset.join("blob-tmp")).unwrap();
    fs::write(dataset.join("blob-tmp/partial"), b"interrupted").unwrap();

    assert_eq!(profile.run().unwrap().outcome, RunOutcome::Succeeded);
    let archive = profile.files("first").remove(0);
    let rows = restore(&profile, archive, Some(profile.path("keys/identity.txt")));

    assert_eq!(rows, V5_FILE_ROWS);
    let restored = active(&profile).directory().to_path_buf();
    assert_ne!(restored, dataset);
    assert_eq!(blob_names(&restored.join("files")), referenced);
    assert!(!restored.join("blob-tmp").exists());
}

#[test]
fn fr_file_06_altered_blob_fails_backup_naming_the_hash() {
    let profile = with_v5_data();
    profile.run().unwrap();
    let published = profile.files("first");
    let earlier = fs::read(&published[0]).unwrap();
    let blob = tree(&active(&profile).directory().join("files")).remove(0);
    let sha256 = blob.file_name().unwrap().to_str().unwrap().to_owned();
    let original = fs::read(&blob).unwrap();
    profile.clock.advance(HOUR).unwrap();

    for damaged in [Some(&original[..original.len() - 1]), None] {
        match damaged {
            Some(bytes) => fs::write(&blob, bytes).unwrap(),
            None => fs::remove_file(&blob).unwrap(),
        }

        let error = profile.run().unwrap_err();

        assert_eq!(error.code(), "BLOB_INTEGRITY");
        let BackendError::BlobIntegrity(named) = error else {
            panic!("{error} does not name a blob");
        };
        assert_eq!(named.to_hex(), sha256);
        assert_eq!(profile.files("first"), published);
        assert_eq!(fs::read(&published[0]).unwrap(), earlier);
        assert!(profile.staging_is_empty());
    }
    let overview = profile.gui().backup_overview().unwrap();
    assert_eq!(overview.health, BackupHealth::Failing);
}

#[test]
fn fr_file_06_a_file_added_after_the_snapshot_is_not_staged() {
    let profile = with_v5_data();
    let dataset = active(&profile);
    let workspace =
        ProfileWorkspace::new(ProfileLayout::open(profile.root(), profile.clock.clone()).unwrap());
    let staging = tempfile::tempdir().unwrap();
    let database = workspace.database_target(staging.path()).unwrap();
    SqliteDatasetFiles.snapshot(&dataset, &database).unwrap();
    let added = add_unreferenced_blob(dataset.directory());

    workspace
        .stage_files(&dataset, staging.path(), true)
        .unwrap();

    let staged = blob_names(&staging.path().join("files"));
    assert_eq!(staged.len(), V5_BLOBS);
    assert!(!staged.contains(&added));
}

#[test]
fn content_of_a_real_dataset_is_never_cleared() {
    let profile = Profile::new();
    let dataset = active(&profile);
    add_unreferenced_blob(dataset.directory());

    let refused = ProfileArtifacts.clear(&dataset);

    assert_eq!(refused, Err(BackendError::SyntheticRequired));
    assert_eq!(tree(&dataset.directory().join("files")).len(), 1);
}
