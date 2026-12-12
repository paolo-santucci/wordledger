use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use wl_application::{
    Activation, ActiveDataset, AuditAction, AuditActor, AuditCategory, AuditEntry, AuditOutcome,
    DatasetEnvironment, DatasetFiles, DatasetLayout, DatasetLocation, DatasetOrigin,
    DatasetService, HeldLock, InspectDepth, LockKind, MigrationOutcome, NewDatasetInfo,
    ProfileCatalog, ProfileLock, ProtectionRecord, ReplacedState, SnapshotInfo,
};
use wl_backend_api::{
    AccessProblem, BackendError, CancelToken, CopyAsideReport, DamageReason, DatasetState,
    Language, OperationId, OperationStage, PreOperationBackup, ProgressSink, ProtectionInfo,
    Result, UserConfirmed,
};
use wl_domain::{FixedClock, IdSource, RecordId, UtcTimestamp};

const SUPPORTED: u32 = 3;
const NOW: &str = "2026-12-12T10:00:00.000Z";

/// Shared state of every fake port, so their calls land in one ordered log.
struct World {
    log: Vec<String>,
    state: DatasetState,
    active: Option<ActiveDataset>,
    registry_error: Option<BackendError>,
    copied_aside: bool,
    failing_snapshot: bool,
    unverifiable_snapshot: bool,
    busy: bool,
    activations: Vec<Activation>,
    protections: Vec<ProtectionRecord>,
    migrations: Vec<AuditEntry>,
    audits: Vec<AuditEntry>,
    ids: u8,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<World>>);

impl Fake {
    fn new(state: DatasetState) -> Self {
        Self(Arc::new(Mutex::new(World {
            log: Vec::new(),
            state,
            active: None,
            registry_error: None,
            copied_aside: false,
            failing_snapshot: false,
            unverifiable_snapshot: false,
            busy: false,
            activations: Vec::new(),
            protections: Vec::new(),
            migrations: Vec::new(),
            audits: Vec::new(),
            ids: 0,
        })))
    }
    /// A registered dataset in the given state.
    fn registered(state: DatasetState) -> Self {
        let fake = Self::new(state);
        fake.with(|world| {
            world.active = Some(ActiveDataset {
                instance: RecordId::from_bytes([9; 16]),
                location: DatasetLocation::new("root/datasets/nine"),
                epoch: 0,
                synthetic: false,
            });
        });
        fake
    }
    fn with<T>(&self, change: impl FnOnce(&mut World) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }
    fn record(&self, event: impl Into<String>) {
        let event = event.into();
        self.with(|world| world.log.push(event));
    }
    fn log(&self) -> Vec<String> {
        self.with(|world| world.log.clone())
    }
    /// Calls that change the profile or a dataset.
    fn writes(&self) -> Vec<String> {
        const WRITES: [&str; 8] = [
            "prepare",
            "new_dataset",
            "create",
            "register",
            "new_protection_snapshot",
            "snapshot",
            "record_protection",
            "migrate",
        ];
        let mut log = self.log();
        log.retain(|event| WRITES.contains(&event.as_str()));
        log
    }
    fn service(&self) -> DatasetService<Fake, Fake, Fake> {
        DatasetService::new(
            self.clone(),
            self.clone(),
            self.clone(),
            DatasetEnvironment {
                layout: Box::new(self.clone()),
                clock: Box::new(FixedClock::new(now())),
                ids: Box::new(self.clone()),
                actor: AuditActor::Gui,
                app_version: "1.2.3".into(),
                supported_schema: SUPPORTED,
            },
        )
    }
    fn upgrade(&self) -> Result<wl_backend_api::UpgradeReport> {
        self.service()
            .upgrade(UserConfirmed::by_owner(), self, &CancelToken::default())
    }
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(NOW).unwrap()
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
    fn stage(&self, stage: OperationStage) {
        self.record(format!("stage {stage:?}"));
    }
}

struct Release(Fake);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.record("release");
    }
}

impl ProfileLock for Fake {
    fn acquire(&self, kind: LockKind) -> Result<HeldLock> {
        if self.with(|world| world.busy) {
            return Err(BackendError::Busy);
        }
        self.record(format!("lock {kind:?}"));
        Ok(HeldLock::new(Release(self.clone())))
    }
}

impl DatasetLayout for Fake {
    fn legacy(&self) -> DatasetLocation {
        DatasetLocation::new("root")
    }
    fn new_dataset(&self, instance: RecordId) -> Result<DatasetLocation> {
        self.record("new_dataset");
        Ok(DatasetLocation::new(format!("root/datasets/{instance}")))
    }
    fn new_protection_snapshot(&self, id: RecordId) -> Result<PathBuf> {
        self.record("new_protection_snapshot");
        Ok(PathBuf::from(format!(
            "root/protection/{id}/business.sqlite"
        )))
    }
    fn quarantine(&self) -> PathBuf {
        PathBuf::from("root/quarantine")
    }
    fn new_quarantine(&self, id: RecordId) -> Result<PathBuf> {
        Ok(self.quarantine().join(id.to_string()))
    }
}

fn snapshot_info(digit: &str) -> SnapshotInfo {
    SnapshotInfo {
        schema_version: 1,
        sha256: digit.repeat(64),
        audit_seq: None,
    }
}

impl DatasetFiles for Fake {
    fn inspect(&self, _location: &DatasetLocation, _depth: InspectDepth) -> Result<DatasetState> {
        self.record("inspect");
        Ok(self.with(|world| world.state))
    }
    fn create(&self, _location: &DatasetLocation, info: NewDatasetInfo) -> Result<()> {
        assert_eq!(info.created_at, now());
        assert_eq!(info.created_by_version, "1.2.3");
        assert!(!info.synthetic);
        self.record("create");
        self.with(|world| world.state = DatasetState::Ready { schema: SUPPORTED });
        Ok(())
    }
    fn migrate(&self, _location: &DatasetLocation, audit: AuditEntry) -> Result<MigrationOutcome> {
        self.record("migrate");
        self.with(|world| {
            world.migrations.push(audit);
            world.state = DatasetState::Ready { schema: SUPPORTED };
        });
        Ok(MigrationOutcome {
            from: 1,
            to: SUPPORTED,
        })
    }
    fn snapshot(&self, _source: &DatasetLocation, _target: &Path) -> Result<SnapshotInfo> {
        self.record("snapshot");
        if self.with(|world| world.failing_snapshot) {
            return Err(BackendError::DiskFull);
        }
        Ok(snapshot_info("a"))
    }
    fn verify_snapshot(&self, _snapshot: &Path) -> Result<SnapshotInfo> {
        self.record("verify_snapshot");
        let unverifiable = self.with(|world| world.unverifiable_snapshot);
        Ok(snapshot_info(if unverifiable { "b" } else { "a" }))
    }
    fn append_audit(&self, _location: &DatasetLocation, entry: AuditEntry) -> Result<()> {
        self.record("append_audit");
        self.with(|world| world.audits.push(entry));
        Ok(())
    }
    fn copy_aside(&self, _source: &DatasetLocation, _target: &Path) -> Result<CopyAsideReport> {
        unreachable!("no use case here copies aside")
    }
    fn copied_aside(&self, _source: &DatasetLocation, _quarantine: &Path) -> Result<bool> {
        self.record("copied_aside");
        Ok(self.with(|world| world.copied_aside))
    }
}

impl ProfileCatalog for Fake {
    fn prepare(&self) -> Result<()> {
        self.record("prepare");
        Ok(())
    }
    fn active(&self) -> Result<Option<ActiveDataset>> {
        self.record("active");
        match self.with(|world| world.registry_error) {
            Some(error) => Err(error),
            None => Ok(self.with(|world| world.active.clone())),
        }
    }
    fn register_and_activate(&self, change: Activation) -> Result<ActiveDataset> {
        self.record("register");
        let active = ActiveDataset {
            instance: change.instance,
            location: change.location.clone(),
            epoch: change.epoch,
            synthetic: change.synthetic,
        };
        self.with(|world| {
            world.active = Some(active.clone());
            world.activations.push(change);
        });
        Ok(active)
    }
    fn record_protection_snapshot(&self, record: ProtectionRecord) -> Result<()> {
        self.record("record_protection");
        self.with(|world| world.protections.push(record));
        Ok(())
    }
    fn latest_protection_snapshot(&self) -> Result<Option<ProtectionInfo>> {
        Ok(self.with(|world| {
            world.protections.last().map(|record| ProtectionInfo {
                created_at: record.created_at,
                location_display: record.location.display().to_string(),
                verified: true,
            })
        }))
    }
    fn language(&self) -> Result<Language> {
        Ok(Language::It)
    }
    fn set_language(&self, _language: Language) -> Result<()> {
        Ok(())
    }
}

#[test]
fn create_reinspects_inside_both_locks_and_registers_the_registry_first() {
    let fake = Fake::new(DatasetState::NotInitialized);
    let status = fake.service().create(UserConfirmed::by_owner()).unwrap();

    assert_eq!(status.state, DatasetState::Ready { schema: SUPPORTED });
    assert_eq!(status.app_version, "1.2.3");
    assert_eq!(status.supported_schema, SUPPORTED);
    assert_eq!(
        fake.log()[..9],
        [
            "lock MaintenanceExclusive",
            "lock DatasetExclusive",
            "active",
            "inspect",
            "prepare",
            "new_dataset",
            "create",
            "register",
            "active",
        ]
    );
    let activation = fake.with(|world| world.activations.remove(0));
    assert_eq!(activation.epoch, 0);
    assert_eq!(activation.origin, DatasetOrigin::Created);
    assert_eq!(activation.replaced, None);
    assert_ne!(activation.instance, activation.lineage_id);
}

#[test]
fn create_is_refused_without_a_write_unless_absent_or_copied_aside() {
    let ready = DatasetState::Ready { schema: SUPPORTED };
    let damaged = DatasetState::Damaged(DamageReason::Truncated);
    let mismatch = DatasetState::Damaged(DamageReason::ChecksumMismatch);
    let upgrade = DatasetState::UpgradeRequired {
        found: 1,
        legacy_layout: false,
    };
    let refusals = [
        (ready, BackendError::InvalidValue),
        (upgrade, BackendError::SchemaUpgradeRequired),
        (
            DatasetState::TooNew { found: 4 },
            BackendError::SchemaTooNew,
        ),
        (DatasetState::Foreign, BackendError::DatasetForeign),
        (damaged, BackendError::DatasetDamaged),
        (mismatch, BackendError::SchemaChecksumMismatch),
        (
            DatasetState::Inaccessible(AccessProblem::PermissionDenied),
            BackendError::PermissionDenied,
        ),
        (
            DatasetState::Inaccessible(AccessProblem::DiskFull),
            BackendError::DiskFull,
        ),
        (
            DatasetState::Inaccessible(AccessProblem::Busy),
            BackendError::Busy,
        ),
        (
            DatasetState::Inaccessible(AccessProblem::Io),
            BackendError::Storage,
        ),
    ];
    for (state, error) in refusals {
        let fake = Fake::registered(state);
        assert_eq!(
            fake.service().create(UserConfirmed::by_owner()),
            Err(error),
            "{state:?}"
        );
        assert!(fake.writes().is_empty(), "{state:?}");
    }
}

#[test]
fn create_after_copy_aside_registers_the_damaged_dataset_as_replaced() {
    let fake = Fake::registered(DatasetState::Damaged(DamageReason::NotSqlite));
    fake.with(|world| world.copied_aside = true);
    fake.service().create(UserConfirmed::by_owner()).unwrap();

    let replaced = fake.with(|world| world.activations.remove(0).replaced);
    let replaced = replaced.unwrap();
    assert_eq!(replaced.instance, RecordId::from_bytes([9; 16]));
    assert_eq!(
        replaced.location,
        DatasetLocation::new("root/datasets/nine")
    );
    assert_eq!(replaced.state, ReplacedState::Damaged);
}

#[test]
fn a_copied_aside_legacy_store_is_registered_under_its_own_id() {
    let fake = Fake::new(DatasetState::Damaged(DamageReason::Truncated));
    fake.with(|world| world.copied_aside = true);
    fake.service().create(UserConfirmed::by_owner()).unwrap();

    let activation = fake.with(|world| world.activations.remove(0));
    let replaced = activation.replaced.unwrap();
    assert_eq!(replaced.location, DatasetLocation::new("root"));
    assert_ne!(replaced.instance, activation.instance);
}

#[test]
fn a_damaged_registry_is_reported_and_never_written() {
    let fake = Fake::new(DatasetState::NotInitialized);
    fake.with(|world| {
        world.registry_error = Some(BackendError::DatasetDamaged);
        world.copied_aside = true;
    });
    let status = fake.service().status().unwrap();
    assert_eq!(
        status.state,
        DatasetState::Damaged(DamageReason::RegistryDamaged)
    );
    assert_eq!(
        fake.service().create(UserConfirmed::by_owner()),
        Err(BackendError::DatasetDamaged)
    );
    assert!(fake.writes().is_empty());
}

#[test]
fn registry_access_problems_are_inaccessible_states() {
    for (error, problem) in [
        (
            BackendError::PermissionDenied,
            AccessProblem::PermissionDenied,
        ),
        (BackendError::DiskFull, AccessProblem::DiskFull),
        (BackendError::Busy, AccessProblem::Busy),
        (BackendError::Storage, AccessProblem::Io),
    ] {
        let fake = Fake::new(DatasetState::NotInitialized);
        fake.with(|world| world.registry_error = Some(error));
        assert_eq!(
            fake.service().status().unwrap().state,
            DatasetState::Inaccessible(problem)
        );
    }
}

#[test]
fn status_inspects_under_the_shared_dataset_lock_and_writes_nothing() {
    let fake = Fake::registered(DatasetState::Ready { schema: SUPPORTED });
    fake.with(|world| world.active.as_mut().unwrap().synthetic = true);
    let status = fake.service().status().unwrap();

    assert!(status.synthetic);
    assert_eq!(status.last_verified_backup, None);
    assert_eq!(status.pre_upgrade_backup, None);
    assert_eq!(
        fake.log(),
        ["lock DatasetShared", "active", "inspect", "release"]
    );
}

#[test]
fn a_held_maintenance_lock_is_busy_and_touches_nothing() {
    let fake = Fake::registered(DatasetState::Ready { schema: SUPPORTED });
    fake.with(|world| world.busy = true);
    assert_eq!(fake.service().status(), Err(BackendError::Busy));
    assert_eq!(
        fake.service().create(UserConfirmed::by_owner()),
        Err(BackendError::Busy)
    );
    assert_eq!(fake.upgrade(), Err(BackendError::Busy));
    assert!(fake.writes().is_empty());
}

fn older() -> Fake {
    Fake::registered(DatasetState::UpgradeRequired {
        found: 1,
        legacy_layout: false,
    })
}

#[test]
fn upgrade_records_a_verified_snapshot_before_it_migrates() {
    let fake = older();
    let report = fake.upgrade().unwrap();

    assert_eq!((report.from, report.to), (1, SUPPORTED));
    let PreOperationBackup::ProtectionSnapshot(info) = report.pre_operation else {
        panic!("expected a protection snapshot");
    };
    assert!(info.verified);
    assert_eq!(info.created_at, now());
    assert_eq!(
        fake.log(),
        [
            "stage WaitingForLock",
            "lock MaintenanceExclusive",
            "lock DatasetExclusive",
            "active",
            "inspect",
            "stage PreOperationBackup",
            "new_protection_snapshot",
            "stage Snapshotting",
            "snapshot",
            "stage CheckingIntegrity",
            "verify_snapshot",
            "record_protection",
            "stage Migrating",
            "migrate",
            "inspect",
            "append_audit",
            "release",
            "release",
        ]
    );
    let row = fake.with(|world| world.audits.remove(0));
    assert_eq!(row.action, AuditAction::BackupSnapshot);
    assert_eq!(
        (row.outcome, row.occurred_at),
        (AuditOutcome::Succeeded, now())
    );
    let record = fake.with(|world| world.protections.remove(0));
    assert_eq!(record.instance, RecordId::from_bytes([9; 16]));
    assert_eq!(record.operation, AuditAction::SchemaMigrate);
    assert_eq!(record.snapshot, snapshot_info("a"));
    let audit = fake.with(|world| world.migrations.remove(0));
    assert_eq!(
        audit,
        AuditEntry::succeeded(now(), AuditActor::Gui, AuditAction::SchemaMigrate)
    );
}

#[test]
fn a_failing_or_unverified_snapshot_blocks_the_migration() {
    let failing: fn(&mut World) = |world| world.failing_snapshot = true;
    let unverified: fn(&mut World) = |world| world.unverifiable_snapshot = true;
    for fault in [failing, unverified] {
        let fake = older();
        fake.with(fault);
        assert_eq!(fake.upgrade(), Err(BackendError::PreOperationBackupFailed));
        assert!(!fake.log().contains(&"migrate".into()));
        assert!(!fake.log().contains(&"record_protection".into()));
    }
}

#[test]
fn upgrade_of_an_unsupported_state_causes_no_port_write() {
    for (state, error) in [
        (
            DatasetState::TooNew { found: 4 },
            BackendError::SchemaTooNew,
        ),
        (DatasetState::Foreign, BackendError::DatasetForeign),
        (
            DatasetState::NotInitialized,
            BackendError::DatasetNotInitialized,
        ),
        (
            DatasetState::Ready { schema: SUPPORTED },
            BackendError::InvalidValue,
        ),
    ] {
        let fake = Fake::registered(state);
        assert_eq!(fake.upgrade(), Err(error), "{state:?}");
        assert!(fake.writes().is_empty(), "{state:?}");
    }
}

#[test]
fn an_unregistered_legacy_store_is_never_migrated_in_place() {
    let fake = Fake::new(DatasetState::UpgradeRequired {
        found: 1,
        legacy_layout: true,
    });
    assert_eq!(fake.upgrade(), Err(BackendError::SchemaUpgradeRequired));
    assert!(fake.writes().is_empty());
}

/// Requests cancellation when the given stage is entered.
struct CancelAt(OperationStage, CancelToken);
impl ProgressSink for CancelAt {
    fn stage(&self, stage: OperationStage) {
        if stage == self.0 {
            self.1.cancel();
        }
    }
}

#[test]
fn cancellation_is_honoured_until_the_migration_starts() {
    for (stage, cancelled) in [
        (OperationStage::WaitingForLock, true),
        (OperationStage::CheckingIntegrity, true),
        (OperationStage::Migrating, false),
    ] {
        let fake = older();
        let token = CancelToken::default();
        let sink = CancelAt(stage.clone(), token.clone());
        let result = fake
            .service()
            .upgrade(UserConfirmed::by_owner(), &sink, &token);
        assert_eq!(
            result == Err(BackendError::Cancelled),
            cancelled,
            "{stage:?}"
        );
        assert_eq!(
            fake.log().contains(&"migrate".into()),
            !cancelled,
            "{stage:?}"
        );
    }
}

#[test]
fn a_business_operation_is_audited_as_business_under_its_own_code() {
    for &op in OperationId::ALL {
        let action = AuditAction::Business(op);

        assert_eq!(action.category(), AuditCategory::Business);
        assert_eq!(action.code(), op.code());
    }
}

#[test]
fn only_the_listed_maintenance_actions_are_outside_the_business_category() {
    use AuditAction::*;
    for action in [
        DatasetCreate,
        SchemaMigrate,
        BackupSnapshot,
        BackupPublish,
        RestoreActivate,
    ] {
        assert_eq!(action.category(), AuditCategory::Maintenance);
    }
    for action in [DemoIncrement, CodeAllocate, FixtureSeed] {
        assert_eq!(action.category(), AuditCategory::Business);
    }
    assert_eq!(DemoIncrement.code(), "demo.increment");
    assert_eq!(SchemaMigrate.code(), "schema.migrate");
}
