//! Backups: what the owner chooses and what the profile says about them. A run
//! is in `backup_run`. Every change holds the maintenance lock.

use std::path::{Path, PathBuf};

use wl_backend_api::{
    AddDestination, BackendError, BackupAdmin, BackupOverview, BackupRunId, BackupRunReport,
    BackupSettingsView, BackupTrigger, CancelToken, DestinationId, DestinationStatus,
    EncryptionSetting, Language, OnboardingState, ProgressSink, Result, UserConfirmed,
};
use wl_domain::{Clock, IdSource};

use crate::{
    ArchiveCodec, AuditActor, BusinessStore, DatasetFiles, DatasetLocation, DestinationRecord,
    HeldLock, LockKind, NewDestination, PathPolicy, PlainArchive, ProfileCatalog, ProfileLock,
    Publisher, RunRecord, SettingsChange, schedule::Interval,
};

/// SHA-256 of no bytes: the digest of the probe that checks a recipient.
const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// The files a backup handles outside its database: its staging directory and
/// what it clears from destinations.
pub trait BackupWorkspace: Send + Sync {
    /// A new owner-only staging directory.
    fn create_staging(&self, id: wl_domain::RecordId) -> Result<PathBuf>;
    /// Deletes it and its plaintext; absent is success.
    fn remove_staging(&self, id: wl_domain::RecordId) -> Result<()>;
    /// Where the database snapshot goes, in a directory that now exists.
    fn database_target(&self, staging: &Path) -> Result<PathBuf>;
    /// Copies the managed files of `dataset`, and its fixture manifest when
    /// synthetic, into the staging tree.
    fn stage_files(&self, dataset: &DatasetLocation, staging: &Path, synthetic: bool)
    -> Result<()>;
    /// Writes the settings an archive carries for information.
    fn stage_settings(
        &self,
        staging: &Path,
        settings: &BackupSettingsView,
        language: Language,
    ) -> Result<()>;
    /// A new empty file in the staging directory.
    fn empty_file(&self, staging: &Path) -> Result<PathBuf>;
    /// Deletes the partial copy of `run` and nothing else; absent is success.
    fn remove_partial_copy(&self, destination: &Path, run: BackupRunId) -> Result<()>;
    /// Deletes the file `run` published at `destination` without recording it,
    /// only if it is proven to be that run's own; anything else, and absence,
    /// is success.
    fn remove_unrecorded_copy(&self, destination: &Path, run: &RunRecord) -> Result<()>;
    /// The path rules, given the destinations already chosen.
    fn path_policy(&self, destinations: &[PathBuf]) -> Result<Box<dyn PathPolicy>>;
}

/// The full backup taken before an operation that may replace data.
pub trait PreOperationArchive {
    /// `None` when no encryption choice or destination allows an archive. The
    /// caller holds the maintenance and the exclusive dataset lock.
    fn archive(
        &self,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<Option<BackupRunId>>;
}

pub struct BackupPorts<S> {
    pub files: Box<dyn DatasetFiles>,
    pub catalog: Box<dyn ProfileCatalog>,
    pub lock: Box<dyn ProfileLock>,
    pub store: S,
    pub codec: Box<dyn ArchiveCodec>,
    pub publisher: Box<dyn Publisher>,
    pub workspace: Box<dyn BackupWorkspace>,
}

pub struct BackupEnvironment {
    pub clock: Box<dyn Clock>,
    pub ids: Box<dyn IdSource>,
    pub actor: AuditActor,
    pub app_version: String,
}

pub struct BackupService<S> {
    pub(crate) ports: BackupPorts<S>,
    pub(crate) environment: BackupEnvironment,
}

/// A staging directory that is deleted however its use ends, unless kept.
pub(crate) struct Staging<'a> {
    workspace: &'a dyn BackupWorkspace,
    id: wl_domain::RecordId,
    pub(crate) directory: PathBuf,
    kept: bool,
}

impl<'a> Staging<'a> {
    pub(crate) fn create(
        workspace: &'a dyn BackupWorkspace,
        id: wl_domain::RecordId,
    ) -> Result<Self> {
        Ok(Self {
            workspace,
            id,
            directory: workspace.create_staging(id)?,
            kept: false,
        })
    }

    /// Leaves the directory to a later owner.
    pub(crate) fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Staging<'_> {
    fn drop(&mut self) {
        if !self.kept {
            // The next start deletes what is left.
            let _ = self.workspace.remove_staging(self.id);
        }
    }
}

impl<S: BusinessStore> BackupService<S> {
    pub fn new(ports: BackupPorts<S>, environment: BackupEnvironment) -> Self {
        Self { ports, environment }
    }

    pub(crate) fn staging(&self, id: wl_domain::RecordId) -> Result<Staging<'_>> {
        Staging::create(self.ports.workspace.as_ref(), id)
    }

    fn lock_maintenance(&self) -> Result<HeldLock> {
        self.ports.lock.acquire(LockKind::MaintenanceExclusive)
    }

    fn destination_paths(&self) -> Result<Vec<PathBuf>> {
        let destinations = self.ports.catalog.destinations()?;
        Ok(destinations.into_iter().map(|chosen| chosen.path).collect())
    }

    /// Applies one settings change. The caller holds the maintenance lock.
    fn change(&self, change: SettingsChange, expected: i64) -> Result<BackupSettingsView> {
        self.ports.catalog.update_settings(change, expected)?;
        self.complete_onboarding()?;
        self.ports.catalog.settings()
    }

    /// Setup is complete once there is an encryption choice and a destination.
    fn complete_onboarding(&self) -> Result<()> {
        let settings = self.ports.catalog.settings()?;
        let complete = settings.encryption != EncryptionSetting::Unset
            && !self.ports.catalog.destinations()?.is_empty();
        if complete && settings.onboarding != OnboardingState::Configured {
            self.ports.catalog.update_settings(
                SettingsChange::Onboarding(OnboardingState::Configured),
                settings.revision,
            )?;
        }
        Ok(())
    }

    /// Only a recipient the codec can encrypt to is stored, so it is tried on
    /// an empty file first.
    fn check_recipient(&self, recipient: &str) -> Result<()> {
        let staging = self.staging(self.environment.ids.next_id())?;
        let probe = PlainArchive {
            path: self.ports.workspace.empty_file(&staging.directory)?,
            bytes: 0,
            sha256: EMPTY_SHA256.to_owned(),
            created_at: self.environment.clock.now(),
        };
        self.ports.codec.seal(&probe, &[recipient.to_owned()])?;
        Ok(())
    }

    fn register_destination(&self, request: AddDestination) -> Result<DestinationRecord> {
        let label = request.label.trim();
        if label.is_empty() {
            return Err(BackendError::InvalidValue);
        }
        let paths = self.destination_paths()?;
        let path = self
            .ports
            .workspace
            .path_policy(&paths)?
            .check_destination(&request.path)
            .map_err(BackendError::DestinationRejected)?;
        self.ports.catalog.add_destination(NewDestination {
            id: DestinationId(self.environment.ids.next_id()),
            label: label.to_owned(),
            path,
            kind: request.kind,
            added_at: self.environment.clock.now(),
        })
    }
}

impl<S: BusinessStore> BackupAdmin for BackupService<S> {
    fn backup_overview(&self) -> Result<BackupOverview> {
        self.overview()
    }

    fn add_destination(&self, request: AddDestination) -> Result<DestinationStatus> {
        let _held = self.lock_maintenance()?;
        let record = self.register_destination(request)?;
        self.complete_onboarding()?;
        self.destination_status(&record)
    }

    fn remove_destination(&self, id: DestinationId, expected_revision: i64) -> Result<()> {
        let _held = self.lock_maintenance()?;
        let now = self.environment.clock.now();
        self.ports
            .catalog
            .remove_destination(id, expected_revision, now)
    }

    /// A stale revision is refused before any file is written.
    fn generate_identity(
        &self,
        save_to: PathBuf,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        let _held = self.lock_maintenance()?;
        if self.ports.catalog.settings()?.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        let destinations = self.destination_paths()?;
        let location = self
            .ports
            .workspace
            .path_policy(&destinations)?
            .check_identity_location(&save_to, &destinations)
            .map_err(BackendError::IdentityLocationRejected)?;
        let recipient = self.ports.codec.generate_identity(&location)?;
        self.change(SettingsChange::Recipient(recipient), expected_revision)
    }

    fn set_recipient(
        &self,
        recipient: String,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        let _held = self.lock_maintenance()?;
        let recipient = recipient.trim().to_owned();
        self.check_recipient(&recipient)?;
        self.change(SettingsChange::Recipient(recipient), expected_revision)
    }

    fn set_plaintext(
        &self,
        _acknowledged: UserConfirmed,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        let _held = self.lock_maintenance()?;
        let acknowledged_at = self.environment.clock.now();
        self.change(
            SettingsChange::Plaintext { acknowledged_at },
            expected_revision,
        )
    }

    fn set_schedule(
        &self,
        interval_hours: u16,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        Interval::from_hours(interval_hours)?;
        let _held = self.lock_maintenance()?;
        self.change(
            SettingsChange::IntervalHours(interval_hours),
            expected_revision,
        )
    }

    /// A completed setup cannot be deferred: that would hide its warnings.
    fn defer_onboarding(&self) -> Result<BackupSettingsView> {
        let _held = self.lock_maintenance()?;
        let settings = self.ports.catalog.settings()?;
        if settings.onboarding == OnboardingState::Configured {
            return Ok(settings);
        }
        self.ports.catalog.update_settings(
            SettingsChange::Onboarding(OnboardingState::Deferred),
            settings.revision,
        )
    }

    fn run_backup(
        &self,
        trigger: BackupTrigger,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<BackupRunReport> {
        self.run(trigger, progress, cancel)
    }
}
