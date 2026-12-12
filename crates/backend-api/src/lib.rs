mod admin;
mod backup;
mod error;
mod fixtures;
mod restore;

pub use admin::{
    AccessProblem, BackupRunId, CancelToken, CopyAsideReport, DamageReason, DatasetAdmin,
    DatasetState, DatasetStatus, DestinationId, Language, OperationStage, PreOperationBackup,
    PreferenceAdmin, ProgressSink, ProtectionInfo, UpgradeReport, UserConfirmed,
};
pub use backup::{
    AddDestination, BackupAdmin, BackupHealth, BackupOverview, BackupRunReport, BackupSettingsView,
    BackupTrigger, CopyFailure, CopyStatus, DestinationKind, DestinationStatus, EncryptionSetting,
    OnboardingState, RemoteStatus, RetentionPolicy, RunOutcome,
};
pub use error::{ArchiveRejection, BackendError, PathRejection};
pub use fixtures::{
    BenchmarkOperation, BenchmarkReport, BuildInfo, DatasetInfo, FixtureAdmin, FixtureReport,
    OracleFailure, OracleReport,
};
pub use restore::{ActivationReport, RestoreAdmin, StageRestore, StagedRestore, StagedRestoreId};
pub use wl_domain::{
    AccessMode, DemoRecord, ExternalInterface, FixtureSize, PolicyRecord, RecordCounts, RecordId,
};

pub type Result<T> = std::result::Result<T, BackendError>;

/// Client-visible contract, independent of SQLite and process location.
/// Caller identity is never a request parameter.
///
/// A revision is opaque: clients echo back the value they last read and never
/// derive one. It combines the dataset's activation epoch with the stored
/// counter as `(epoch << 32) | stored`, with `stored < 2^32` and
/// `epoch < 2^20`, so it stays below 2^53 for JSON clients. The epoch is 0 for
/// created and adopted datasets and grows by one on every restore activation:
/// a revision read before a restore is `REVISION_CONFLICT` afterwards.
pub trait Backend: Send + Sync {
    fn read_demo(&self) -> Result<DemoRecord>;
    fn increment_demo(&self, expected_revision: i64) -> Result<DemoRecord>;
}

/// Administration is not part of the external Backend contract.
///
/// Policy changes are optimistic: `expected_revision` must be the revision last
/// observed through [`PolicyAdmin::policy`]. A stale revision yields
/// `REVISION_CONFLICT` instead of a silent write, so a mode that changed away
/// and back again (ABA) cannot be overwritten by a stale caller.
pub trait PolicyAdmin {
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord>;
    fn set_policy(
        &self,
        interface: ExternalInterface,
        mode: AccessMode,
        expected_revision: i64,
        confirmed_increase: bool,
    ) -> Result<PolicyRecord>;
}
