//! The owner's signoff and activation of a staged migration over real files in
//! a temporary profile: the report hash binds a signoff, activation needs an
//! accepted one, the prior dataset is retained, and every refusal leaves the
//! live dataset as it was (FR-92).

use std::fs;

use wl_application::{
    AuditActor, BusinessStore, DatasetFiles, DatasetLocation, FixtureArtifacts, IdMapping,
    InspectDepth, MigrationIdMap, MigrationPayloads, MigrationRunState, MigrationSignoffs,
    MigrationSkipLog, MigrationStaging, NewDatasetInfo, NewMigrationRun, OpaquePayload,
    ProfileCatalog, StoredMigrationRun, StoredSignoff,
};
use wl_backend_api::{
    BackendError, CancelToken, DatasetState, MigrationAdmin, MigrationRunId, MigrationSkipReason,
    PreOperationBackup, RestoreAdmin, RuleViolation, Signoff, SkipLine, SourceEncoding,
    SourceFileInfo, StageRestore, UserConfirmed,
};
use wl_domain::{ImportedRecords, RecordId, UtcTimestamp};
use wl_persistence::import_load::{ContentSink, ImportBatch, ImportPayload, import_load};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog, sha256_hex};

use super::{activate, decide, staged_location};
use crate::artifacts::ProfileArtifacts;
use crate::backup_tests::{Profile, quiet};
use crate::{GuiBackend, LocalBackend};

const REPORT: &str = "ab";
const OPAQUE: [u8; 3] = [0x00, 0xFF, 0x10];

fn hash(letter: &str) -> String {
    letter.repeat(32)
}

fn run_id() -> MigrationRunId {
    MigrationRunId(RecordId::from_bytes([7; 16]))
}

fn at() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-01-20T12:00:00.000Z").unwrap()
}

/// Writes the content of a payload into the dataset being staged.
struct Content(DatasetLocation);

impl ContentSink for Content {
    fn put(&mut self, sha256: &str, bytes: &[u8]) -> wl_backend_api::Result<()> {
        ProfileArtifacts.write_content(&self.0, sha256, bytes)
    }
}

/// A reconciled run staged in `imports/<run>` of the profile.
fn staged(profile: &Profile, report: &str) -> DatasetLocation {
    let layout = wl_platform::ProfileLayout::open(profile.root(), profile.clock.clone()).unwrap();
    let location = staged_location(&layout, run_id());
    fs::create_dir_all(location.directory()).unwrap();
    let info = NewDatasetInfo {
        lineage_id: RecordId::from_bytes([9; 16]),
        synthetic: false,
        created_at: at(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Gui,
    };
    SqliteDatasetFiles.create(&location, info).unwrap();
    let store = SqliteBusinessStore::staged(location.clone());
    let blob = sha256_hex(&OPAQUE);
    let batch = ImportBatch {
        run: NewMigrationRun {
            id: run_id(),
            source_set_sha256: "cd".repeat(32),
            mapping_version: "to3000.v1".into(),
            mapping_sha256: "ef".repeat(32),
            tool_version: "9.9.9".into(),
            created_at: at(),
        },
        files: vec![SourceFileInfo {
            name: "CINVOICE.csv".into(),
            sha256: "12".repeat(32),
            len: 10,
            encoding: SourceEncoding::Cp1252,
            rows: 1,
        }],
        ids: vec![IdMapping {
            source_table: "CINVOICE".into(),
            source_key: "INV-0007".into(),
            target_kind: "invoice".into(),
            target_id: RecordId::from_bytes([3; 16]),
        }],
        payloads: vec![ImportPayload {
            payload: OpaquePayload {
                source_table: "CSAVEDFILTER".into(),
                source_key: "F-1".into(),
                column: "definition".into(),
                blob_sha256: blob,
            },
            bytes: OPAQUE.to_vec(),
        }],
        skipped: vec![SkipLine {
            table: "CMAILACCOUNT".into(),
            reason: MigrationSkipReason::MailCredential,
            count: 3,
        }],
        numbers: Vec::new(),
        records: ImportedRecords::default(),
    };
    import_load(
        &store,
        &batch,
        &mut Content(location.clone()),
        AuditActor::Gui,
        at(),
    )
    .unwrap();
    store
        .write(|tx| {
            tx.move_run(
                run_id(),
                MigrationRunState::Staged,
                MigrationRunState::Reconciled,
                Some(report),
                at(),
            )
        })
        .unwrap();
    location
}

fn backend(profile: &Profile) -> LocalBackend {
    let GuiBackend(local) = profile.gui();
    local
}

fn clean() -> wl_backend_api::Result<bool> {
    Ok(false)
}

fn active_instance(profile: &Profile) -> RecordId {
    SqliteProfileCatalog::new(profile.root())
        .active()
        .unwrap()
        .unwrap()
        .instance
}

fn state_of(location: &DatasetLocation) -> MigrationRunState {
    let store = SqliteBusinessStore::staged(location.clone());
    store.read(|tx| tx.run(run_id())).unwrap().unwrap().state
}

#[test]
fn fr_mig_02_signoff_required() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    let prior = active_instance(&profile);

    let refused = activate(
        &backend(&profile),
        run_id(),
        &CancelToken::default(),
        &quiet(),
    );

    assert_eq!(refused.unwrap_err(), BackendError::MigrationSignoffRequired);
    assert_eq!(active_instance(&profile), prior);
    assert_eq!(state_of(&location), MigrationRunState::Reconciled);
}

#[test]
fn fr_mig_02_a_discrepancy_blocks_accept_and_changes_nothing() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    let prior = active_instance(&profile);

    let refused = decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Accept,
        &|| Ok(true),
        &CancelToken::default(),
        &quiet(),
    );

    assert_eq!(refused.unwrap_err(), BackendError::MigrationSignoffRequired);
    assert_eq!(active_instance(&profile), prior);
    assert_eq!(state_of(&location), MigrationRunState::Reconciled);
}

#[test]
fn fr_mig_02_an_old_report_hash_is_stale_and_changes_nothing() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    let prior = active_instance(&profile);

    let refused = decide(
        &backend(&profile),
        run_id(),
        &hash("cd"),
        Signoff::Accept,
        &clean,
        &CancelToken::default(),
        &quiet(),
    );

    assert_eq!(refused.unwrap_err(), BackendError::MigrationReportStale);
    assert_eq!(active_instance(&profile), prior);
    assert_eq!(state_of(&location), MigrationRunState::Reconciled);
    let signed = SqliteBusinessStore::staged(location)
        .read(|tx| tx.signoff(run_id()))
        .unwrap();
    assert!(signed.is_none());
}

#[test]
fn fr_mig_02_an_accepted_signoff_activates_and_the_prior_dataset_still_opens() {
    let profile = Profile::new();
    staged(&profile, &hash(REPORT));
    let prior = active_instance(&profile);
    let prior_location = SqliteProfileCatalog::new(profile.root())
        .active()
        .unwrap()
        .unwrap()
        .location;

    let report = decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Accept,
        &clean,
        &CancelToken::default(),
        &quiet(),
    )
    .unwrap();

    assert_ne!(active_instance(&profile), prior);
    assert!(report.retained_previous.is_some());
    assert!(matches!(
        report.pre_operation,
        Some(PreOperationBackup::ProtectionSnapshot(_) | PreOperationBackup::Archive(_))
    ));
    let reopened = SqliteDatasetFiles.inspect(&prior_location, InspectDepth::Ordinary);
    assert!(matches!(reopened, Ok(DatasetState::Ready { .. })));
    let layout = wl_platform::ProfileLayout::open(profile.root(), profile.clock.clone()).unwrap();
    assert!(!staged_location(&layout, run_id()).directory().exists());
    let live = SqliteBusinessStore::registered(SqliteProfileCatalog::new(profile.root()));
    let run = live.read(|tx| tx.run(run_id())).unwrap().unwrap();
    assert_eq!(run.state, MigrationRunState::Activated);
    let signed = live.read(|tx| tx.signoff(run_id())).unwrap().unwrap();
    assert_eq!(
        (signed.decision, signed.report_sha256),
        (Signoff::Accept, hash(REPORT))
    );
}

#[test]
fn fr_mig_02_reject_ends_the_run_and_leaves_the_live_dataset() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    let prior = active_instance(&profile);

    let report = decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Reject,
        &clean,
        &CancelToken::default(),
        &quiet(),
    )
    .unwrap();

    assert!(report.retained_previous.is_none() && report.pre_operation.is_none());
    assert_eq!(active_instance(&profile), prior);
    assert_eq!(state_of(&location), MigrationRunState::Rejected);
    let again = activate(
        &backend(&profile),
        run_id(),
        &CancelToken::default(),
        &quiet(),
    );
    assert_eq!(again.unwrap_err(), BackendError::MigrationSignoffRequired);
}

#[test]
fn fr_mig_02_abandon_ends_the_run_and_removes_the_staging() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    let prior = active_instance(&profile);
    let gui = profile.gui();

    gui.migration_abandon(run_id()).unwrap();

    assert_eq!(active_instance(&profile), prior);
    assert!(!location.directory().exists());
    let missing = gui.migration_abandon(run_id());
    assert_eq!(missing.unwrap_err(), BackendError::NotFound);
}

#[test]
fn fr_mig_02_a_retry_after_a_failed_activation_finds_the_signoff() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    let cancel = CancelToken::default();
    cancel.cancel();

    let cancelled = decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Accept,
        &clean,
        &cancel,
        &quiet(),
    );

    assert_eq!(cancelled.unwrap_err(), BackendError::Cancelled);
    assert_eq!(state_of(&location), MigrationRunState::SignedOff);
    let retried = decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Accept,
        &clean,
        &CancelToken::default(),
        &quiet(),
    );
    assert!(retried.is_ok());
}

#[test]
fn fr_mig_02_a_finished_run_cannot_be_signed_again() {
    let profile = Profile::new();
    let location = staged(&profile, &hash(REPORT));
    decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Reject,
        &clean,
        &CancelToken::default(),
        &quiet(),
    )
    .unwrap();

    let again = decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Accept,
        &clean,
        &CancelToken::default(),
        &quiet(),
    );

    assert_eq!(
        again.unwrap_err(),
        BackendError::Rule(RuleViolation::InvalidTransition)
    );
    assert_eq!(state_of(&location), MigrationRunState::Rejected);
    let _ = UserConfirmed::by_owner();
}

/// What a restored dataset must still hold of an import.
#[derive(Debug, PartialEq)]
struct Provenance {
    run: StoredMigrationRun,
    files: Vec<SourceFileInfo>,
    signoff: StoredSignoff,
    target: Option<IdMapping>,
    payloads: Vec<OpaquePayload>,
    skipped: Vec<SkipLine>,
    blob: Vec<u8>,
}

fn provenance(root: &std::path::Path) -> Provenance {
    let catalog = SqliteProfileCatalog::new(root);
    let directory = catalog.active().unwrap().unwrap().location;
    let store = SqliteBusinessStore::registered(catalog);
    let read = store
        .read(|tx| {
            Ok((
                tx.run(run_id())?.unwrap(),
                tx.source_files(run_id())?,
                tx.signoff(run_id())?.unwrap(),
                tx.target_of("CINVOICE", "INV-0007")?,
                tx.payloads(run_id())?,
                tx.skipped(run_id())?,
            ))
        })
        .unwrap();
    let digest = sha256_hex(&OPAQUE);
    let path = directory
        .directory()
        .join("files")
        .join(&digest[..2])
        .join(&digest);
    Provenance {
        run: read.0,
        files: read.1,
        signoff: read.2,
        target: read.3,
        payloads: read.4,
        skipped: read.5,
        blob: fs::read(path).unwrap(),
    }
}

/// FIN-FX-T06, the part the persistence load can carry today: an import that
/// was signed off and activated is backed up and restored into another profile
/// with its provenance, byte-exact payload and skip log unchanged.
#[test]
fn fin_fx_t06_import_backup_restore_keeps_the_provenance() {
    let profile = Profile::configured();
    staged(&profile, &hash(REPORT));
    decide(
        &backend(&profile),
        run_id(),
        &hash(REPORT),
        Signoff::Accept,
        &clean,
        &CancelToken::default(),
        &quiet(),
    )
    .unwrap();
    let before = provenance(&profile.root());
    assert_eq!(before.run.state, MigrationRunState::Activated);
    // The activation published a backup of the prior dataset; the restore
    // takes the one made afterwards.
    let pre_operation = profile.files("first");
    profile.run().unwrap();
    let archive = (profile.files("first").into_iter())
        .find(|file| !pre_operation.contains(file))
        .unwrap();
    let target = Profile::new();
    let gui = target.gui();

    let reviewed = gui
        .stage_restore(
            StageRestore {
                archive,
                identity: Some(profile.path("keys/identity.txt")),
            },
            &quiet(),
            &CancelToken::default(),
        )
        .unwrap();
    gui.activate_restore(reviewed.id, UserConfirmed::by_owner(), &quiet())
        .unwrap();

    let after = provenance(&target.root());
    assert_eq!(after, before);
    assert_eq!(after.blob, OPAQUE);
    assert_eq!(after.skipped.len(), 1);
}
