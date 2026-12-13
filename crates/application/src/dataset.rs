//! Dataset status, creation, upgrade, legacy adoption and copy-aside. Each decision re-inspects the store
//! inside the profile locks, and anything unexpected is refused unchanged.

use wl_backend_api::{
    AccessProblem, BackendError, CancelToken, CopyAsideReport, DamageReason, DatasetState,
    DatasetStatus, OperationStage, PreOperationBackup, ProgressSink, ProtectionInfo, Result,
    UpgradeReport, UserConfirmed,
};
use wl_domain::{Clock, IdSource, RecordId, UtcTimestamp};

use crate::{
    Activation, ActiveDataset, AuditAction, AuditActor, AuditEntry, AuditSubject, DatasetFiles,
    DatasetLayout, DatasetLocation, DatasetOrigin, HeldLock, InspectDepth, LockKind,
    MaintenanceEntry, MigrationOutcome, NewDatasetInfo, PreOperationArchive, ProfileCatalog,
    ProfileLock, ProtectionRecord, ReplacedDataset, ReplacedState,
};

/// What the composition root supplies besides the storage and lock ports.
pub struct DatasetEnvironment {
    pub layout: Box<dyn DatasetLayout>,
    pub clock: Box<dyn Clock>,
    pub ids: Box<dyn IdSource>,
    pub actor: AuditActor,
    pub app_version: String,
    pub supported_schema: u32,
}

/// The maintenance log's name for snapshots taken as backups.
const BACKUP: &str = "backup";

/// Archives start at this schema: an older store gets a protection snapshot,
/// and an older archive is refused.
pub const OLDEST_ARCHIVE_SCHEMA: u32 = 3;

pub struct DatasetService<F, C, L> {
    files: F,
    catalog: C,
    lock: L,
    environment: DatasetEnvironment,
    archive: Option<Box<dyn PreOperationArchive>>,
}

/// What tells one new dataset from another.
struct NewActive {
    lineage_id: RecordId,
    synthetic: bool,
    origin: DatasetOrigin,
    replaced: Option<ReplacedDataset>,
}

/// The store the profile points at, as just inspected.
pub(crate) struct Current {
    pub(crate) state: DatasetState,
    /// `None` before the first registration, or when the registry is unreadable.
    pub(crate) active: Option<ActiveDataset>,
    pub(crate) location: DatasetLocation,
    registry_readable: bool,
}

impl<F: DatasetFiles, C: ProfileCatalog, L: ProfileLock> DatasetService<F, C, L> {
    pub fn new(files: F, catalog: C, lock: L, environment: DatasetEnvironment) -> Self {
        Self {
            files,
            catalog,
            lock,
            environment,
            archive: None,
        }
    }

    /// Lets an upgrade take a full backup when one is configured. Without it
    /// every upgrade takes a protection snapshot.
    pub fn with_archive(mut self, archive: Box<dyn PreOperationArchive>) -> Self {
        self.archive = Some(archive);
        self
    }

    pub fn status(&self) -> Result<DatasetStatus> {
        let _held = self.lock.acquire(LockKind::DatasetShared)?;
        self.describe(self.current()?)
    }

    /// Creates an empty dataset when there is none, or when the damaged one has
    /// been copied aside.
    pub fn create(&self, _confirmed: UserConfirmed) -> Result<DatasetStatus> {
        let _held = self.lock_for_maintenance()?;
        let replaced = self.replaced_by_creation(self.current()?)?;
        self.create_active(NewActive {
            lineage_id: self.environment.ids.next_id(),
            synthetic: false,
            origin: DatasetOrigin::Created,
            replaced,
        })?;
        self.describe(self.current()?)
    }

    /// The active dataset and its schema, only if it is synthetic and ready;
    /// `None` when the profile holds no dataset at all. Anything not marked
    /// synthetic is `SyntheticRequired`, whatever its state. The caller holds
    /// a profile lock.
    pub(crate) fn synthetic(&self) -> Result<Option<(ActiveDataset, u32)>> {
        let current = self.current()?;
        match (current.active, current.state) {
            (Some(active), _) if !active.synthetic => Err(BackendError::SyntheticRequired),
            (Some(active), DatasetState::Ready { schema }) => Ok(Some((active, schema))),
            (None, DatasetState::NotInitialized) => Ok(None),
            // A store nobody registered is the owner's, never a fixture.
            (None, state)
                if current.registry_readable && !matches!(state, DatasetState::Inaccessible(_)) =>
            {
                Err(BackendError::SyntheticRequired)
            }
            (_, state) => Err(refusal(state)),
        }
    }

    /// The synthetic dataset to load, created if the profile holds none. The
    /// caller holds the maintenance and dataset locks.
    pub(crate) fn synthetic_for_load(&self, lineage_id: RecordId) -> Result<ActiveDataset> {
        if let Some((active, _)) = self.synthetic()? {
            return Ok(active);
        }
        self.create_active(NewActive {
            lineage_id,
            synthetic: true,
            origin: DatasetOrigin::Fixture,
            replaced: None,
        })
    }

    /// Creates an empty dataset and makes it the active one.
    fn create_active(&self, new: NewActive) -> Result<ActiveDataset> {
        self.catalog.prepare()?;
        let instance = self.environment.ids.next_id();
        let location = self.environment.layout.new_dataset(instance)?;
        let now = self.environment.clock.now();
        self.files.create(
            &location,
            NewDatasetInfo {
                lineage_id: new.lineage_id,
                synthetic: new.synthetic,
                created_at: now,
                created_by_version: self.environment.app_version.clone(),
                actor: self.environment.actor,
            },
        )?;
        self.catalog.register_and_activate(Activation {
            instance,
            location,
            lineage_id: new.lineage_id,
            synthetic: new.synthetic,
            origin: new.origin,
            epoch: 0,
            activated_at: now,
            replaced: new.replaced,
            staged_restore: None,
        })
    }

    /// Migrates the active dataset, only after a verified backup of it exists: a
    /// full archive when one can be made of its schema and is configured,
    /// otherwise a protection snapshot. Cancellation is honoured until the
    /// migration starts.
    pub fn upgrade(
        &self,
        _confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<UpgradeReport> {
        progress.stage(OperationStage::WaitingForLock);
        let _held = self.lock_for_maintenance()?;
        ensure_not_cancelled(cancel)?;
        let (active, found) = upgradable(self.current()?)?;
        progress.stage(OperationStage::PreOperationBackup);
        let source = (active.instance, &active.location);
        let (pre_operation, snapshot_row) = self
            .back_up(source, found, AuditAction::SchemaMigrate, progress, cancel)
            .map_err(|error| match error {
                BackendError::Cancelled => error,
                _ => BackendError::PreOperationBackupFailed,
            })?;
        let outcome = ensure_not_cancelled(cancel).and_then(|()| {
            progress.stage(OperationStage::Migrating);
            self.files.migrate(&active.location, self.migration_audit())
        });
        // Recorded after the migration: an older store has nowhere to hold it.
        if let Some(row) = snapshot_row {
            self.record_audit(BACKUP, active.instance, Some(&active.location), row);
        }
        Ok(upgrade_report(outcome?, pre_operation))
    }

    /// A verified backup of `source`, of schema `found`, before `operation`. The
    /// caller holds the maintenance and the exclusive dataset lock, and records
    /// the audit row a protection snapshot comes with. An archive run records
    /// its own.
    pub(crate) fn back_up(
        &self,
        (instance, location): (RecordId, &DatasetLocation),
        found: u32,
        operation: AuditAction,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(PreOperationBackup, Option<AuditEntry>)> {
        if found >= OLDEST_ARCHIVE_SCHEMA
            && let Some(archive) = &self.archive
            && let Some(run) = archive.archive(progress, cancel)?
        {
            return Ok((PreOperationBackup::Archive(run), None));
        }
        let (protection, row) = self.protect(instance, location, operation, progress)?;
        Ok((
            PreOperationBackup::ProtectionSnapshot(protection),
            Some(row),
        ))
    }

    /// Adds `entry` to the store at `dataset`, if it is ready to hold it, and to
    /// the maintenance log. Best effort: the outcome of the operation stands.
    /// Give a dataset only while holding a dataset lock.
    pub(crate) fn record_audit(
        &self,
        operation: &'static str,
        instance: RecordId,
        dataset: Option<&DatasetLocation>,
        entry: AuditEntry,
    ) {
        let ready = dataset.filter(|location| {
            let state = self.files.inspect(location, InspectDepth::Ordinary);
            matches!(state, Ok(DatasetState::Ready { .. }))
        });
        let unavailable =
            ready.is_some_and(|location| self.files.append_audit(location, entry.clone()).is_err());
        let _ = self.catalog.log(MaintenanceEntry {
            occurred_at: entry.occurred_at,
            operation,
            outcome: entry.outcome,
            instance: Some(instance),
            detail_code: match unavailable {
                true => Some("AUDIT_UNAVAILABLE"),
                false => entry.detail_code,
            },
        });
    }

    /// Adopts the version-1 store of the profile root: snapshots it, migrates a
    /// copy in a new dataset directory and activates that copy. The legacy file
    /// is only read. Cancellation is honoured until the copy starts.
    pub fn adopt_legacy(
        &self,
        _confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<UpgradeReport> {
        progress.stage(OperationStage::WaitingForLock);
        let _held = self.lock_for_maintenance()?;
        ensure_not_cancelled(cancel)?;
        let legacy = ReplacedDataset {
            location: adoptable(self.current()?)?,
            instance: self.environment.ids.next_id(),
            state: ReplacedState::Retained,
        };
        progress.stage(OperationStage::PreOperationBackup);
        let (protection, snapshot_row) = self
            .catalog
            .prepare()
            .and_then(|()| {
                let operation = AuditAction::SchemaMigrate;
                self.protect(legacy.instance, &legacy.location, operation, progress)
            })
            .map_err(|_| BackendError::PreOperationBackupFailed)?;
        let migrated = ensure_not_cancelled(cancel).and_then(|()| {
            progress.stage(OperationStage::Migrating);
            self.migrate_copy(&legacy.location)
        });
        // Into the migrated copy: the legacy store is only read.
        let holder = migrated.as_ref().ok().map(|(_, location, _)| location);
        self.record_audit(BACKUP, legacy.instance, holder, snapshot_row);
        let (instance, location, outcome) = migrated?;
        let lineage_id = self.files.lineage_id(&location)?;
        progress.stage(OperationStage::Activating);
        self.catalog.register_and_activate(Activation {
            instance,
            location,
            lineage_id,
            synthetic: false,
            origin: DatasetOrigin::Adopted,
            epoch: 0,
            activated_at: self.environment.clock.now(),
            replaced: Some(legacy),
            staged_restore: None,
        })?;
        let pre_operation = PreOperationBackup::ProtectionSnapshot(protection);
        Ok(upgrade_report(outcome, pre_operation))
    }

    /// A ready copy of the version-1 store at `source`, in a new dataset
    /// directory.
    fn migrate_copy(
        &self,
        source: &DatasetLocation,
    ) -> Result<(RecordId, DatasetLocation, MigrationOutcome)> {
        let instance = self.environment.ids.next_id();
        let location = self.environment.layout.new_dataset(instance)?;
        self.files.snapshot(source, &location.database())?;
        let outcome = self.files.migrate(&location, self.migration_audit())?;
        let state = self.files.inspect(&location, InspectDepth::Startup)?;
        if !matches!(state, DatasetState::Ready { .. }) {
            return Err(refusal(state));
        }
        Ok((instance, location, outcome))
    }

    /// Byte copy of a damaged store into quarantine; the originals are only
    /// read. The exclusive dataset lock keeps every other holder out meanwhile.
    pub fn copy_aside_damaged(&self, progress: &dyn ProgressSink) -> Result<CopyAsideReport> {
        progress.stage(OperationStage::WaitingForLock);
        let _held = self.lock_for_maintenance()?;
        let current = self.current()?;
        if !matches!(current.state, DatasetState::Damaged(_)) {
            return Err(refusal(current.state));
        }
        self.quarantine(&current.location, progress)
    }

    fn quarantine(
        &self,
        location: &DatasetLocation,
        progress: &dyn ProgressSink,
    ) -> Result<CopyAsideReport> {
        progress.stage(OperationStage::CopyingAside);
        let target = self.environment.layout.new_quarantine(self.new_id())?;
        self.files.copy_aside(location, &target)
    }

    /// Copies a damaged store aside unless a current copy exists already.
    pub(crate) fn ensure_copied_aside(
        &self,
        location: &DatasetLocation,
        progress: &dyn ProgressSink,
    ) -> Result<()> {
        let quarantine = self.environment.layout.quarantine();
        if !self.files.copied_aside(location, &quarantine)? {
            self.quarantine(location, progress)?;
        }
        Ok(())
    }

    pub(crate) fn new_id(&self) -> RecordId {
        self.environment.ids.next_id()
    }

    fn migration_audit(&self) -> AuditEntry {
        AuditEntry::succeeded(
            self.environment.clock.now(),
            self.environment.actor,
            AuditAction::SchemaMigrate,
        )
    }

    pub(crate) fn lock_shared(&self) -> Result<HeldLock> {
        self.lock.acquire(LockKind::DatasetShared)
    }

    pub(crate) fn acquire(&self, kind: LockKind) -> Result<HeldLock> {
        self.lock.acquire(kind)
    }

    pub(crate) fn files(&self) -> &F {
        &self.files
    }

    pub(crate) fn catalog(&self) -> &C {
        &self.catalog
    }

    /// The time and actor an audit row of this use case records.
    pub(crate) fn stamp(&self) -> (UtcTimestamp, AuditActor) {
        (self.environment.clock.now(), self.environment.actor)
    }

    pub(crate) fn supported_schema(&self) -> u32 {
        self.environment.supported_schema
    }

    /// Maintenance lock first, then the dataset lock.
    pub(crate) fn lock_for_maintenance(&self) -> Result<(HeldLock, HeldLock)> {
        let maintenance = self.lock.acquire(LockKind::MaintenanceExclusive)?;
        let dataset = self.lock.acquire(LockKind::DatasetExclusive)?;
        Ok((maintenance, dataset))
    }

    pub(crate) fn current(&self) -> Result<Current> {
        let legacy = || self.environment.layout.legacy();
        match self.catalog.active() {
            Ok(active) => {
                let mut location = active.as_ref().map_or_else(legacy, |a| a.location.clone());
                let state = self.files.inspect(&location, InspectDepth::Startup)?;
                // Then it is the registry, in the profile root, that is damaged.
                if state == DatasetState::Damaged(DamageReason::RegistryDamaged) {
                    location = legacy();
                }
                Ok(Current {
                    state,
                    active,
                    location,
                    registry_readable: state
                        != DatasetState::Damaged(DamageReason::RegistryDamaged),
                })
            }
            Err(error) => Ok(Current {
                state: unreadable_registry(error),
                active: None,
                location: legacy(),
                registry_readable: false,
            }),
        }
    }

    fn describe(&self, current: Current) -> Result<DatasetStatus> {
        let pre_upgrade_backup = if current.registry_readable {
            self.catalog.latest_protection_snapshot()?
        } else {
            None
        };
        Ok(DatasetStatus {
            state: current.state,
            supported_schema: self.environment.supported_schema,
            app_version: self.environment.app_version.clone(),
            synthetic: current.active.is_some_and(|active| active.synthetic),
            // Filled by the composition, which keeps the backup records.
            // Protection snapshots never count.
            last_verified_backup: None,
            pre_upgrade_backup,
        })
    }

    fn replaced_by_creation(&self, current: Current) -> Result<Option<ReplacedDataset>> {
        match current.state {
            DatasetState::NotInitialized => Ok(None),
            DatasetState::Damaged(reason)
                if reason != DamageReason::RegistryDamaged && self.is_copied_aside(&current)? =>
            {
                let instance = current
                    .active
                    .map_or_else(|| self.environment.ids.next_id(), |active| active.instance);
                Ok(Some(ReplacedDataset {
                    instance,
                    location: current.location,
                    state: ReplacedState::Damaged,
                }))
            }
            state => Err(refusal(state)),
        }
    }

    fn is_copied_aside(&self, current: &Current) -> Result<bool> {
        let quarantine = self.environment.layout.quarantine();
        self.files.copied_aside(&current.location, &quarantine)
    }

    /// Snapshots the dataset, verifies the copy and records it. Returns the
    /// audit row of the snapshot, still to be written.
    fn protect(
        &self,
        instance: RecordId,
        source: &DatasetLocation,
        operation: AuditAction,
        progress: &dyn ProgressSink,
    ) -> Result<(ProtectionInfo, AuditEntry)> {
        let id = self.environment.ids.next_id();
        let target = self.environment.layout.new_protection_snapshot(id)?;
        progress.stage(OperationStage::Snapshotting);
        let taken = self.files.snapshot(source, &target)?;
        progress.stage(OperationStage::CheckingIntegrity);
        if self.files.verify_snapshot(&target)? != taken {
            return Err(BackendError::PreOperationBackupFailed);
        }
        let created_at = self.environment.clock.now();
        let location_display = target.display().to_string();
        self.catalog.record_protection_snapshot(ProtectionRecord {
            id,
            location: target,
            instance,
            operation,
            snapshot: taken,
            created_at,
        })?;
        let row = AuditEntry {
            subject: Some(AuditSubject {
                kind: "protection_snapshot",
                id,
            }),
            ..AuditEntry::succeeded(
                created_at,
                self.environment.actor,
                AuditAction::BackupSnapshot,
            )
        };
        let protection = ProtectionInfo {
            created_at,
            location_display,
            verified: true,
        };
        Ok((protection, row))
    }
}

/// Only a registered dataset is migrated in place: the legacy store in the
/// profile root is never written.
fn upgradable(current: Current) -> Result<(ActiveDataset, u32)> {
    match (current.state, current.active) {
        (DatasetState::UpgradeRequired { found, .. }, Some(active)) => Ok((active, found)),
        (state, _) => Err(refusal(state)),
    }
}

/// A version-1 store in the profile root that no registry row names yet.
fn adoptable(current: Current) -> Result<DatasetLocation> {
    match (current.state, current.active) {
        (
            DatasetState::UpgradeRequired {
                legacy_layout: true,
                ..
            },
            None,
        ) => Ok(current.location),
        (state, _) => Err(refusal(state)),
    }
}

fn upgrade_report(outcome: MigrationOutcome, pre_operation: PreOperationBackup) -> UpgradeReport {
    UpgradeReport {
        from: outcome.from,
        to: outcome.to,
        pre_operation,
    }
}

pub(crate) fn ensure_not_cancelled(cancel: &CancelToken) -> Result<()> {
    if cancel.is_cancelled() {
        return Err(BackendError::Cancelled);
    }
    Ok(())
}

fn unreadable_registry(error: BackendError) -> DatasetState {
    let problem = match error {
        BackendError::DatasetDamaged => {
            return DatasetState::Damaged(DamageReason::RegistryDamaged);
        }
        BackendError::PermissionDenied => AccessProblem::PermissionDenied,
        BackendError::DiskFull => AccessProblem::DiskFull,
        BackendError::Busy => AccessProblem::Busy,
        _ => AccessProblem::Io,
    };
    DatasetState::Inaccessible(problem)
}

/// Why an operation cannot run on a dataset in this state.
pub fn refusal(state: DatasetState) -> BackendError {
    match state {
        DatasetState::NotInitialized => BackendError::DatasetNotInitialized,
        // Already current, typically because another process got there first.
        DatasetState::Ready { .. } => BackendError::InvalidValue,
        DatasetState::UpgradeRequired { .. } => BackendError::SchemaUpgradeRequired,
        DatasetState::TooNew { .. } => BackendError::SchemaTooNew,
        DatasetState::Foreign => BackendError::DatasetForeign,
        DatasetState::Damaged(DamageReason::ChecksumMismatch) => {
            BackendError::SchemaChecksumMismatch
        }
        DatasetState::Damaged(_) => BackendError::DatasetDamaged,
        DatasetState::Inaccessible(problem) => match problem {
            AccessProblem::PermissionDenied => BackendError::PermissionDenied,
            AccessProblem::DiskFull => BackendError::DiskFull,
            AccessProblem::Busy => BackendError::Busy,
            AccessProblem::Io => BackendError::Storage,
        },
    }
}
