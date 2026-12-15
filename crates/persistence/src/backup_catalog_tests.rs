use std::path::PathBuf;

use wl_application::{
    AuditOutcome, CopyRecord, CopyState, DatasetFiles, DatasetLocation, DestinationRecord,
    MaintenanceEntry, NewDestination, ProfileCatalog, RunRecord, RunState, SettingsChange,
    StagedRestoreRecord, StagedRestoreState,
};
use wl_backend_api::{
    ArchiveRejection, BackendError, BackupHealth, BackupOverview, BackupRunId, BackupRunReport,
    BackupSettingsView, BackupTrigger, CopyFailure, CopyStatus, DestinationId, DestinationKind,
    DestinationStatus, EncryptionSetting, OnboardingState, PathRejection, RemoteStatus,
    RetentionPolicy, RunOutcome, StagedRestoreId,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{SqliteDatasetFiles, SqliteProfileCatalog};

const NOW: &str = "2026-12-12T10:00:00.000Z";
const LATER: &str = "2026-12-12T10:05:00.000Z";

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn destination(byte: u8, path: &str) -> NewDestination {
    NewDestination {
        id: DestinationId(id(byte)),
        label: format!("Disk {byte}"),
        path: PathBuf::from(path),
        kind: DestinationKind::External,
        added_at: at(NOW),
    }
}

fn copy(run: u8, state: CopyState) -> CopyRecord {
    let verified = state == CopyState::LocallyVerified;
    CopyRecord {
        run: BackupRunId(id(run)),
        file_name: format!("wordlegger-20261212T100000Z-{run:08}.zip.age"),
        state,
        bytes: verified.then_some(42),
        sha256: verified.then(|| "a".repeat(64)),
        verified_at: verified.then(|| at(LATER)),
    }
}

fn run(byte: u8, state: RunState, copies: Vec<(DestinationId, CopyRecord)>) -> RunRecord {
    RunRecord {
        id: BackupRunId(id(byte)),
        trigger: BackupTrigger::Manual,
        started_at: at(NOW),
        state,
        instance: id(9),
        audit_seq: None,
        plaintext_sha256: None,
        ciphertext_sha256: None,
        reason_code: None,
        copies,
    }
}

#[test]
fn settings_default_to_daily_backups_with_no_encryption_choice() {
    let root = tempfile::tempdir().unwrap();
    let settings = SqliteProfileCatalog::new(root.path()).settings().unwrap();

    assert_eq!(settings.encryption, EncryptionSetting::Unset);
    assert_eq!(settings.recipient, None);
    assert_eq!(settings.interval_hours, 24);
    assert_eq!(
        settings.retention,
        RetentionPolicy {
            daily: 14,
            weekly: 8,
            monthly: 12
        }
    );
    assert_eq!(settings.onboarding, OnboardingState::NotStarted);
    assert_eq!(settings.revision, 0);
    assert!(root.path().read_dir().unwrap().next().is_none());
}

#[test]
fn settings_changes_are_persisted_and_advance_the_revision() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());

    let recipient = SettingsChange::Recipient("age1synthetic".into());
    assert_eq!(catalog.update_settings(recipient, 0).unwrap().revision, 1);
    catalog
        .update_settings(SettingsChange::IntervalHours(12), 1)
        .unwrap();
    catalog
        .update_settings(SettingsChange::Onboarding(OnboardingState::Deferred), 2)
        .unwrap();

    let settings = SqliteProfileCatalog::new(root.path()).settings().unwrap();
    assert_eq!(settings.encryption, EncryptionSetting::Recipient);
    assert_eq!(settings.recipient.as_deref(), Some("age1synthetic"));
    assert_eq!(settings.interval_hours, 12);
    assert_eq!(settings.onboarding, OnboardingState::Deferred);
    assert_eq!(settings.revision, 3);

    let plaintext = SettingsChange::Plaintext {
        acknowledged_at: at(NOW),
    };
    let settings = catalog.update_settings(plaintext, 3).unwrap();
    assert_eq!(
        settings.encryption,
        EncryptionSetting::PlaintextAcknowledged
    );
    assert_eq!(settings.recipient, None);
}

#[test]
fn a_stale_revision_is_a_conflict_that_changes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let first = catalog
        .update_settings(SettingsChange::IntervalHours(12), 0)
        .unwrap();

    assert_eq!(
        catalog.update_settings(SettingsChange::IntervalHours(48), 0),
        Err(BackendError::Conflict)
    );
    assert_eq!(catalog.settings(), Ok(first));
}

#[test]
fn an_interval_outside_one_to_168_hours_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());

    for hours in [0, 169] {
        assert_eq!(
            catalog.update_settings(SettingsChange::IntervalHours(hours), 0),
            Err(BackendError::InvalidValue)
        );
    }
    assert_eq!(catalog.settings(), Ok(BackupSettingsView::default()));
}

#[test]
fn a_language_choice_leaves_the_settings_revision_alone() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    catalog.set_language(wl_backend_api::Language::En).unwrap();

    assert_eq!(catalog.settings(), Ok(BackupSettingsView::default()));
}

#[test]
fn removing_a_destination_keeps_its_copies_and_frees_its_path() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let added: DestinationRecord = catalog
        .add_destination(destination(1, "/media/backup"))
        .unwrap();
    assert_eq!(
        catalog.add_destination(destination(2, "/media/backup")),
        Err(BackendError::DestinationRejected(PathRejection::Duplicate))
    );
    let first = copy(3, CopyState::LocallyVerified);
    catalog
        .record_run(&run(3, RunState::Running, vec![(added.id, first.clone())]))
        .unwrap();

    assert_eq!(
        catalog.remove_destination(added.id, added.revision + 1, at(LATER)),
        Err(BackendError::Conflict)
    );
    catalog
        .remove_destination(added.id, added.revision, at(LATER))
        .unwrap();

    assert_eq!(catalog.destinations(), Ok(vec![]));
    assert_eq!(catalog.copies(added.id), Ok(vec![first]));
    let again = catalog
        .add_destination(destination(2, "/media/backup"))
        .unwrap();
    assert_eq!(catalog.destinations(), Ok(vec![again]));
    assert_eq!(
        catalog.remove_destination(added.id, added.revision + 1, at(LATER)),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn a_recorded_run_and_its_copies_survive_a_reopen() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let kept = catalog.add_destination(destination(1, "/a")).unwrap().id;
    let failed = catalog.add_destination(destination(2, "/b")).unwrap().id;
    let pending = vec![
        (kept, copy(3, CopyState::Pending)),
        (failed, copy(3, CopyState::Pending)),
    ];
    catalog
        .record_run(&run(3, RunState::Running, pending))
        .unwrap();
    let verified = copy(3, CopyState::LocallyVerified);
    let collision = copy(3, CopyState::Failed(CopyFailure::NameCollision));

    let finished = RunState::Finished {
        at: at(LATER),
        outcome: RunOutcome::Partial,
    };
    let copies = vec![(kept, verified.clone()), (failed, collision.clone())];
    catalog.record_run(&run(3, finished, copies)).unwrap();

    let reopened = SqliteProfileCatalog::new(root.path());
    assert_eq!(reopened.copies(kept), Ok(vec![verified]));
    assert_eq!(reopened.copies(failed), Ok(vec![collision]));
}

#[test]
fn a_run_naming_an_unknown_destination_records_nothing() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let known = catalog.add_destination(destination(1, "/a")).unwrap().id;
    let copies = vec![
        (known, copy(3, CopyState::Pending)),
        (DestinationId(id(7)), copy(3, CopyState::Pending)),
    ];

    assert!(
        catalog
            .record_run(&run(3, RunState::Running, copies))
            .is_err()
    );
    assert_eq!(catalog.copies(known), Ok(vec![]));
}

#[test]
fn a_maintenance_entry_is_appended_to_the_log() {
    let root = tempfile::tempdir().unwrap();
    let entry = MaintenanceEntry {
        occurred_at: at(NOW),
        operation: "backup.prune",
        outcome: AuditOutcome::Failed,
        instance: Some(id(9)),
        detail_code: Some("IO"),
    };

    SqliteProfileCatalog::new(root.path()).log(entry).unwrap();

    let database = rusqlite::Connection::open(root.path().join("profile.sqlite")).unwrap();
    let row: (String, String, String, String, String) = database
        .query_row(
            "SELECT occurred_at, operation, outcome, instance_id, detail_code
                FROM maintenance_log",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(
        row,
        (
            NOW.into(),
            "backup.prune".into(),
            "failed".into(),
            id(9).to_string(),
            "IO".into()
        )
    );
}

#[test]
fn backup_views_serialize_timestamps_as_rfc3339() {
    let status = DestinationStatus {
        id: DestinationId(id(1)),
        label: "Disk".into(),
        path_display: "/media/backup".into(),
        kind: DestinationKind::Synced,
        copy: CopyStatus::LocallyVerified,
        remote: RemoteStatus::Unknown,
        last_verified_at: Some(at(NOW)),
        revision: 0,
    };
    let overview = BackupOverview {
        settings: BackupSettingsView::default(),
        destinations: vec![status.clone()],
        health: BackupHealth::Healthy,
        last_run: Some(BackupRunReport {
            linked_content_missing: Vec::new(),
            id: BackupRunId(id(3)),
            trigger: BackupTrigger::Manual,
            started_at: at(NOW),
            finished_at: at(LATER),
            outcome: RunOutcome::Succeeded,
            copies: vec![status],
        }),
        last_verified_at: Some(at(NOW)),
        next_due_at: Some(at(LATER)),
        overdue: false,
        missed_runs: 0,
    };

    let json = serde_json::to_value(overview).unwrap();

    assert_eq!(json["last_verified_at"], NOW);
    assert_eq!(json["next_due_at"], LATER);
    assert_eq!(json["last_run"]["started_at"], NOW);
    assert_eq!(json["last_run"]["finished_at"], LATER);
    assert_eq!(json["destinations"][0]["last_verified_at"], NOW);
}

#[test]
fn a_staged_restore_ends_once_and_never_creates_a_registry() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    let staged = StagedRestoreId(id(4));
    catalog
        .end_staged_restore(staged, StagedRestoreState::Discarded)
        .unwrap();
    assert!(!root.path().join("profile.sqlite").exists());

    catalog
        .record_staged_restore(&StagedRestoreRecord {
            id: staged,
            created_at: at(NOW),
            files_digest: "a".repeat(64),
            schema_version: 3,
            synthetic: false,
            database_sha256: "b".repeat(64),
        })
        .unwrap();
    for end in [StagedRestoreState::Failed, StagedRestoreState::Discarded] {
        catalog.end_staged_restore(staged, end).unwrap();
    }

    let state: String = rusqlite::Connection::open(root.path().join("profile.sqlite"))
        .unwrap()
        .query_row("SELECT state FROM staged_restore", [], |row| row.get(0))
        .unwrap();
    assert_eq!(state, "failed");
}

#[test]
fn a_staged_database_with_a_journal_beside_it_has_no_digest() {
    let root = tempfile::tempdir().unwrap();
    let staged = DatasetLocation::new(root.path());
    let altered = Err(BackendError::ArchiveRejected(
        ArchiveRejection::HashMismatch,
    ));
    assert_eq!(SqliteDatasetFiles.staged_digest(&staged), altered);

    std::fs::write(staged.database(), b"data").unwrap();
    assert_eq!(
        SqliteDatasetFiles.staged_digest(&staged),
        Ok(crate::sha256_hex(b"data"))
    );
    for journal in ["business.sqlite-wal", "business.sqlite-journal"] {
        std::fs::write(root.path().join(journal), b"frames").unwrap();
        assert_eq!(SqliteDatasetFiles.staged_digest(&staged), altered);
        std::fs::remove_file(root.path().join(journal)).unwrap();
    }
}
