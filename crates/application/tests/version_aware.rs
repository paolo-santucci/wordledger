//! The schema version a backup and a restore pass to the dataset port (FR-38,
//! FR-39). Fake ports only: no build yet has a store older than it supports.

#[path = "support/no_documents.rs"]
mod no_documents;

#[macro_use]
#[path = "support/unused_ports.rs"]
mod unused_ports;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use wl_application::*;
use wl_backend_api::{
    ArchiveRejection, BackendError, BackupRunId, BackupSettingsView, CancelToken, CopyAsideReport,
    DatasetState, DestinationId, DestinationKind, EncryptionSetting, Language, OperationStage,
    ProgressSink, ProtectionInfo, RestoreAdmin, Result, StageRestore, StagedRestore,
};
use wl_domain::{DatasetSummary, FileSummary, FixedClock, IdSource, RecordId, UtcTimestamp};

#[derive(Default)]
struct World {
    calls: Vec<String>,
    manifests: Vec<ArchiveManifest>,
    ids: u8,
    refused_schema: Option<u32>,
}

#[derive(Clone)]
struct Fake {
    world: Arc<Mutex<World>>,
    state: DatasetState,
}

impl Fake {
    fn new(state: DatasetState) -> Self {
        Self {
            world: Arc::default(),
            state,
        }
    }
    fn with<T>(&self, change: impl FnOnce(&mut World) -> T) -> T {
        change(&mut self.world.lock().unwrap())
    }
    fn record(&self, call: impl Into<String>) {
        let call = call.into();
        self.with(|world| world.calls.push(call));
    }
    fn calls(&self) -> Vec<String> {
        self.with(|world| world.calls.clone())
    }

    fn backups(&self) -> BackupService<Fake> {
        BackupService::new(
            BackupPorts {
                files: Box::new(self.clone()),
                catalog: Box::new(self.clone()),
                lock: Box::new(self.clone()),
                store: self.clone(),
                codec: Box::new(self.clone()),
                publisher: Box::new(self.clone()),
                workspace: Box::new(self.clone()),
            },
            BackupEnvironment {
                clock: Box::new(FixedClock::new(now())),
                ids: Box::new(self.clone()),
                actor: AuditActor::Gui,
                app_version: "1.2.3".into(),
            },
        )
    }

    /// Stages an archive of schema 3 in a build that supports `supported`.
    fn stage_restore(&self, supported: u32) -> Result<StagedRestore> {
        let datasets = DatasetService::new(
            self.clone(),
            self.clone(),
            self.clone(),
            DatasetEnvironment {
                layout: Box::new(self.clone()),
                clock: Box::new(FixedClock::new(now())),
                ids: Box::new(self.clone()),
                actor: AuditActor::Gui,
                app_version: "1.2.3".into(),
                supported_schema: supported,
            },
        );
        RestoreService::new(
            datasets,
            RestorePorts {
                codec: Box::new(self.clone()),
                workspace: Box::new(self.clone()),
                artifacts: Box::new(self.clone()),
            },
            Arc::default(),
        )
        .stage_restore(
            StageRestore {
                archive: "archive.zip".into(),
                identity: None,
            },
            self,
            &CancelToken::default(),
        )
    }

    /// The calls that verify or migrate the staged store.
    fn staged_calls(&self) -> Vec<String> {
        let mut calls = self.calls();
        calls.retain(|call| call.starts_with("verify_staged") || call.starts_with("migrate"));
        calls
    }
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
}

fn summary() -> DatasetSummary {
    let mut summary = DatasetSummary::default();
    summary.counts.client = 3;
    summary.counts.audit_event = 12;
    summary
}

fn manifest() -> ArchiveManifest {
    ArchiveManifest {
        created_at: now(),
        app_version: "1.0.0".into(),
        schema_version: 3,
        lineage_id: RecordId::from_bytes([7; 16]),
        synthetic: false,
        audit_seq: AuditSeq(12),
        entries: Vec::new(),
        summary: summary(),
    }
}

fn snapshot_info() -> SnapshotInfo {
    SnapshotInfo {
        schema_version: 3,
        sha256: "a".repeat(64),
        audit_seq: Some(AuditSeq(12)),
    }
}

fn plain() -> PlainArchive {
    PlainArchive {
        path: "staging/archive.zip".into(),
        bytes: 1,
        sha256: "b".repeat(64),
        created_at: now(),
    }
}

impl DatasetFiles for Fake {
    fn inspect(&self, _: &DatasetLocation, _: InspectDepth) -> Result<DatasetState> {
        Ok(self.state)
    }
    fn create(&self, _: &DatasetLocation, _: NewDatasetInfo) -> Result<()> {
        unreachable!("nothing is created")
    }
    fn migrate(&self, _: &DatasetLocation, audit: AuditEntry) -> Result<MigrationOutcome> {
        assert_eq!(audit.action, AuditAction::SchemaMigrate);
        self.record("migrate");
        Ok(MigrationOutcome { from: 3, to: 4 })
    }
    fn snapshot(&self, _: &DatasetLocation, _: &Path) -> Result<SnapshotInfo> {
        Ok(snapshot_info())
    }
    fn verify_snapshot(&self, _: &Path) -> Result<SnapshotInfo> {
        Ok(snapshot_info())
    }
    fn export(&self, _: &Path, _: &Path, schema: u32) -> Result<ExportReport> {
        self.record(format!("export {schema}"));
        Ok(ExportReport {
            summary: summary(),
            lineage_id: RecordId::from_bytes([7; 16]),
            synthetic: false,
        })
    }
    fn verify_staged(
        &self,
        _: &DatasetLocation,
        expected: &DatasetSummary,
        schema: u32,
    ) -> Result<SnapshotInfo> {
        self.record(format!(
            "verify_staged {schema} audit={}",
            expected.counts.audit_event
        ));
        if self.with(|world| world.refused_schema) == Some(schema) {
            return Err(BackendError::ArchiveRejected(
                ArchiveRejection::IntegrityFailed,
            ));
        }
        Ok(snapshot_info())
    }
    fn staged_identity(&self, _: &DatasetLocation) -> Result<(RecordId, bool)> {
        Ok((RecordId::from_bytes([7; 16]), false))
    }
    fn staged_digest(&self, _: &DatasetLocation) -> Result<String> {
        Ok("c".repeat(64))
    }
    fn business_write_after(&self, _: &DatasetLocation, _: AuditSeq) -> Result<bool> {
        Ok(false)
    }
    fn copy_aside(&self, _: &DatasetLocation, _: &Path) -> Result<CopyAsideReport> {
        unreachable!("nothing is damaged")
    }
    fn copied_aside(&self, _: &DatasetLocation, _: &Path) -> Result<bool> {
        unreachable!("nothing is damaged")
    }
}

impl ProfileCatalog for Fake {
    fn prepare(&self) -> Result<()> {
        Ok(())
    }
    fn active(&self) -> Result<Option<ActiveDataset>> {
        Ok(Some(ActiveDataset {
            instance: RecordId::from_bytes([9; 16]),
            location: DatasetLocation::new("root/datasets/nine"),
            epoch: 0,
            synthetic: false,
        }))
    }
    fn register_and_activate(&self, _: Activation) -> Result<ActiveDataset> {
        unreachable!("nothing is activated")
    }
    fn record_protection_snapshot(&self, _: ProtectionRecord) -> Result<()> {
        unreachable!("an archive replaces the snapshot")
    }
    fn latest_protection_snapshot(&self) -> Result<Option<ProtectionInfo>> {
        Ok(None)
    }
    fn language(&self) -> Result<Language> {
        Ok(Language::It)
    }
    fn set_language(&self, _: Language) -> Result<()> {
        unreachable!("no language is chosen")
    }
    fn settings(&self) -> Result<BackupSettingsView> {
        Ok(BackupSettingsView {
            encryption: EncryptionSetting::PlaintextAcknowledged,
            ..BackupSettingsView::default()
        })
    }
    fn destinations(&self) -> Result<Vec<DestinationRecord>> {
        Ok(vec![DestinationRecord {
            id: DestinationId(RecordId::from_bytes([5; 16])),
            label: "first".into(),
            path: "first".into(),
            kind: DestinationKind::Local,
            added_at: now(),
            revision: 0,
        }])
    }
    fn record_run(&self, _: &RunRecord) -> Result<()> {
        Ok(())
    }
    fn runs(&self) -> Result<Vec<RunRecord>> {
        Ok(Vec::new())
    }
    fn copies(&self, _: DestinationId) -> Result<Vec<CopyRecord>> {
        Ok(Vec::new())
    }
    fn log(&self, _: MaintenanceEntry) -> Result<()> {
        Ok(())
    }
    fn record_staged_restore(&self, _: &StagedRestoreRecord) -> Result<()> {
        Ok(())
    }
}

impl ArchiveCodec for Fake {
    fn build(&self, _: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive> {
        self.with(|world| world.manifests.push(manifest.clone()));
        Ok(plain())
    }
    fn verify(&self, _: &PlainArchive) -> Result<ArchiveManifest> {
        Ok(manifest())
    }
    fn seal(&self, _: &PlainArchive, _: &[String]) -> Result<SealedArchive> {
        unreachable!("the owner chose plaintext")
    }
    fn open(&self, _: &Path, _: Option<&Path>, _: &Path) -> Result<PlainArchive> {
        Ok(plain())
    }
    fn extract(&self, _: &PlainArchive, _: &ExtractLimits, _: &Path) -> Result<ArchiveManifest> {
        Ok(manifest())
    }
    fn generate_identity(&self, _: &Path) -> Result<String> {
        unreachable!("no identity is made")
    }
}

impl Publisher for Fake {
    fn publish(&self, _: &SealedArchive, _: &Path, run: BackupRunId) -> Result<CopyRecord> {
        Ok(CopyRecord {
            run,
            file_name: "copy.zip".into(),
            state: CopyState::LocallyVerified,
            bytes: Some(1),
            sha256: Some("b".repeat(64)),
            verified_at: Some(now()),
        })
    }
    fn prune(&self, _: &Path, _: &CopyRecord, _: &[CopyRecord]) -> Result<Vec<CopyRecord>> {
        Ok(Vec::new())
    }
}

impl BackupWorkspace for Fake {
    fn create_staging(&self, _: RecordId) -> Result<PathBuf> {
        Ok("staging".into())
    }
    fn remove_staging(&self, _: RecordId) -> Result<()> {
        Ok(())
    }
    fn database_target(&self, staging: &Path) -> Result<PathBuf> {
        Ok(staging.join("business.sqlite"))
    }
    fn stage_files(&self, _: &DatasetLocation, _: &Path, _: bool) -> Result<()> {
        Ok(())
    }
    fn stage_settings(&self, _: &Path, _: &BackupSettingsView, _: Language) -> Result<()> {
        Ok(())
    }
    fn empty_file(&self, _: &Path) -> Result<PathBuf> {
        unreachable!("no probe is made")
    }
    fn remove_partial_copy(&self, _: &Path, _: BackupRunId) -> Result<()> {
        Ok(())
    }
    fn remove_unrecorded_copy(&self, _: &Path, _: &RunRecord) -> Result<()> {
        Ok(())
    }
    fn path_policy(&self, _: &[PathBuf]) -> Result<Box<dyn PathPolicy>> {
        unreachable!("no path is chosen")
    }
}

impl RestoreWorkspace for Fake {
    fn promote(&self, _: &DatasetLocation, _: RecordId) -> Result<DatasetLocation> {
        unreachable!("nothing is activated")
    }
    fn is_encrypted(&self, _: &Path) -> Result<bool> {
        Ok(false)
    }
}

impl FixtureArtifacts for Fake {
    fn clear(&self, _: &DatasetLocation) -> Result<()> {
        unreachable!("no fixture is loaded")
    }
    fn write_content(&self, _: &DatasetLocation, _: &str, _: &[u8]) -> Result<()> {
        unreachable!("no fixture is loaded")
    }
    fn content_summary(&self, _: &DatasetLocation) -> Result<FileSummary> {
        Ok(summary().files)
    }
    fn write_manifest(&self, _: &DatasetLocation, _: &[u8]) -> Result<String> {
        unreachable!("no fixture is loaded")
    }
    fn read_manifest(&self, _: &DatasetLocation) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
}

impl DatasetLayout for Fake {
    fn legacy(&self) -> DatasetLocation {
        DatasetLocation::new("root")
    }
    fn new_dataset(&self, _: RecordId) -> Result<DatasetLocation> {
        unreachable!("nothing is created")
    }
    fn new_protection_snapshot(&self, _: RecordId) -> Result<PathBuf> {
        unreachable!("an archive replaces the snapshot")
    }
    fn quarantine(&self) -> PathBuf {
        "root/quarantine".into()
    }
    fn new_quarantine(&self, _: RecordId) -> Result<PathBuf> {
        unreachable!("nothing is damaged")
    }
}

impl ProfileLock for Fake {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

impl IdSource for Fake {
    fn next_id(&self) -> RecordId {
        self.with(|world| {
            world.ids += 1;
            RecordId::from_bytes([world.ids; 16])
        })
    }
}

impl ProgressSink for Fake {
    fn stage(&self, _: OperationStage) {}
}

/// The store of an older schema takes no writes.
struct NoTx;

no_documents::no_document_store!(NoTx);

impl BusinessTx for NoTx {
    fn epoch(&mut self) -> Result<u32> {
        unreachable!("never opened")
    }
    fn demo(&mut self) -> Result<StoredDemo> {
        unreachable!("never opened")
    }
    fn store_demo(&mut self, _: StoredDemo) -> Result<()> {
        unreachable!("never opened")
    }
    fn append_audit(&mut self, _: AuditEntry) -> Result<AuditSeq> {
        unreachable!("never opened")
    }
}

unused_ports!(NoTx);

impl BusinessStore for Fake {
    type Tx<'a> = NoTx;

    fn read<T>(&self, _: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T> {
        Err(BackendError::SchemaUpgradeRequired)
    }
    fn write<T>(&self, _: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T> {
        Err(BackendError::SchemaUpgradeRequired)
    }
}

fn outdated(found: u32) -> Fake {
    Fake::new(DatasetState::UpgradeRequired {
        found,
        legacy_layout: false,
    })
}

#[test]
fn a_pre_operation_backup_is_taken_at_the_version_found() {
    let fake = outdated(3);

    let run = fake.backups().archive(&fake, &CancelToken::default());

    assert!(matches!(run, Ok(Some(_))), "{run:?}");
    assert!(fake.calls().contains(&"export 3".to_owned()));
    let manifests = fake.with(|world| world.manifests.clone());
    assert_eq!(manifests.len(), 1);
    assert_eq!(manifests[0].schema_version, 3);
    assert_eq!(manifests[0].summary, summary());
}

#[test]
fn a_pre_operation_backup_refuses_a_store_older_than_any_archive() {
    let fake = outdated(OLDEST_ARCHIVE_SCHEMA - 1);

    let run = fake.backups().archive(&fake, &CancelToken::default());

    assert_eq!(run, Err(BackendError::SchemaUpgradeRequired));
    assert!(fake.with(|world| world.manifests.is_empty()));
}

#[test]
fn an_older_archive_is_verified_migrated_and_verified_again() {
    let fake = Fake::new(DatasetState::Ready { schema: 4 });

    let staged = fake.stage_restore(4).unwrap();

    assert_eq!(staged.schema_version, 3);
    assert_eq!(
        fake.staged_calls(),
        [
            "verify_staged 3 audit=12",
            "migrate",
            "verify_staged 4 audit=13"
        ]
    );
}

#[test]
fn a_current_archive_is_not_migrated() {
    let fake = Fake::new(DatasetState::Ready { schema: 3 });

    fake.stage_restore(3).unwrap();

    assert_eq!(fake.staged_calls(), ["verify_staged 3 audit=12"]);
}

#[test]
fn an_archive_refused_at_its_own_version_is_never_migrated() {
    let fake = Fake::new(DatasetState::Ready { schema: 4 });
    fake.with(|world| world.refused_schema = Some(3));

    assert_eq!(
        fake.stage_restore(4),
        Err(BackendError::ArchiveRejected(
            ArchiveRejection::IntegrityFailed
        ))
    );
    assert_eq!(fake.staged_calls(), ["verify_staged 3 audit=12"]);
}
