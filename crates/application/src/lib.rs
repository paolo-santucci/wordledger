//! Use cases and the ports they need. No database or connection type crosses a
//! port, and paths come only from the profile layout; `wl-backend-local`
//! chooses the concrete implementations.

mod audit;
mod backup;
mod backup_overview;
mod backup_ports;
mod backup_run;
pub mod calendar;
pub mod catalog;
pub mod crm;
mod crm_ports;
pub mod dashboard;
mod dataset;
mod dataset_ports;
mod demo;
pub mod documents;
pub mod files;
pub mod finance;
pub mod health;
mod idempotency_ports;
pub mod knowledge;
mod migration_ports;
mod ports;
pub mod pricing;
mod pricing_ports;
pub mod projects;
pub mod proposals;
pub mod query;
mod quote_ports;
pub mod quotes;
mod reconcile;
mod reference_ports;
mod restore;
pub mod retention;
mod revision;
pub mod runner;
pub mod schedule;
pub mod search;
pub mod settings;
mod settings_ports;
pub mod templates;
pub mod time_tracking;
pub mod transfer;
pub mod views;
pub mod work;
mod work_ports;
pub mod work_rules;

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
pub use crm_ports::{
    ChannelOwner, CrmTx, StoredChannel, StoredClient, StoredContact, StoredHistoryEntry,
};
pub use dataset::{DatasetEnvironment, DatasetService, OLDEST_ARCHIVE_SCHEMA, refusal};
pub use dataset_ports::{
    Activation, ActiveDataset, DatasetFiles, DatasetLayout, DatasetLocation, DatasetOrigin,
    ExportReport, FixtureArtifacts, InspectDepth, MigrationOutcome, NewDatasetInfo, ProfileCatalog,
    ProtectionRecord, ReplacedDataset, ReplacedState, SnapshotInfo, StagedRestoreRecord,
    StagedRestoreState,
};
pub use demo::DemoService;
pub use finance::{
    BatchTx, CashKind, CashRef, CashTx, CreditIssueStamp, CreditTx, CreditVoidStamp, CsvRenderer,
    DifferencePosition, FinanceReportTx, InvoiceTx, IssueStamp, LedgerRef, LedgerTx,
    LegacyFinanceTx, LegacyOwner, LocalCalendar, NumberingTx, RateTx, StoredBatch, StoredBatchItem,
    StoredBatchRun, StoredCash, StoredCashReversal, StoredClientFacts, StoredComponent,
    StoredCounter, StoredCreditLine, StoredCreditNote, StoredCreditSplit, StoredDocument,
    StoredDocumentNumber, StoredFee, StoredInvoice, StoredInvoiceLine, StoredJobBilling,
    StoredLedger, StoredLedgerLeg, StoredLeg, StoredLegacyAllocation, StoredLegacyInvoice,
    StoredLegacyLine, StoredLegacyPayment, StoredNumberRef, StoredPosting, StoredRate,
    StoredRateSnapshot, StoredReversal, StoredSequence, StoredSettlement, StoredSettlementRow,
    StoredShareAdjustment, StoredVoid, VoidStamp,
};
pub use idempotency_ports::{IdempotencyTx, StoredIdempotency};
pub use migration_ports::{
    IdMapping, MigrationIdMap, MigrationPayloads, MigrationRunState, MigrationSignoffs,
    MigrationSkipLog, MigrationStaging, NewMigrationRun, OpaquePayload, StoredMigrationRun,
    StoredSignoff,
};
pub use ports::{
    AccessGate, BusinessStore, BusinessTx, CodeSeries, DocumentStoreTx, Fingerprinter, Grant,
    HeldLock, LockKind, ProfileLock, StoredDemo,
};
pub use pricing_ports::{
    PricingRef, PricingTx, StoredConversionSnapshot, StoredPrice, StoredPriceKey, StoredPricing,
    StoredService, StoredServiceGroup, StoredUnit, StoredUnitRatio, StoredUnitSnapshot,
};
pub use quote_ports::{QuoteTx, StoredConversion, StoredQuote, StoredQuoteItem};
pub use reconcile::{Expected, FixtureLoad, LoadOutcome, ReconcileService};
pub use reference_ports::{PartyRef, RatioRef, ReferenceTx, ServiceRef, SpecialStatusRef, UnitRef};
pub use restore::{RestorePorts, RestoreService, RestoreWorkspace, StagedReviews};
pub use settings_ports::{SettingsTx, StoredSettings};
pub use work_ports::{
    StatusOwner, StoredJob, StoredJobPricing, StoredMembershipChange, StoredProject,
    StoredSpecialStatus, WorkTx,
};
