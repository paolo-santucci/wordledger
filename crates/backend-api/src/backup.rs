//! Contracts and views for backups. Like dataset administration, they are
//! implemented only by the owner-facing compositions.

use std::path::PathBuf;

use serde::Serialize;
use wl_domain::UtcTimestamp;

use crate::{
    BackupRunId, CancelToken, DestinationId, FileEntryId, ProgressSink, Result, UserConfirmed,
};

/// Every change takes the `revision` last read, of the settings or of the
/// destination; a stale one is `REVISION_CONFLICT`.
pub trait BackupAdmin {
    fn backup_overview(&self) -> Result<BackupOverview>;
    fn add_destination(&self, request: AddDestination) -> Result<DestinationStatus>;
    fn remove_destination(&self, id: DestinationId, expected_revision: i64) -> Result<()>;
    /// Writes a new identity file at `save_to` and encrypts to its recipient.
    fn generate_identity(
        &self,
        save_to: PathBuf,
        expected_revision: i64,
    ) -> Result<BackupSettingsView>;
    fn set_recipient(
        &self,
        recipient: String,
        expected_revision: i64,
    ) -> Result<BackupSettingsView>;
    fn set_plaintext(
        &self,
        acknowledged: UserConfirmed,
        expected_revision: i64,
    ) -> Result<BackupSettingsView>;
    fn set_schedule(
        &self,
        interval_hours: u16,
        expected_revision: i64,
    ) -> Result<BackupSettingsView>;
    fn defer_onboarding(&self) -> Result<BackupSettingsView>;
    fn run_backup(
        &self,
        trigger: BackupTrigger,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<BackupRunReport>;
}

#[derive(Debug, Clone)]
pub struct AddDestination {
    pub label: String,
    pub path: PathBuf,
    pub kind: DestinationKind,
    /// The owner's statement that this is not the storage holding the profile.
    pub separate_storage: UserConfirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DestinationKind {
    Local,
    External,
    Synced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupSettingsView {
    pub encryption: EncryptionSetting,
    pub recipient: Option<String>,
    pub interval_hours: u16,
    pub retention: RetentionPolicy,
    pub onboarding: OnboardingState,
    pub revision: i64,
}

/// The settings of a profile that has chosen nothing yet.
impl Default for BackupSettingsView {
    fn default() -> Self {
        Self {
            encryption: EncryptionSetting::Unset,
            recipient: None,
            interval_hours: 24,
            retention: RetentionPolicy::default(),
            onboarding: OnboardingState::NotStarted,
            revision: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EncryptionSetting {
    Unset,
    Recipient,
    PlaintextAcknowledged,
}

/// How many daily, weekly and monthly copies each destination keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RetentionPolicy {
    pub daily: u16,
    pub weekly: u16,
    pub monthly: u16,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            daily: 14,
            weekly: 8,
            monthly: 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OnboardingState {
    NotStarted,
    Deferred,
    Configured,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupOverview {
    pub settings: BackupSettingsView,
    pub destinations: Vec<DestinationStatus>,
    pub health: BackupHealth,
    pub last_run: Option<BackupRunReport>,
    pub last_verified_at: Option<UtcTimestamp>,
    pub next_due_at: Option<UtcTimestamp>,
    pub overdue: bool,
    pub missed_runs: u32,
}

/// The overall state is the first that applies, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BackupHealth {
    /// No encryption choice or no destination, and onboarding not deferred.
    NotConfigured,
    Deferred,
    /// The latest finished run failed, wholly or in part.
    Failing,
    /// A destination has no locally verified copy.
    NeverVerified,
    /// A destination's newest locally verified copy is 48 hours old or more.
    Stale,
    Healthy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DestinationStatus {
    pub id: DestinationId,
    pub label: String,
    pub path_display: String,
    pub kind: DestinationKind,
    pub copy: CopyStatus,
    pub remote: RemoteStatus,
    pub last_verified_at: Option<UtcTimestamp>,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CopyStatus {
    Pending,
    /// Written and read back with the expected hash. Neither a tested restore
    /// nor a cloud upload.
    LocallyVerified,
    Failed(CopyFailure),
}

/// What is known about a copy beyond this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RemoteStatus {
    NotApplicable,
    /// Always so for a synced folder.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CopyFailure {
    DestinationMissing,
    PermissionDenied,
    DiskFull,
    VerificationMismatch,
    NameCollision,
    Interrupted,
    Io,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BackupTrigger {
    Manual,
    Scheduled,
    StartupOverdue,
    PreOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupRunReport {
    pub id: BackupRunId,
    pub trigger: BackupTrigger,
    pub started_at: UtcTimestamp,
    pub finished_at: UtcTimestamp,
    pub outcome: RunOutcome,
    pub copies: Vec<DestinationStatus>,
    /// Linked files selected for backup whose source is missing (OQ-33).
    pub linked_content_missing: Vec<FileEntryId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RunOutcome {
    Succeeded,
    Partial,
    Failed,
}
