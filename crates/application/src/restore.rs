//! Restore: an archive is extracted and verified in staging, reviewed by the
//! owner, and only then takes the place of the active dataset. The commit
//! boundary is one registry transaction; the prior dataset is never touched.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use wl_backend_api::{
    ActivationReport, ArchiveRejection, BackendError, CancelToken, DamageReason, DatasetState,
    OperationStage, PreOperationBackup, ProgressSink, RestoreAdmin, Result, StageRestore,
    StagedRestore, StagedRestoreId, UserConfirmed,
};
use wl_domain::{FileSummary, RecordId};

use crate::{
    Activation, ArchiveCodec, ArchiveManifest, AuditAction, AuditEntry, AuditOutcome, AuditSeq,
    AuditSubject, BackupWorkspace, CopyRecord, CopyState, DatasetFiles, DatasetLocation,
    DatasetOrigin, DatasetService, ExtractLimits, FixtureArtifacts, HeldLock, LockKind,
    ProfileCatalog, ProfileLock, ReplacedDataset, ReplacedState, StagedRestoreRecord,
    StagedRestoreState,
    backup::Staging,
    dataset::{Current, ensure_not_cancelled, refusal},
    revision,
};

/// The staged directory laid out like a dataset directory.
const STAGED_DATASET: &str = "dataset";

/// What restore needs from the profile layout besides staging.
pub trait RestoreWorkspace: BackupWorkspace {
    /// Renames a staged dataset directory into the datasets under `instance`.
    /// The rename is durable when this returns.
    fn promote(&self, staged: &DatasetLocation, instance: RecordId) -> Result<DatasetLocation>;
    /// Whether the archive at `path` is not a plain ZIP.
    fn is_encrypted(&self, path: &Path) -> Result<bool>;
}

pub struct RestorePorts {
    pub codec: Box<dyn ArchiveCodec>,
    pub workspace: Box<dyn RestoreWorkspace>,
    pub artifacts: Box<dyn FixtureArtifacts>,
}

/// The staged restores this process is reviewing. Each holds its review lock,
/// so dropping this leaves them to the next startup cleanup.
#[derive(Default)]
pub struct StagedReviews(Mutex<HashMap<StagedRestoreId, Review>>);

impl StagedReviews {
    fn entries(&self) -> MutexGuard<'_, HashMap<StagedRestoreId, Review>> {
        // Every change is one insertion or removal, so a poisoned map is whole.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A verified staging and what it must still be at activation.
struct Review {
    lock: HeldLock,
    staged: Verified,
}

/// What verification found in the staged directory.
struct Verified {
    location: DatasetLocation,
    database_sha256: String,
    files: FileSummary,
    fixture_manifest: Option<Vec<u8>>,
    lineage_id: RecordId,
    synthetic: bool,
    schema_version: u32,
}

/// What the activation replaces, settled before it changes anything staged.
struct Replacement {
    replaced: Option<ReplacedDataset>,
    pre_operation: Option<PreOperationBackup>,
    epoch: u32,
}

pub struct RestoreService<F, C, L> {
    datasets: DatasetService<F, C, L>,
    ports: RestorePorts,
    reviews: Arc<StagedReviews>,
}

impl<F: DatasetFiles, C: ProfileCatalog, L: ProfileLock> RestoreService<F, C, L> {
    /// `datasets` supplies the pre-operation backup; `reviews` must live as long
    /// as the process may activate what it staged.
    pub fn new(
        datasets: DatasetService<F, C, L>,
        ports: RestorePorts,
        reviews: Arc<StagedReviews>,
    ) -> Self {
        Self {
            datasets,
            ports,
            reviews,
        }
    }

    /// Whether there is an active dataset, and whether it holds business writes
    /// no backup of it has. What cannot be read counts as written.
    fn active_dataset(&self) -> Result<(bool, bool)> {
        let _held = self.datasets.lock_shared()?;
        let current = self.datasets.current()?;
        ensure_restorable(current.state)?;
        Ok(match (current.state, current.active) {
            (DatasetState::NotInitialized, _) => (false, false),
            (DatasetState::Ready { .. }, Some(active)) => {
                let since = self.backed_up_to(active.instance)?;
                let files = self.datasets.files();
                (true, files.business_write_after(&active.location, since)?)
            }
            _ => (true, true),
        })
    }

    /// The last audit row a verified backup of `instance` holds.
    fn backed_up_to(&self, instance: RecordId) -> Result<AuditSeq> {
        let runs = self.datasets.catalog().runs()?;
        let backed_up = runs.into_iter().filter(|run| {
            // A verification time stays on a copy that retention later removed.
            let verified =
                |copy: &CopyRecord| copy.state != CopyState::Pending && copy.verified_at.is_some();
            run.instance == instance && run.copies.iter().any(|(_, copy)| verified(copy))
        });
        Ok(backed_up
            .filter_map(|run| run.audit_seq)
            .max()
            .unwrap_or(AuditSeq(0)))
    }

    /// Extracts the archive into `staging` and checks everything it holds.
    fn verify(
        &self,
        request: &StageRestore,
        staging: &Path,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(Verified, ArchiveManifest)> {
        let enter = |stage| {
            progress.stage(stage);
            ensure_not_cancelled(cancel)
        };
        let codec = &self.ports.codec;
        enter(OperationStage::Decrypting)?;
        let plain = codec.open(&request.archive, request.identity.as_deref(), staging)?;
        enter(OperationStage::Extracting)?;
        let location = DatasetLocation::new(staging.join(STAGED_DATASET));
        let manifest = codec.extract(&plain, &ExtractLimits::default(), location.directory())?;
        enter(OperationStage::VerifyingStaged)?;
        let verified = self.verify_dataset(location, &manifest)?;
        ensure_not_cancelled(cancel)?;
        Ok((verified, manifest))
    }

    fn verify_dataset(
        &self,
        location: DatasetLocation,
        manifest: &ArchiveManifest,
    ) -> Result<Verified> {
        let files = self.datasets.files();
        files.verify_staged(&location, &manifest.summary, manifest.schema_version)?;
        self.upgrade_staged(&location, manifest)?;
        let identity = files.staged_identity(&location)?;
        let stored = self.ports.artifacts.content_summary(&location)?;
        if identity != (manifest.lineage_id, manifest.synthetic) || stored != manifest.summary.files
        {
            return Err(rejected(ArchiveRejection::ReconciliationMismatch));
        }
        Ok(Verified {
            database_sha256: files.staged_digest(&location)?,
            files: stored,
            fixture_manifest: self.ports.artifacts.read_manifest(&location)?,
            lineage_id: manifest.lineage_id,
            synthetic: manifest.synthetic,
            schema_version: manifest.schema_version,
            location,
        })
    }

    /// Brings a staged store of an older schema to the supported one and
    /// verifies it again. The archive is not written.
    fn upgrade_staged(&self, location: &DatasetLocation, manifest: &ArchiveManifest) -> Result<()> {
        let supported = self.datasets.supported_schema();
        if manifest.schema_version >= supported {
            return Ok(());
        }
        let files = self.datasets.files();
        let (at, actor) = self.datasets.stamp();
        files.migrate(
            location,
            AuditEntry::succeeded(at, actor, AuditAction::SchemaMigrate),
        )?;
        let mut expected = manifest.summary.clone();
        // The row the migration records.
        expected.counts.audit_event += 1;
        files.verify_staged(location, &expected, supported)?;
        Ok(())
    }

    /// The staged files are still the ones that were verified.
    fn require_unchanged(&self, staged: &Verified) -> Result<()> {
        let artifacts = &self.ports.artifacts;
        let unchanged = self.datasets.files().staged_digest(&staged.location)?
            == staged.database_sha256
            && artifacts
                .content_summary(&staged.location)
                .map_err(altered)?
                == staged.files
            && artifacts.read_manifest(&staged.location).map_err(altered)?
                == staged.fixture_manifest;
        if !unchanged {
            return Err(rejected(ArchiveRejection::HashMismatch));
        }
        Ok(())
    }

    /// Protects what is about to be replaced: a verified backup of a readable
    /// store, a copy aside of a damaged one.
    fn protect_active(&self, progress: &dyn ProgressSink) -> Result<Replacement> {
        let current = self.datasets.current()?;
        ensure_restorable(current.state)?;
        let previous_epoch = current.active.as_ref().map_or(0, |active| active.epoch);
        let epoch = previous_epoch + 1;
        // Refused now rather than after the swap.
        revision::expose(epoch, 0)?;
        let (replaced, pre_operation) = match current.state {
            DatasetState::NotInitialized => (None, None),
            state => {
                let (replaced, pre_operation) = self.protect_store(current, state, progress)?;
                (Some(replaced), pre_operation)
            }
        };
        Ok(Replacement {
            replaced,
            pre_operation,
            epoch,
        })
    }

    fn protect_store(
        &self,
        current: Current,
        state: DatasetState,
        progress: &dyn ProgressSink,
    ) -> Result<(ReplacedDataset, Option<PreOperationBackup>)> {
        let instance = current
            .active
            .map_or_else(|| self.datasets.new_id(), |active| active.instance);
        let location = current.location;
        let schema = match state {
            DatasetState::Ready { schema } => schema,
            DatasetState::UpgradeRequired { found, .. } => found,
            DatasetState::Damaged(_) => {
                self.datasets.ensure_copied_aside(&location, progress)?;
                let replaced = ReplacedDataset {
                    instance,
                    location,
                    state: ReplacedState::Damaged,
                };
                return Ok((replaced, None));
            }
            state => return Err(refusal(state)),
        };
        progress.stage(OperationStage::PreOperationBackup);
        let (backup, snapshot_row) = self
            .datasets
            .back_up(
                (instance, &location),
                schema,
                AuditAction::RestoreActivate,
                progress,
                &CancelToken::default(),
            )
            .map_err(|_| BackendError::PreOperationBackupFailed)?;
        if let Some(row) = snapshot_row {
            self.datasets
                .record_audit("backup", instance, Some(&location), row);
        }
        let replaced = ReplacedDataset {
            instance,
            location,
            state: ReplacedState::Retained,
        };
        Ok((replaced, Some(backup)))
    }

    /// Records the restore in the staged store, moves it among the datasets and
    /// commits the registry.
    fn swap(
        &self,
        id: StagedRestoreId,
        staged: &Verified,
        replacement: Replacement,
    ) -> Result<ActivationReport> {
        let (activated_at, actor) = self.datasets.stamp();
        let audit = AuditEntry {
            subject: Some(AuditSubject {
                kind: "staged_restore",
                id: id.0,
            }),
            ..AuditEntry::succeeded(activated_at, actor, AuditAction::RestoreActivate)
        };
        self.datasets
            .files()
            .append_staged_audit(&staged.location, audit)?;
        let instance = self.datasets.new_id();
        let location = self.ports.workspace.promote(&staged.location, instance)?;
        let retained_previous = replacement
            .replaced
            .as_ref()
            .map(|replaced| replaced.location.directory().display().to_string());
        self.datasets.catalog().register_and_activate(Activation {
            instance,
            location,
            lineage_id: staged.lineage_id,
            synthetic: staged.synthetic,
            origin: DatasetOrigin::Restored,
            epoch: replacement.epoch,
            activated_at,
            replaced: replacement.replaced,
            staged_restore: Some(id),
        })?;
        Ok(ActivationReport {
            activated_at,
            retained_previous,
            pre_operation: replacement.pre_operation,
        })
    }

    /// Ends a review and deletes its staging. The caller holds the maintenance
    /// lock, so no startup cleanup races the removal.
    fn close(&self, id: StagedRestoreId, review: Review, state: StagedRestoreState) {
        // Released first: Windows may refuse to remove an open file.
        drop(review.lock);
        // Best effort, and the outcome of the operation stands: the next start
        // deletes what is left.
        let _ = self.datasets.catalog().end_staged_restore(id, state);
        let _ = self.ports.workspace.remove_staging(id.0);
    }

    /// Audits a restore that did not go through, in the dataset it left in
    /// place. Called once its locks are released.
    fn record_unsuccessful(&self, staged: Option<StagedRestoreId>, error: BackendError) {
        // The guard of the diagnostics tool promises that not a byte changes.
        if error == BackendError::SyntheticRequired {
            return;
        }
        let Ok(current) = self.datasets.current() else {
            return;
        };
        // A profile without a dataset has no trail.
        let Some(active) = current.active else {
            return;
        };
        let (at, actor) = self.datasets.stamp();
        let entry = AuditEntry {
            subject: staged.map(|id| AuditSubject {
                kind: "staged_restore",
                id: id.0,
            }),
            outcome: AuditOutcome::of_error(error),
            detail_code: Some(error.code()),
            ..AuditEntry::succeeded(at, actor, AuditAction::RestoreActivate)
        };
        let held = self.datasets.lock_shared();
        let dataset = held.is_ok().then_some(&current.location);
        self.datasets
            .record_audit("restore", active.instance, dataset, entry);
    }

    fn reviewed(&self, id: StagedRestoreId) -> Result<()> {
        if !self.reviews.entries().contains_key(&id) {
            return Err(BackendError::InvalidValue);
        }
        Ok(())
    }

    fn take(&self, id: StagedRestoreId) -> Result<Review> {
        self.reviews
            .entries()
            .remove(&id)
            .ok_or(BackendError::InvalidValue)
    }
}

/// The two restore use cases, before their attempts are audited.
impl<F: DatasetFiles, C: ProfileCatalog, L: ProfileLock> RestoreService<F, C, L> {
    fn stage(
        &self,
        request: StageRestore,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<StagedRestore> {
        progress.stage(OperationStage::WaitingForLock);
        let _maintenance = self.datasets.acquire(LockKind::MaintenanceExclusive)?;
        ensure_not_cancelled(cancel)?;
        let (active_dataset_present, writes_since_last_backup) = self.active_dataset()?;
        let id = StagedRestoreId(self.datasets.new_id());
        // Deleted on every way out until the review takes it over.
        let staging = Staging::create(self.ports.workspace.as_ref(), id.0)?;
        let (verified, manifest) = self.verify(&request, &staging.directory, progress, cancel)?;
        let encrypted = self.ports.workspace.is_encrypted(&request.archive)?;
        // Taken before the maintenance lock is released.
        let lock = self.datasets.acquire(LockKind::StagingReview(id))?;
        let (created_at, _) = self.datasets.stamp();
        let catalog = self.datasets.catalog();
        catalog.prepare()?;
        catalog.record_staged_restore(&StagedRestoreRecord {
            id,
            created_at,
            files_digest: verified.files.digest.clone(),
            schema_version: verified.schema_version,
            synthetic: verified.synthetic,
            database_sha256: verified.database_sha256.clone(),
        })?;
        let review = Review {
            lock,
            staged: verified,
        };
        self.reviews.entries().insert(id, review);
        staging.keep();
        Ok(StagedRestore {
            id,
            created_at,
            schema_version: manifest.schema_version,
            synthetic: manifest.synthetic,
            summary: manifest.summary,
            encrypted,
            active_dataset_present,
            writes_since_last_backup,
        })
    }

    /// A failure before the staged store is written keeps the review, so that
    /// the owner can remove the cause and retry; altered staging and any later
    /// failure end it.
    fn activate(
        &self,
        staged: StagedRestoreId,
        progress: &dyn ProgressSink,
    ) -> Result<ActivationReport> {
        self.reviewed(staged)?;
        progress.stage(OperationStage::WaitingForLock);
        let _held = self.datasets.lock_for_maintenance()?;
        let review = self.take(staged)?;
        let checked = self.require_unchanged(&review.staged);
        if let Err(error @ BackendError::ArchiveRejected(_)) = checked {
            self.close(staged, review, StagedRestoreState::Failed);
            return Err(error);
        }
        let replacement = match checked.and_then(|()| self.protect_active(progress)) {
            Ok(replacement) => replacement,
            Err(error) => {
                self.reviews.entries().insert(staged, review);
                return Err(error);
            }
        };
        progress.stage(OperationStage::Activating);
        let outcome = self.swap(staged, &review.staged, replacement);
        let state = match outcome {
            Ok(_) => StagedRestoreState::Activated,
            Err(_) => StagedRestoreState::Failed,
        };
        self.close(staged, review, state);
        outcome
    }
}

impl<F: DatasetFiles, C: ProfileCatalog, L: ProfileLock> RestoreAdmin for RestoreService<F, C, L> {
    fn stage_restore(
        &self,
        request: StageRestore,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<StagedRestore> {
        self.stage(request, progress, cancel)
            .inspect_err(|&error| self.record_unsuccessful(None, error))
    }

    fn activate_restore(
        &self,
        staged: StagedRestoreId,
        _confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
    ) -> Result<ActivationReport> {
        self.activate(staged, progress)
            .inspect_err(|&error| self.record_unsuccessful(Some(staged), error))
    }

    fn discard_staged(&self, staged: StagedRestoreId) -> Result<()> {
        self.reviewed(staged)?;
        let _held = self.datasets.acquire(LockKind::MaintenanceExclusive)?;
        let review = self.take(staged)?;
        self.close(staged, review, StagedRestoreState::Discarded);
        Ok(())
    }
}

/// Anything but a damaged registry and a store this version must not replace.
fn ensure_restorable(state: DatasetState) -> Result<()> {
    match state {
        DatasetState::NotInitialized
        | DatasetState::Ready { .. }
        | DatasetState::UpgradeRequired { .. } => Ok(()),
        DatasetState::Damaged(reason) if reason != DamageReason::RegistryDamaged => Ok(()),
        state => Err(refusal(state)),
    }
}

fn rejected(reason: ArchiveRejection) -> BackendError {
    BackendError::ArchiveRejected(reason)
}

/// Staged files that can no longer be read as files are altered ones; a
/// condition of this machine is reported as itself.
fn altered(failure: BackendError) -> BackendError {
    match failure {
        BackendError::DiskFull | BackendError::PermissionDenied => failure,
        _ => rejected(ArchiveRejection::HashMismatch),
    }
}
