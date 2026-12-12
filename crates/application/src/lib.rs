//! Use cases and the ports they need. No database or connection type crosses a
//! port, and paths come only from the profile layout; `wl-backend-local`
//! chooses the concrete implementations.

mod audit;
mod backup;
mod backup_overview;
mod backup_ports;
mod backup_run;
mod dataset;
mod dataset_ports;
mod demo;
pub mod health;
mod ports;
mod reconcile;
mod restore;
pub mod retention;
mod revision;
pub mod schedule;

pub use audit::{
    AuditAction, AuditActor, AuditCategory, AuditEntry, AuditOutcome, AuditSeq, AuditSubject,
};
pub use backup::{
    BackupEnvironment, BackupPorts, BackupService, BackupWorkspace, PreOperationArchive,
};
pub use backup_overview::{last_verified, recover_interrupted};
pub use backup_ports::{
    ArchiveCodec, ArchiveManifest, CopyId, CopyRecord, CopyState, DestinationRecord, ExtractLimits,
    MaintenanceEntry, ManifestEntry, NewDestination, PathPolicy, PlainArchive, Publisher,
    RunRecord, RunState, SealedArchive, SettingsChange,
};
pub use dataset::{DatasetEnvironment, DatasetService, OLDEST_ARCHIVE_SCHEMA, refusal};
pub use dataset_ports::{
    Activation, ActiveDataset, DatasetFiles, DatasetLayout, DatasetLocation, DatasetOrigin,
    ExportReport, FixtureArtifacts, InspectDepth, MigrationOutcome, NewDatasetInfo, ProfileCatalog,
    ProtectionRecord, ReplacedDataset, ReplacedState, SnapshotInfo, StagedRestoreRecord,
    StagedRestoreState,
};
pub use demo::DemoService;
pub use ports::{
    AccessGate, BusinessStore, BusinessTx, CodeSeries, Fingerprinter, Grant, HeldLock, LockKind,
    ProfileLock, StoredDemo,
};
pub use reconcile::{Expected, FixtureLoad, LoadOutcome, ReconcileService};
pub use restore::{RestorePorts, RestoreService, RestoreWorkspace, StagedReviews};
