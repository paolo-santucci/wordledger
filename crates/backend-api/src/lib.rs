mod admin;
mod backup;
mod calendar;
pub mod contract;
mod crm;
mod dashboard;
mod documents;
mod error;
mod files;
mod finance;
mod fixtures;
mod knowledge;
mod migration;
#[cfg(feature = "mock")]
pub mod mock;
mod plan;
mod pricing;
mod proposals;
mod query;
mod quotes;
pub mod registry;
mod restore;
mod search;
pub mod snapshot;
mod templates;
mod time;
mod transfer;
mod values;
mod views;
mod work;

pub use admin::{
    AccessProblem, BackupRunId, CancelToken, CopyAsideReport, DamageReason, DatasetAdmin,
    DatasetState, DatasetStatus, DestinationId, FormatRegion, Language, OperationStage,
    PreOperationBackup, PreferenceAdmin, ProgressSink, ProtectionInfo, ThemeMode, UpgradeReport,
    UserConfirmed,
};
pub use backup::{
    AddDestination, BackupAdmin, BackupHealth, BackupOverview, BackupRunReport, BackupSettingsView,
    BackupTrigger, CopyFailure, CopyStatus, DestinationKind, DestinationStatus, EncryptionSetting,
    OnboardingState, RemoteStatus, RetentionPolicy, RunOutcome,
};
pub use calendar::*;
pub use crm::{
    ClientPatch, ClientRow, ClientView, ContactPatch, ContactView, CrmBackend, HistoryEntryView,
    HistoryPatch, Locale, MinimumFee, NewClient, NewContact, NewHistoryEntry,
};
pub use dashboard::*;
pub use documents::*;
pub use error::{
    ArchiveRejection, BackendError, BlobHash, FieldError, FieldReason, IssuerGaps, MappingProblem,
    PathRejection, RenderDenial, RenderLimitKind, RequestProblem, RuleViolation, UnsafePathReason,
    ValidatorProblem, ViewProblem,
};
pub use files::*;
pub use fixtures::{
    BenchmarkOperation, BenchmarkReport, BuildInfo, DatasetInfo, FixtureAdmin, FixtureReport,
    OracleFailure, OracleReport,
};
pub use knowledge::*;
pub use migration::*;
pub use plan::{
    Consequence, ConsequenceCode, Execution, FinancialPreview, IdempotencyKey, Outcome, Plan,
    PlanToken, PlannedRecord, ProvisionalNumber, RecordKind,
};
pub use pricing::{
    CopyPrices, ItemPreview, ItemPricing, NewPrice, NewService, NewServiceGroup, NewUnit,
    NewUnitRatio, PriceKey, PricePatch, PriceResolution, PriceView, PricingBackend, PricingView,
    RateChoice, ResolutionSource, ServiceGroupPatch, ServiceGroupView, ServicePatch, ServiceView,
    UnitConversion, UnitConversionView, UnitPatch, UnitRatioPatch, UnitRatioView, UnitSnapshot,
    UnitView,
};
pub use proposals::*;
pub use query::{
    ArchivedFilter, CashQuery, CatalogQuery, ClientQuery, ContactQuery, CreditNoteQuery, Cursor,
    CursorV2, DEFAULT_PAGE_SIZE, DateRange, Direction, HistoryQuery, InvoiceDateField,
    InvoiceQuery, InvoiceSortKey, JobDateField, JobQuery, JobSortKey, ListQuery, MAX_PAGE_SIZE,
    MembershipFilter, Page, PageRequest, PriceQuery, PriceScope, ProjectQuery, QueryHash,
    QuoteQuery, RateQuery, SearchText, ServiceQuery, SortSpec,
};
pub use quotes::{
    ConversionKind, ConversionTarget, ConversionView, NewQuote, OpenQuoteStatus, QuoteBackend,
    QuoteDecision, QuoteItemInput, QuoteItemView, QuotePatch, QuoteRow, QuoteView,
};
pub use registry::{
    CapabilityClass, Exposure, FieldId, Fields, OperationId, OperationSpec, RevisionRule,
};
pub use restore::{ActivationReport, RestoreAdmin, StageRestore, StagedRestore, StagedRestoreId};
pub use search::*;
/// Bound of the payloads the application fingerprints.
pub use serde::Serialize;
/// Bound of what the application reads back from frozen JSON.
pub use serde::de::DeserializeOwned;
pub use snapshot::VariableReference;
pub use templates::*;
pub use time::*;
pub use transfer::*;
pub use values::{
    Amount, Availability, BatchId, ChannelInput, ClientId, Coded, ContactId, CreditNoteId,
    ExchangeRateId, FileEntryId, FsOperationId, HistoryEntryId, IncidentId, InvoiceId,
    InvoiceLineId, JobId, LegacyInvoiceId, LegacyPaymentId, LegacySourceId, NumberingId, Patch,
    PaymentId, PriceId, ProjectId, QuoteId, QuoteItemId, RateInput, RateSnapshotView, RecordRef,
    RefundId, RenditionId, ServiceGroupId, ServiceId, SettlementId, SpecialStatusId, TemplateId,
    TemplateVersionId, UnavailableReason, UnitId, UnitRatioId, input,
};
pub use views::*;
pub use wl_domain::finance::codes::{
    BatchItemStatus, BatchKind, ComponentKind as ComponentKindView,
    CreditScopeKind as CreditScopeView, DifferenceKind, DocumentKind, DocumentStatus, LegRole,
    RateDirection, RateSource, ResetPeriod, SettlementKind as SettlementKindView,
};
pub use wl_domain::{
    AccessMode, CivilDate, CivilDateTime, DemoRecord, ExternalInterface, FixtureSize, HistoryKind,
    InvoicePeriod, MinimumFeeScope, PartyKind, PolicyRecord, PriceSource, PricingMode, QuoteStatus,
    RecordCounts, RecordId, UnitKind, UtcTimestamp, WorkStatus, WorkflowMode,
};
pub use work::{
    AppliesTo, BusinessSettingsAdmin, JobOrigin, JobPatch, JobRow, JobView, Membership, NewJob,
    NewProject, NewSpecialStatus, ProjectPatch, ProjectRow, ProjectView, SpecialStatusPatch,
    SpecialStatusView, StatusColour, WorkBackend, WorkflowView,
};

pub use finance::*;

/// Version of the typed contract in this crate.
pub const CONTRACT_VERSION: u32 = 4;

pub type Result<T> = std::result::Result<T, BackendError>;

/// The [`Fields`] of a request: the required ones, then those that are present.
fn reported(required: &[FieldId], optional: &[(bool, FieldId)]) -> Vec<FieldId> {
    let present = optional
        .iter()
        .filter(|(present, _)| *present)
        .map(|(_, field)| *field);
    required.iter().copied().chain(present).collect()
}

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

/// The whole external contract: what an adapter is composed with.
pub trait BusinessBackend:
    Backend
    + CrmBackend
    + PricingBackend
    + WorkBackend
    + QuoteBackend
    + FinanceBackend
    + ProposalBackend
    + SearchBackend
    + TimeBackend
    + KnowledgeBackend
    + CalendarBackend
    + DashboardBackend
    + TransferBackend
    + MigrationBackend
{
}

impl<T> BusinessBackend for T where
    T: Backend
        + CrmBackend
        + PricingBackend
        + WorkBackend
        + QuoteBackend
        + FinanceBackend
        + ProposalBackend
        + SearchBackend
        + TimeBackend
        + KnowledgeBackend
        + CalendarBackend
        + DashboardBackend
        + TransferBackend
        + MigrationBackend
{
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
