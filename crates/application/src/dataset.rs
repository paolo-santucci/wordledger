//! Dataset status, creation, upgrade, legacy adoption and copy-aside. Each decision re-inspects the store
//! inside the profile locks, and anything unexpected is refused unchanged.

use wl_backend_api::{
    AccessProblem, BackendError, CancelToken, CopyAsideReport, DamageReason, DatasetState,
    DatasetStatus, OperationStage, PreOperationBackup, ProgressSink, ProtectionInfo, Result,
    UpgradeReport, UserConfirmed,
};
use wl_domain::{Clock, IdSource, RecordId, UtcTimestamp};

use crate::{
    Activation, ActiveDataset, AuditAction, AuditActor, AuditEntry, DatasetFiles, DatasetLayout,
    DatasetLocation, DatasetOrigin, HeldLock, InspectDepth, LockKind, MigrationOutcome,
    NewDatasetInfo, ProfileCatalog, ProfileLock, ProtectionRecord, ReplacedDataset, ReplacedState,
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

pub struct DatasetService<F, C, L> {
    files: F,
    catalog: C,
    lock: L,
    environment: DatasetEnvironment,
}

/// What tells one new dataset from another.
struct NewActive {
    lineage_id: RecordId,
    synthetic: bool,
    origin: DatasetOrigin,
    replaced: Option<ReplacedDataset>,
}

/// The store the profile points at, as just inspected.
struct Current {
    state: DatasetState,
    /// `None` before the first registration, or when the registry is unreadable.
    active: Option<ActiveDataset>,
    location: DatasetLocation,
    registry_readable: bool,
}

impl<F: DatasetFiles, C: ProfileCatalog, L: ProfileLock> DatasetService<F, C, L> {
    pub fn new(files: F, catalog: C, lock: L, environment: DatasetEnvironment) -> Self {
        Self {
            files,
            catalog,
            lock,
            environment,
        }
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
        })
    }

    /// Migrates the active dataset, only after a verified snapshot of it exists.
    /// Cancellation is honoured until the migration starts.
    pub fn upgrade(
        &self,
        _confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<UpgradeReport> {
        progress.stage(OperationStage::WaitingForLock);
        let _held = self.lock_for_maintenance()?;
        ensure_not_cancelled(cancel)?;
        let active = upgradable(self.current()?)?;
        progress.stage(OperationStage::PreOperationBackup);
        let protection = self
            .protect(active.instance, &active.location, progress)
            .map_err(|_| BackendError::PreOperationBackupFailed)?;
        ensure_not_cancelled(cancel)?;
        progress.stage(OperationStage::Migrating);
        let outcome = self
            .files
            .migrate(&active.location, self.migration_audit())?;
        Ok(upgrade_report(outcome, protection))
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
        let protection = self
            .catalog
            .prepare()
            .and_then(|()| self.protect(legacy.instance, &legacy.location, progress))
            .map_err(|_| BackendError::PreOperationBackupFailed)?;
        ensure_not_cancelled(cancel)?;
        progress.stage(OperationStage::Migrating);
        let instance = self.environment.ids.next_id();
        let location = self.environment.layout.new_dataset(instance)?;
        self.files
            .snapshot(&legacy.location, &location.database())?;
        let outcome = self.files.migrate(&location, self.migration_audit())?;
        let state = self.files.inspect(&location, InspectDepth::Startup)?;
        if !matches!(state, DatasetState::Ready { .. }) {
            return Err(refusal(state));
        }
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
        })?;
        Ok(upgrade_report(outcome, protection))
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
        progress.stage(OperationStage::CopyingAside);
        let id = self.environment.ids.next_id();
        let target = self.environment.layout.new_quarantine(id)?;
        self.files.copy_aside(&current.location, &target)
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

    fn current(&self) -> Result<Current> {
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
            // No backup run exists yet; protection snapshots never count.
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

    /// Snapshots the dataset, verifies the copy and records it.
    fn protect(
        &self,
        instance: RecordId,
        source: &DatasetLocation,
        progress: &dyn ProgressSink,
    ) -> Result<ProtectionInfo> {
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
            operation: AuditAction::SchemaMigrate,
            snapshot: taken,
            created_at,
        })?;
        Ok(ProtectionInfo {
            created_at,
            location_display,
            verified: true,
        })
    }
}

/// Only a registered dataset is migrated in place: the legacy store in the
/// profile root is never written.
fn upgradable(current: Current) -> Result<ActiveDataset> {
    match (current.state, current.active) {
        (DatasetState::UpgradeRequired { .. }, Some(active)) => Ok(active),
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

fn upgrade_report(outcome: MigrationOutcome, protection: ProtectionInfo) -> UpgradeReport {
    UpgradeReport {
        from: outcome.from,
        to: outcome.to,
        pre_operation: PreOperationBackup::ProtectionSnapshot(protection),
    }
}

fn ensure_not_cancelled(cancel: &CancelToken) -> Result<()> {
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
