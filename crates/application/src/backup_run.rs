//! One backup run: snapshot, export, package, verify, seal, publish to each
//! destination independently, prune, record and audit.

use std::path::Path;

use wl_backend_api::{
    BackendError, BackupRunId, BackupRunReport, BackupSettingsView, BackupTrigger, CancelToken,
    CopyFailure, DatasetState, EncryptionSetting, OperationStage, ProgressSink, Result, RunOutcome,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{
    ActiveDataset, ArchiveManifest, AuditAction, AuditEntry, AuditOutcome, AuditSeq, AuditSubject,
    BackupService, BusinessStore, BusinessTx, CopyRecord, CopyState, DestinationRecord, HeldLock,
    InspectDepth, LockKind, MaintenanceEntry, OLDEST_ARCHIVE_SCHEMA, PlainArchive,
    PreOperationArchive, RunRecord, RunState, SealedArchive,
    dataset::{ensure_not_cancelled, refusal},
    retention::keep_set,
};

const OPERATION: &str = "backup";

/// Whether the caller already keeps the dataset still.
#[derive(Clone, Copy)]
enum DatasetAccess {
    Acquire,
    HeldByCaller,
}

/// What a run is going to do, settled before it writes anything.
struct Plan {
    settings: BackupSettingsView,
    /// `None` for the acknowledged plaintext choice.
    recipient: Option<String>,
    destinations: Vec<DestinationRecord>,
    active: ActiveDataset,
}

/// The progress and cancellation of one run.
#[derive(Clone, Copy)]
struct Job<'a> {
    access: DatasetAccess,
    progress: &'a dyn ProgressSink,
    cancel: &'a CancelToken,
}

impl Job<'_> {
    fn enter(&self, stage: OperationStage) -> Result<()> {
        self.progress.stage(stage);
        ensure_not_cancelled(self.cancel)
    }
}

impl<S: BusinessStore> BackupService<S> {
    pub(crate) fn run(
        &self,
        trigger: BackupTrigger,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<BackupRunReport> {
        progress.stage(OperationStage::WaitingForLock);
        let _held = self
            .ports
            .lock
            .acquire(LockKind::MaintenanceExclusive)
            .inspect_err(|&error| self.record_unstarted(trigger, error))?;
        let job = Job {
            access: DatasetAccess::Acquire,
            progress,
            cancel,
        };
        let (plan, run) = self
            .open_run(trigger, cancel)
            .inspect_err(|&error| self.record_unstarted(trigger, error))?;
        self.complete(plan, run, job)
    }

    /// Settles what to do and records the run as started.
    fn open_run(&self, trigger: BackupTrigger, cancel: &CancelToken) -> Result<(Plan, RunRecord)> {
        let plan = self.plan()?;
        ensure_not_cancelled(cancel)?;
        let run = self.begin(trigger, &plan)?;
        Ok((plan, run))
    }

    fn complete(&self, plan: Plan, mut run: RunRecord, job: Job<'_>) -> Result<BackupRunReport> {
        let published = self.produce_and_publish(&plan, &mut run, job);
        let finished = self.finish(&mut run, job.access, published.err());
        // The failure of the run matters more than that of its record.
        published?;
        let finished_at = finished?;
        self.report(&run, finished_at, &plan.destinations)
    }

    fn plan(&self) -> Result<Plan> {
        let settings = self.ports.catalog.settings()?;
        let recipient = match settings.encryption {
            EncryptionSetting::PlaintextAcknowledged => None,
            EncryptionSetting::Recipient if settings.recipient.is_some() => {
                settings.recipient.clone()
            }
            _ => return Err(BackendError::RecipientInvalid),
        };
        let destinations = self.ports.catalog.destinations()?;
        if destinations.is_empty() {
            return Err(BackendError::InvalidValue);
        }
        let active = self.ports.catalog.active()?;
        Ok(Plan {
            settings,
            recipient,
            destinations,
            active: active.ok_or(BackendError::DatasetNotInitialized)?,
        })
    }

    /// Records the run as running, with a pending copy per destination, so that
    /// a start after a crash knows what to clear.
    fn begin(&self, trigger: BackupTrigger, plan: &Plan) -> Result<RunRecord> {
        let id = BackupRunId(self.environment.ids.next_id());
        let pending = CopyRecord {
            run: id,
            file_name: String::new(),
            state: CopyState::Pending,
            bytes: None,
            sha256: None,
            verified_at: None,
        };
        let run = RunRecord {
            id,
            trigger,
            started_at: self.environment.clock.now(),
            state: RunState::Running,
            instance: plan.active.instance,
            audit_seq: None,
            plaintext_sha256: None,
            ciphertext_sha256: None,
            reason_code: None,
            copies: (plan.destinations.iter())
                .map(|destination| (destination.id, pending.clone()))
                .collect(),
        };
        self.ports.catalog.record_run(&run)?;
        Ok(run)
    }

    fn produce_and_publish(&self, plan: &Plan, run: &mut RunRecord, job: Job<'_>) -> Result<()> {
        // Dropped, and so deleted, on every way out.
        let staging = self.staging(run.id.0)?;
        let sealed = self.produce(plan, run, &staging.directory, job)?;
        // Recorded before any copy exists: after a kill, the digest is what
        // proves a published file to be this run's.
        self.ports.catalog.record_run(run)?;
        for destination in &plan.destinations {
            job.progress
                .stage(OperationStage::Publishing(destination.id));
            // Once one copy exists the run completes.
            if !run.copies.iter().any(|(_, copy)| is_verified(copy)) {
                ensure_not_cancelled(job.cancel)?;
            }
            self.publish(plan, run, destination, &sealed, job.progress)?;
        }
        Ok(())
    }

    /// The verified archive to publish, built in `staging`.
    fn produce(
        &self,
        plan: &Plan,
        run: &mut RunRecord,
        staging: &Path,
        job: Job<'_>,
    ) -> Result<SealedArchive> {
        job.enter(OperationStage::Snapshotting)?;
        let (database, schema) = self.snapshot(plan, staging, job.access)?;
        job.enter(OperationStage::CheckingIntegrity)?;
        let snapshot = self.ports.files.verify_snapshot(&database)?;
        job.enter(OperationStage::Exporting)?;
        let exported = self.ports.files.export(&database, staging, schema)?;
        let language = self.ports.catalog.language()?;
        self.ports
            .workspace
            .stage_settings(staging, &plan.settings, language)?;
        job.enter(OperationStage::Packaging)?;
        run.audit_seq = snapshot.audit_seq;
        let plain = self.ports.codec.build(
            staging,
            &ArchiveManifest {
                created_at: run.started_at,
                app_version: self.environment.app_version.clone(),
                schema_version: schema,
                lineage_id: exported.lineage_id,
                synthetic: exported.synthetic,
                audit_seq: snapshot.audit_seq.unwrap_or(AuditSeq(0)),
                entries: Vec::new(),
                summary: exported.summary,
            },
        )?;
        job.enter(OperationStage::VerifyingArchive)?;
        self.ports.codec.verify(&plain)?;
        run.plaintext_sha256 = Some(plain.sha256.clone());
        self.seal(plan, run, plain, job)
    }

    /// The only stretch of a run that keeps the dataset from changing. Returns
    /// the database copy and its schema.
    fn snapshot(
        &self,
        plan: &Plan,
        staging: &Path,
        access: DatasetAccess,
    ) -> Result<(std::path::PathBuf, u32)> {
        let _held = self.share_dataset(access)?;
        let location = &plan.active.location;
        let state = self.ports.files.inspect(location, InspectDepth::Ordinary)?;
        let schema = archivable_schema(state, access)?;
        let database = self.ports.workspace.database_target(staging)?;
        self.ports.files.snapshot(location, &database)?;
        self.ports
            .workspace
            .stage_files(location, staging, plan.active.synthetic)?;
        Ok((database, schema))
    }

    /// An encryption failure ends the run: the plain archive is never a
    /// fallback.
    fn seal(
        &self,
        plan: &Plan,
        run: &mut RunRecord,
        plain: PlainArchive,
        job: Job<'_>,
    ) -> Result<SealedArchive> {
        let Some(recipient) = &plan.recipient else {
            return Ok(SealedArchive {
                path: plain.path,
                bytes: plain.bytes,
                sha256: plain.sha256,
                created_at: plain.created_at,
                encrypted: false,
            });
        };
        job.enter(OperationStage::Encrypting)?;
        let sealed = self
            .ports
            .codec
            .seal(&plain, std::slice::from_ref(recipient))?;
        run.ciphertext_sha256 = Some(sealed.sha256.clone());
        Ok(sealed)
    }

    fn publish(
        &self,
        plan: &Plan,
        run: &mut RunRecord,
        destination: &DestinationRecord,
        sealed: &SealedArchive,
        progress: &dyn ProgressSink,
    ) -> Result<()> {
        let copy = self
            .ports
            .publisher
            .publish(sealed, &destination.path, run.id)?;
        progress.stage(OperationStage::VerifyingCopy(destination.id));
        set_copy(run, destination, copy.clone());
        self.ports.catalog.record_run(run)?;
        // A destination whose copy failed is never pruned.
        if is_verified(&copy) {
            progress.stage(OperationStage::Pruning(destination.id));
            self.prune(plan, run, destination, &copy)?;
        }
        Ok(())
    }

    fn prune(
        &self,
        plan: &Plan,
        run: &mut RunRecord,
        destination: &DestinationRecord,
        current: &CopyRecord,
    ) -> Result<()> {
        let copies = self.ports.catalog.copies(destination.id)?;
        let now = self.environment.clock.now();
        let keep = keep_set(&copies, now, plan.settings.retention);
        let delete: Vec<_> = copies
            .into_iter()
            .filter(|copy| is_verified(copy) && !keep.contains(&copy.run))
            .collect();
        if delete.is_empty() {
            return Ok(());
        }
        // A destination that cannot be pruned keeps its copies listed.
        let Ok(changed) = self
            .ports
            .publisher
            .prune(&destination.path, current, &delete)
        else {
            return Ok(());
        };
        if let Some(found) = changed.iter().find(|copy| copy.run == run.id) {
            set_copy(run, destination, found.clone());
        }
        self.ports.catalog.record_run(&RunRecord {
            copies: (changed.into_iter())
                .map(|copy| (destination.id, copy))
                .collect(),
            ..run.clone()
        })
    }

    /// Settles the copies never attempted, then records and audits the run.
    fn finish(
        &self,
        run: &mut RunRecord,
        access: DatasetAccess,
        failure: Option<BackendError>,
    ) -> Result<UtcTimestamp> {
        if let Some(error) = failure {
            fail_pending(run, copy_failure(error));
            run.reason_code = Some(error.code().to_owned());
        }
        let at = self.environment.clock.now();
        let outcome = outcome_of(run);
        run.state = RunState::Finished { at, outcome };
        self.ports.catalog.record_run(run)?;
        let audited = match outcome {
            RunOutcome::Succeeded => AuditOutcome::Succeeded,
            RunOutcome::Partial | RunOutcome::Failed => AuditOutcome::Failed,
        };
        let detail = failure.map(BackendError::code);
        self.record_trail(run, access, at, audited, detail)?;
        Ok(at)
    }

    fn record_trail(
        &self,
        run: &RunRecord,
        access: DatasetAccess,
        at: UtcTimestamp,
        outcome: AuditOutcome,
        detail_code: Option<&'static str>,
    ) -> Result<()> {
        let entry = AuditEntry {
            occurred_at: at,
            actor: self.environment.actor,
            action: AuditAction::BackupPublish,
            subject: Some(run_subject(run.id)),
            outcome,
            detail_code,
        };
        self.append_trail(run.instance, access, entry)
    }

    /// The audit row of the dataset and the maintenance log of the profile.
    fn append_trail(
        &self,
        instance: RecordId,
        access: DatasetAccess,
        entry: AuditEntry,
    ) -> Result<()> {
        let (occurred_at, outcome, detail_code) =
            (entry.occurred_at, entry.outcome, entry.detail_code);
        let audited = self
            .share_dataset(access)
            .and_then(|_held| self.ports.store.write(|tx| tx.append_audit(entry)));
        // Copies may already exist, so a missing audit row is noted, not a
        // failure.
        self.ports.catalog.log(MaintenanceEntry {
            occurred_at,
            operation: OPERATION,
            outcome,
            instance: Some(instance),
            detail_code: match audited {
                Ok(_) => detail_code,
                Err(_) => Some("AUDIT_UNAVAILABLE"),
            },
        })
    }

    fn share_dataset(&self, access: DatasetAccess) -> Result<Option<HeldLock>> {
        match access {
            DatasetAccess::Acquire => self.ports.lock.acquire(LockKind::DatasetShared).map(Some),
            DatasetAccess::HeldByCaller => Ok(None),
        }
    }

    /// Audits an attempt that ended before its run was recorded. A scheduled one
    /// is also kept as a failed run, so that it counts as missed, after a
    /// restart too, and is not tried again at once. Best effort: the error of
    /// the attempt is what the caller gets.
    fn record_unstarted(&self, trigger: BackupTrigger, error: BackendError) {
        // A profile without a dataset has no run or audit trail to write to.
        let Ok(Some(active)) = self.ports.catalog.active() else {
            return;
        };
        let at = self.environment.clock.now();
        let scheduled = matches!(
            trigger,
            BackupTrigger::Scheduled | BackupTrigger::StartupOverdue
        );
        let run = scheduled.then(|| self.record_missed(trigger, active.instance, at, error));
        let entry = AuditEntry {
            occurred_at: at,
            actor: self.environment.actor,
            action: AuditAction::BackupPublish,
            subject: run.map(run_subject),
            outcome: AuditOutcome::of_error(error),
            detail_code: Some(error.code()),
        };
        let _ = self.append_trail(active.instance, DatasetAccess::Acquire, entry);
    }

    fn record_missed(
        &self,
        trigger: BackupTrigger,
        instance: RecordId,
        at: UtcTimestamp,
        error: BackendError,
    ) -> BackupRunId {
        let id = BackupRunId(self.environment.ids.next_id());
        // The registry may be busy too.
        let _ = self.ports.catalog.record_run(&RunRecord {
            id,
            trigger,
            started_at: at,
            state: RunState::Finished {
                at,
                outcome: RunOutcome::Failed,
            },
            instance,
            audit_seq: None,
            plaintext_sha256: None,
            ciphertext_sha256: None,
            reason_code: Some(error.code().to_owned()),
            copies: Vec::new(),
        });
        id
    }
}

impl<S: BusinessStore> PreOperationArchive for BackupService<S> {
    fn archive(
        &self,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<Option<BackupRunId>> {
        let settings = self.ports.catalog.settings()?;
        if settings.encryption == EncryptionSetting::Unset
            || self.ports.catalog.destinations()?.is_empty()
        {
            return Ok(None);
        }
        let job = Job {
            access: DatasetAccess::HeldByCaller,
            progress,
            cancel,
        };
        let (plan, run) = self.open_run(BackupTrigger::PreOperation, cancel)?;
        let report = self.complete(plan, run, job)?;
        if report.outcome == RunOutcome::Failed {
            return Err(BackendError::PreOperationBackupFailed);
        }
        Ok(Some(report.id))
    }
}

/// The schema a run archives. Only the backup before an operation, whose caller
/// holds the dataset, reads a store that still needs an upgrade.
fn archivable_schema(state: DatasetState, access: DatasetAccess) -> Result<u32> {
    match (state, access) {
        (DatasetState::Ready { schema }, _) => Ok(schema),
        (DatasetState::UpgradeRequired { found, .. }, DatasetAccess::HeldByCaller)
            if found >= OLDEST_ARCHIVE_SCHEMA =>
        {
            Ok(found)
        }
        _ => Err(refusal(state)),
    }
}

fn run_subject(run: BackupRunId) -> AuditSubject {
    AuditSubject {
        kind: "backup_run",
        id: run.0,
    }
}

pub(crate) fn is_verified(copy: &CopyRecord) -> bool {
    copy.state == CopyState::LocallyVerified
}

fn set_copy(run: &mut RunRecord, destination: &DestinationRecord, copy: CopyRecord) {
    if let Some((_, recorded)) = run.copies.iter_mut().find(|(id, _)| *id == destination.id) {
        *recorded = copy;
    }
}

pub(crate) fn fail_pending(run: &mut RunRecord, failure: CopyFailure) {
    for (_, copy) in &mut run.copies {
        if copy.state == CopyState::Pending {
            copy.state = CopyState::Failed(failure);
        }
    }
}

/// Succeeded when every copy is verified, failed when none is.
pub(crate) fn outcome_of(run: &RunRecord) -> RunOutcome {
    let verified = run.copies.iter().filter(|(_, copy)| is_verified(copy));
    match verified.count() {
        0 => RunOutcome::Failed,
        count if count == run.copies.len() => RunOutcome::Succeeded,
        _ => RunOutcome::Partial,
    }
}

fn copy_failure(error: BackendError) -> CopyFailure {
    match error {
        BackendError::DiskFull => CopyFailure::DiskFull,
        BackendError::PermissionDenied => CopyFailure::PermissionDenied,
        BackendError::Cancelled => CopyFailure::Interrupted,
        _ => CopyFailure::Io,
    }
}
