//! Audit rows of backup and restore, what the next start makes of a process
//! killed at a commit boundary, and when a refused scheduled run is retried.

use super::artifacts::ProfileArtifacts;
use super::backup_tests::{Profile, quiet};
use super::backups::ProfileWorkspace;
use super::process_tests::{TestChild, acknowledge_and_wait};
use super::restore_kill_tests::{ARCHIVE, profile_with_archive};
use super::*;
use std::{fs, path::Path};
use wl_application::{
    Activation, ActiveDataset, CopyRecord, DatasetFiles, DatasetLocation, ProfileCatalog,
    ProtectionRecord, Publisher, RestorePorts, RestoreService, RunRecord, SealedArchive,
    StagedRestoreRecord, StagedRestoreState,
};
use wl_backend_api::{
    BackupAdmin, BackupRunId, BackupTrigger, CopyFailure, CopyStatus, Language, ProtectionInfo,
    RestoreAdmin, RunOutcome, StageRestore, StagedRestoreId,
};
use wl_backup::{FolderPublisher, ZipAgeCodec};
use wl_domain::RecordId;
use wl_persistence::SqliteDatasetFiles;

const HOUR: i64 = 3_600_000;

/// Action, outcome and detail code.
type AuditRow = (String, String, String);

fn audit_rows(dataset: &Path) -> Vec<AuditRow> {
    let out = tempfile::tempdir().unwrap();
    let snapshot = out.path().join("snapshot.sqlite");
    SqliteDatasetFiles
        .snapshot(&DatasetLocation::new(dataset), &snapshot)
        .unwrap();
    SqliteDatasetFiles
        .export(&snapshot, out.path(), wl_persistence::SUPPORTED_SCHEMA)
        .unwrap();
    let csv = fs::read_to_string(out.path().join("export/csv/audit_event.csv")).unwrap();
    csv.lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split(',').collect();
            (fields[4].into(), fields[7].into(), fields[8].into())
        })
        .collect()
}

fn active_directory(root: &Path) -> PathBuf {
    let active = SqliteProfileCatalog::new(root).active().unwrap().unwrap();
    active.location.directory().to_path_buf()
}

fn count(dataset: &Path, action: &str, outcome: &str, detail: &str) -> usize {
    let row = (action.to_owned(), outcome.to_owned(), detail.to_owned());
    audit_rows(dataset)
        .iter()
        .filter(|found| **found == row)
        .count()
}

fn stage(
    gui: &GuiBackend,
    archive: &Path,
    identity: Option<PathBuf>,
) -> Result<wl_backend_api::StagedRestore> {
    let request = StageRestore {
        archive: archive.to_path_buf(),
        identity,
    };
    gui.stage_restore(request, &quiet(), &CancelToken::default())
}

#[test]
fn an_adoption_records_its_protection_snapshot_in_the_new_dataset() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("business.sqlite"), M1_STORE).unwrap();
    let gui = GuiBackend::initialize(directory.path(), Arc::new(SystemClock)).unwrap();

    gui.upgrade_dataset(UserConfirmed::by_owner(), &quiet(), &CancelToken::default())
        .unwrap();

    let dataset = active_directory(directory.path());
    assert_eq!(count(&dataset, "backup.snapshot", "succeeded", ""), 1);
}

#[test]
fn a_restore_over_an_unconfigured_profile_records_the_snapshot_of_what_it_replaces() {
    let source = profile_with_archive();
    let target = Profile::new();
    let prior = active_directory(&target.root());
    let gui = target.gui();
    let staged = stage(&gui, &source.root().join(ARCHIVE), None).unwrap();

    gui.activate_restore(staged.id, UserConfirmed::by_owner(), &quiet())
        .unwrap();

    assert_eq!(count(&prior, "backup.snapshot", "succeeded", ""), 1);
}

#[test]
fn a_refused_backup_leaves_a_refused_audit_row() {
    let profile = Profile::new();
    profile.add("first");

    assert_eq!(profile.run(), Err(BackendError::RecipientInvalid));

    let dataset = active_directory(&profile.root());
    let code = BackendError::RecipientInvalid.code();
    assert_eq!(count(&dataset, "backup.publish", "refused", code), 1);
}

#[test]
fn a_refused_stage_and_a_failed_activation_leave_restore_audit_rows() {
    let profile = Profile::configured();
    profile.run().unwrap();
    let archive = profile.files("first").remove(0);
    let gui = profile.gui();
    let dataset = active_directory(&profile.root());

    let refused = stage(&gui, &archive, None).unwrap_err();

    assert_eq!(
        count(&dataset, "restore.activate", "refused", refused.code()),
        1
    );

    let identity = Some(profile.path("keys/identity.txt"));
    let staged = stage(&gui, &archive, identity).unwrap();
    for folder in ["first", "second"] {
        fs::remove_dir_all(profile.path(folder)).unwrap();
    }
    let failed = gui.activate_restore(staged.id, UserConfirmed::by_owner(), &quiet());

    assert_eq!(failed, Err(BackendError::PreOperationBackupFailed));
    let code = BackendError::PreOperationBackupFailed.code();
    assert_eq!(count(&dataset, "restore.activate", "failed", code), 1);
}

#[test]
fn a_refused_scheduled_run_is_retried_after_an_hour() {
    let profile = Profile::new();
    profile.add("first");
    let gui = profile.gui();
    let run = |trigger| gui.run_backup(trigger, &quiet(), &CancelToken::default());

    assert_eq!(
        run(BackupTrigger::Manual),
        Err(BackendError::RecipientInvalid)
    );
    assert_eq!(gui.backup_overview().unwrap().missed_runs, 0);
    assert_eq!(
        run(BackupTrigger::Scheduled),
        Err(BackendError::RecipientInvalid)
    );
    profile.identity();

    let overview = gui.backup_overview().unwrap();
    assert_eq!(overview.missed_runs, 1);
    assert!(!overview.overdue);
    assert_eq!(
        overview.next_due_at,
        profile.clock.now().checked_add_millis(HOUR)
    );
    profile.clock.advance(HOUR).unwrap();
    assert!(gui.backup_overview().unwrap().overdue);
}

/// Publishes for real, then stops before the run can record the copy.
struct HangAfterPublishing(FolderPublisher<SystemClock>);

impl Publisher for HangAfterPublishing {
    fn publish(
        &self,
        archive: &SealedArchive,
        destination: &Path,
        run: BackupRunId,
    ) -> Result<CopyRecord> {
        self.0.publish(archive, destination, run)?;
        acknowledge_and_wait("published");
    }

    fn prune(&self, _: &Path, _: &CopyRecord, _: &[CopyRecord]) -> Result<Vec<CopyRecord>> {
        Ok(Vec::new())
    }
}

/// The child of the publication kills.
pub(crate) fn hang_after_publishing(root: &Path) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let publisher = HangAfterPublishing(FolderPublisher::new(SystemClock));
    let backups = gui
        .0
        .backups_with(ZipAgeCodec::new(SystemClock), publisher)
        .unwrap();
    let _ = backups.run_backup(BackupTrigger::Manual, &quiet(), &CancelToken::default());
}

fn killed_between_publication_and_record(profile: &Profile) -> PathBuf {
    TestChild::kill_after_acknowledgement(&profile.root(), "backup-hang-published");
    profile.files("first").remove(0)
}

fn plaintext_profile() -> Profile {
    let profile = Profile::new();
    profile.add("first");
    profile
        .gui()
        .set_plaintext(UserConfirmed::by_owner(), profile.revision())
        .unwrap();
    profile
}

#[test]
fn a_published_copy_left_unrecorded_by_a_kill_is_removed_at_the_next_start() {
    for profile in [Profile::configured(), plaintext_profile()] {
        killed_between_publication_and_record(&profile);

        let gui = profile.gui();

        assert!(profile.files("first").is_empty());
        let run = gui.backup_overview().unwrap().last_run.unwrap();
        assert_eq!(run.outcome, RunOutcome::Failed);
        assert_eq!(
            run.copies[0].copy,
            CopyStatus::Failed(CopyFailure::Interrupted)
        );
    }
}

#[test]
fn a_file_that_is_not_what_the_killed_run_wrote_is_never_removed() {
    let profile = Profile::configured();
    let published = killed_between_publication_and_record(&profile);
    fs::write(&published, b"someone else's file").unwrap();

    profile.gui();

    assert_eq!(profile.files("first"), std::slice::from_ref(&published));
    assert_eq!(fs::read(published).unwrap(), b"someone else's file");
}

/// The real registry, stopping right after the activation committed: before
/// anything records how the review ended.
struct HangingCatalog(SqliteProfileCatalog);

impl ProfileCatalog for HangingCatalog {
    fn prepare(&self) -> Result<()> {
        self.0.prepare()
    }
    fn active(&self) -> Result<Option<ActiveDataset>> {
        self.0.active()
    }
    fn register_and_activate(&self, change: Activation) -> Result<ActiveDataset> {
        self.0.register_and_activate(change)
    }
    fn record_protection_snapshot(&self, record: ProtectionRecord) -> Result<()> {
        self.0.record_protection_snapshot(record)
    }
    fn latest_protection_snapshot(&self) -> Result<Option<ProtectionInfo>> {
        self.0.latest_protection_snapshot()
    }
    fn language(&self) -> Result<Language> {
        self.0.language()
    }
    fn set_language(&self, language: Language) -> Result<()> {
        self.0.set_language(language)
    }
    fn runs(&self) -> Result<Vec<RunRecord>> {
        self.0.runs()
    }
    fn record_staged_restore(&self, staged: &StagedRestoreRecord) -> Result<()> {
        self.0.record_staged_restore(staged)
    }
    fn end_staged_restore(&self, id: StagedRestoreId, _: StagedRestoreState) -> Result<()> {
        acknowledge_and_wait(&id.0.to_string());
    }
}

/// The child of the activation kill.
pub(crate) fn hang_after_registry_commit(root: &Path) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let layout = gui.0.layout().unwrap();
    let datasets = DatasetService::new(
        SqliteDatasetFiles,
        HangingCatalog(gui.0.catalog()),
        layout.locks(),
        gui.0.environment(layout.clone()),
    )
    .with_archive(Box::new(gui.0.backups().unwrap()));
    let ports = RestorePorts {
        codec: Box::new(ZipAgeCodec::new(SystemClock)),
        workspace: Box::new(ProfileWorkspace::new(layout)),
        artifacts: Box::new(ProfileArtifacts),
    };
    let restores = RestoreService::new(datasets, ports, Arc::default());
    let request = StageRestore {
        archive: root.join(ARCHIVE),
        identity: None,
    };
    let staged = restores
        .stage_restore(request, &quiet(), &CancelToken::default())
        .unwrap();
    let _ = restores.activate_restore(staged.id, UserConfirmed::by_owner(), &quiet());
}

#[test]
fn a_kill_right_after_the_activation_commit_leaves_the_restore_activated() {
    let profile = profile_with_archive();
    let id = TestChild::kill_after_acknowledgement(&profile.root(), "restore-hang-activated");
    let id = StagedRestoreId(RecordId::parse(&id).unwrap());

    profile.gui();

    assert!(profile.staging_is_empty());
    let state = SqliteProfileCatalog::new(profile.root()).staged_restore_state(id);
    assert_eq!(state, Ok(Some(StagedRestoreState::Activated)));
}
