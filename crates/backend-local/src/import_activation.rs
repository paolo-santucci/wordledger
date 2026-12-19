//! The owner's signoff and activation of a staged migration (FR-92, FR-95).
//!
//! A TO3000 import stages into its own dataset, `imports/<run id>` of the
//! profile, which no registry names (the staging task creates it there; this
//! module finds it by that path). The owner decides on the latest reconciliation
//! report:
//!
//! - **Accept** is bound to the report digest the run stores: another digest is
//!   `MIGRATION_REPORT_STALE`, a report with a discrepancy is refused as
//!   `MIGRATION_SIGNOFF_REQUIRED` (no accepted signoff can exist for it). The
//!   signoff is committed in the staged dataset first, so an activation that
//!   fails after it is retried by the same call.
//! - **Activation** needs that accepted signoff and nothing else.
//!   Under the maintenance and exclusive dataset locks it protects the dataset
//!   it replaces (a full backup when one is configured, a verified protection
//!   snapshot otherwise), moves the staged dataset among the datasets, and
//!   commits the registry, which names the prior dataset as retained. The prior
//!   dataset is never touched.
//! - **Reject** ends the run and leaves the live dataset as it is. The contract
//!   answers with an [ActivationReport] that names nothing retained.
//! - **Abandon** ends a run that is not activated and deletes its staging.
//!
//! Only [crate::GuiBackend] reaches these; no external adapter does.

use std::fs;

use wl_application::{
    Activation, AuditAction, AuditActor, AuditEntry, AuditSubject, BusinessStore, BusinessTx,
    DatasetFiles, DatasetLayout, DatasetLocation, DatasetOrigin, InspectDepth, LockKind,
    MigrationRunState, MigrationSignoffs, MigrationStaging, PreOperationArchive, ProfileCatalog,
    ProfileLock, ProtectionRecord, ReplacedDataset, ReplacedState, RestoreWorkspace,
    StoredMigrationRun, StoredSignoff, refusal,
};
use wl_backend_api::{
    ActivationReport, BackendError, CancelToken, DatasetState, MigrationRunId, OperationId,
    OperationStage, PreOperationBackup, ProgressSink, ProtectionInfo, Result, RuleViolation,
    Signoff, UserConfirmed,
};
use wl_domain::{IdSource, RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles};
use wl_platform::{ProfileLayout, RandomIdSource};

use crate::{LocalBackend, backups::ProfileWorkspace, imports};

/// The folder of the profile that holds the datasets staged by an import.
const STAGED_IMPORTS: &str = "imports";

/// What the registry records as the origin of an activated import.
///
/// BLOCKER: the registry's CHECK list (`profile/0001_profile.sql`) has no
/// `imported` value, so `DatasetOrigin::Imported` is refused by the registry
/// until a registry migration widens it. The provenance stays in the dataset
/// itself (its `mig_run` row and audit trail). Switch this to
/// `DatasetOrigin::Imported` with that migration.
const REGISTRY_ORIGIN: DatasetOrigin = DatasetOrigin::Restored;

/// Where the dataset staged for `run` lives.
pub(crate) fn staged_location(layout: &ProfileLayout, run: MigrationRunId) -> DatasetLocation {
    DatasetLocation::new(layout.root().join(STAGED_IMPORTS).join(run.0.to_string()))
}

pub(crate) fn signoff(
    backend: &LocalBackend,
    run: MigrationRunId,
    report_sha256: String,
    decision: Signoff,
    _confirmed: UserConfirmed,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<ActivationReport> {
    // Accept is only as good as the report it presents: any failure to read
    // the latest report refuses it.
    let has_discrepancies = || imports::report(backend, run).map(|r| r.has_discrepancies());
    decide(
        backend,
        run,
        &report_sha256,
        decision,
        &has_discrepancies,
        cancel,
        progress,
    )
}

pub(crate) fn abandon(backend: &LocalBackend, run: MigrationRunId) -> Result<()> {
    let layout = backend.layout()?;
    let _held = lock(&layout, &quiet())?;
    let staged = Staged::open(backend, &layout, run)?;
    let stored = staged.run()?;
    staged.move_run(&stored, MigrationRunState::Abandoned)?;
    // Best effort: what is left is deleted with the next abandon of the run.
    let _ = fs::remove_dir_all(staged.location.directory());
    Ok(())
}

/// The owner's decision on the report with digest `presented`.
/// `has_discrepancies` reads the latest report when an Accept needs it.
pub(crate) fn decide(
    backend: &LocalBackend,
    run: MigrationRunId,
    presented: &str,
    decision: Signoff,
    has_discrepancies: &dyn Fn() -> Result<bool>,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<ActivationReport> {
    let layout = backend.layout()?;
    let held = lock(&layout, progress)?;
    let staged = Staged::open(backend, &layout, run)?;
    let stored = staged.run()?;
    require_latest(&stored, presented)?;
    match decision {
        Signoff::Reject => staged.reject(&stored, presented),
        Signoff::Accept => {
            if has_discrepancies()? {
                return Err(BackendError::MigrationSignoffRequired);
            }
            staged.accept(&stored, presented)?;
            drop(held);
            activate(backend, run, cancel, progress)
        }
    }
}

/// Activates the staged dataset of `run`, which must have an accepted signoff
/// of its latest report.
pub(crate) fn activate(
    backend: &LocalBackend,
    run: MigrationRunId,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<ActivationReport> {
    let layout = backend.layout()?;
    let _held = lock(&layout, progress)?;
    let staged = Staged::open(backend, &layout, run)?;
    staged.require_accepted()?;
    if cancel.is_cancelled() {
        return Err(BackendError::Cancelled);
    }
    let replaced = staged.protect_prior(cancel, progress)?;
    progress.stage(OperationStage::Activating);
    staged.swap(replaced)
}

/// The stored report digest is the latest reconciliation.
fn require_latest(stored: &StoredMigrationRun, presented: &str) -> Result<()> {
    match stored.report_sha256.as_deref() {
        Some(latest) if latest == presented => Ok(()),
        _ => Err(BackendError::MigrationReportStale),
    }
}

fn invalid_transition() -> BackendError {
    BackendError::Rule(RuleViolation::InvalidTransition)
}

/// Maintenance lock first, then the dataset lock, as every maintenance does.
fn lock(
    layout: &ProfileLayout,
    progress: &dyn ProgressSink,
) -> Result<(wl_application::HeldLock, wl_application::HeldLock)> {
    progress.stage(OperationStage::WaitingForLock);
    let locks = layout.locks();
    let maintenance = locks.acquire(LockKind::MaintenanceExclusive)?;
    let dataset = locks.acquire(LockKind::DatasetExclusive)?;
    Ok((maintenance, dataset))
}

fn quiet() -> impl ProgressSink {
    struct Quiet;
    impl ProgressSink for Quiet {
        fn stage(&self, _: OperationStage) {}
    }
    Quiet
}

/// One staged dataset, opened for the owner's decision.
struct Staged<'a> {
    backend: &'a LocalBackend,
    layout: &'a ProfileLayout,
    run: MigrationRunId,
    location: DatasetLocation,
    store: SqliteBusinessStore,
}

impl<'a> Staged<'a> {
    fn open(
        backend: &'a LocalBackend,
        layout: &'a ProfileLayout,
        run: MigrationRunId,
    ) -> Result<Self> {
        let location = staged_location(layout, run);
        if !location.database().is_file() {
            return Err(BackendError::NotFound);
        }
        let store = SqliteBusinessStore::staged(location.clone());
        Ok(Self {
            backend,
            layout,
            run,
            location,
            store,
        })
    }

    fn run(&self) -> Result<StoredMigrationRun> {
        self.store
            .read(|tx| tx.run(self.run))?
            .ok_or(BackendError::NotFound)
    }

    fn now(&self) -> UtcTimestamp {
        self.backend.clock.now()
    }

    fn move_run(&self, stored: &StoredMigrationRun, to: MigrationRunState) -> Result<()> {
        let at = self.now();
        let (run, from) = (self.run, stored.state);
        self.store.write(|tx| tx.move_run(run, from, to, None, at))
    }

    /// Records the owner's decision and moves the run, in one transaction with
    /// its audit row.
    fn decided(&self, presented: &str, decision: Signoff, to: MigrationRunState) -> Result<()> {
        let (at, run) = (self.now(), self.run);
        let actor = self.backend.actor();
        self.store.write(|tx| {
            tx.record_signoff(&StoredSignoff {
                run,
                report_sha256: presented.to_owned(),
                decision,
                signed_at: at,
            })?;
            tx.move_run(run, MigrationRunState::Reconciled, to, None, at)?;
            tx.append_audit(audit(at, actor, run))?;
            Ok(())
        })
    }

    fn reject(&self, stored: &StoredMigrationRun, presented: &str) -> Result<ActivationReport> {
        require_reconciled(stored)?;
        self.decided(presented, Signoff::Reject, MigrationRunState::Rejected)?;
        Ok(ActivationReport {
            activated_at: self.now(),
            retained_previous: None,
            pre_operation: None,
        })
    }

    /// A run already signed off is waiting for its activation: the signoff it
    /// has stays, and a new one is not recorded.
    fn accept(&self, stored: &StoredMigrationRun, presented: &str) -> Result<()> {
        match stored.state {
            MigrationRunState::Reconciled => {
                self.decided(presented, Signoff::Accept, MigrationRunState::SignedOff)
            }
            MigrationRunState::SignedOff => Ok(()),
            _ => Err(invalid_transition()),
        }
    }

    /// The run is signed off, and the signoff accepts the report it has now.
    fn require_accepted(&self) -> Result<()> {
        let run = self.run;
        let (stored, signed) = self.store.read(|tx| Ok((tx.run(run)?, tx.signoff(run)?)))?;
        let stored = stored.ok_or(BackendError::NotFound)?;
        let accepted = signed.is_some_and(|signed| {
            signed.decision == Signoff::Accept
                && stored.report_sha256.as_deref() == Some(signed.report_sha256.as_str())
        });
        if stored.state == MigrationRunState::SignedOff && accepted {
            return Ok(());
        }
        Err(BackendError::MigrationSignoffRequired)
    }

    /// Protects the dataset the activation replaces: a full backup when one is
    /// configured, a verified protection snapshot otherwise. Nothing to
    /// replace is nothing to protect.
    fn protect_prior(&self, cancel: &CancelToken, progress: &dyn ProgressSink) -> Result<Prior> {
        let catalog = self.backend.catalog();
        let Some(active) = catalog.active()? else {
            return Ok(Prior::default());
        };
        let schema = match SqliteDatasetFiles.inspect(&active.location, InspectDepth::Ordinary)? {
            DatasetState::Ready { schema } => schema,
            state => return Err(refusal(state)),
        };
        progress.stage(OperationStage::PreOperationBackup);
        let backup = self
            .back_up(&active.location, active.instance, schema, cancel, progress)
            .map_err(|_| BackendError::PreOperationBackupFailed)?;
        Ok(Prior {
            replaced: Some(ReplacedDataset {
                instance: active.instance,
                location: active.location,
                state: ReplacedState::Retained,
            }),
            epoch: active.epoch,
            backup: Some(backup),
        })
    }

    fn back_up(
        &self,
        location: &DatasetLocation,
        instance: RecordId,
        _schema: u32,
        cancel: &CancelToken,
        progress: &dyn ProgressSink,
    ) -> Result<PreOperationBackup> {
        if let Some(run) = self.backend.backups()?.archive(progress, cancel)? {
            return Ok(PreOperationBackup::Archive(run));
        }
        let id = RandomIdSource.next_id();
        let target = self.layout.new_protection_snapshot(id)?;
        progress.stage(OperationStage::Snapshotting);
        let taken = SqliteDatasetFiles.snapshot(location, &target)?;
        progress.stage(OperationStage::CheckingIntegrity);
        if SqliteDatasetFiles.verify_snapshot(&target)? != taken {
            return Err(BackendError::PreOperationBackupFailed);
        }
        let created_at = self.now();
        let location_display = target.display().to_string();
        self.backend
            .catalog()
            .record_protection_snapshot(ProtectionRecord {
                id,
                location: target,
                instance,
                operation: AuditAction::Business(OperationId::MigrationSignoff),
                snapshot: taken,
                created_at,
            })?;
        Ok(PreOperationBackup::ProtectionSnapshot(ProtectionInfo {
            created_at,
            location_display,
            verified: true,
        }))
    }

    /// Moves the staged dataset among the datasets and commits the registry.
    /// The run's own record follows, best effort: once the registry names the
    /// dataset the activation has happened, and a run left `signed_off` in it
    /// is only a late label.
    fn swap(&self, prior: Prior) -> Result<ActivationReport> {
        let instance = RandomIdSource.next_id();
        let lineage_id = SqliteDatasetFiles.lineage_id(&self.location)?;
        let location =
            ProfileWorkspace::new(self.layout.clone()).promote(&self.location, instance)?;
        let retained_previous = prior
            .replaced
            .as_ref()
            .map(|replaced| replaced.location.directory().display().to_string());
        let activated_at = self.now();
        self.backend.catalog().register_and_activate(Activation {
            instance,
            location: location.clone(),
            lineage_id,
            synthetic: false,
            origin: REGISTRY_ORIGIN,
            epoch: prior.epoch + 1,
            activated_at,
            replaced: prior.replaced,
            staged_restore: None,
        })?;
        let (run, at) = (self.run, self.now());
        let _ = SqliteBusinessStore::staged(location).write(|tx| {
            tx.move_run(
                run,
                MigrationRunState::SignedOff,
                MigrationRunState::Activated,
                None,
                at,
            )
        });
        Ok(ActivationReport {
            activated_at,
            retained_previous,
            pre_operation: prior.backup,
        })
    }
}

/// What an activation replaces, and how it was protected.
#[derive(Default)]
struct Prior {
    replaced: Option<ReplacedDataset>,
    epoch: u32,
    backup: Option<PreOperationBackup>,
}

fn require_reconciled(stored: &StoredMigrationRun) -> Result<()> {
    match stored.state {
        MigrationRunState::Reconciled => Ok(()),
        _ => Err(invalid_transition()),
    }
}

fn audit(at: UtcTimestamp, actor: AuditActor, run: MigrationRunId) -> AuditEntry {
    AuditEntry {
        subject: Some(AuditSubject {
            kind: "migration_run",
            id: run.0,
        }),
        ..AuditEntry::succeeded(
            at,
            actor,
            AuditAction::Business(OperationId::MigrationSignoff),
        )
    }
}

#[cfg(test)]
#[path = "import_activation_tests.rs"]
mod tests;
