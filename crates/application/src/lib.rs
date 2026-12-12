//! Use cases and the ports they need. No database or connection type crosses a
//! port, and paths come only from the profile layout; `wl-backend-local`
//! chooses the concrete implementations.

mod audit;
mod dataset;
mod dataset_ports;
mod demo;
mod ports;
mod reconcile;
mod revision;

pub use audit::{
    AuditAction, AuditActor, AuditCategory, AuditEntry, AuditOutcome, AuditSeq, AuditSubject,
};
pub use dataset::{DatasetEnvironment, DatasetService, refusal};
pub use dataset_ports::{
    Activation, ActiveDataset, DatasetFiles, DatasetLayout, DatasetLocation, DatasetOrigin,
    FixtureArtifacts, InspectDepth, MigrationOutcome, NewDatasetInfo, ProfileCatalog,
    ProtectionRecord, ReplacedDataset, ReplacedState, SnapshotInfo,
};
pub use demo::DemoService;
pub use ports::{
    AccessGate, BusinessStore, BusinessTx, CodeSeries, HeldLock, LockKind, ProfileLock, StoredDemo,
};
pub use reconcile::{Expected, FixtureLoad, LoadOutcome, ReconcileService};
