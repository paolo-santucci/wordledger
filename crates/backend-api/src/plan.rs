//! Confirmation plans and idempotency keys.

use serde::{Deserialize, Serialize};
use wl_domain::RecordId;

use crate::{
    BackendError, CashPreview, CashReversalPreview, CreditIssuePreview, InvoiceBatchPreview,
    IssuePreview, OperationId, PaymentBatchPreview, RatePreview, RecordRef, RequestProblem, Result,
    SettlementPreview, UserConfirmed, VoidPreview,
};

const MAX_KEY_BYTES: usize = 64;
const TOKEN_DIGITS: usize = 64;

/// Makes a repeated create or conversion return the first result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdempotencyKey(pub String);

impl IdempotencyKey {
    /// 1 to 64 ASCII letters, digits, `_` or `-`.
    pub fn validate(&self) -> Result<()> {
        let safe = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-');
        if (1..=MAX_KEY_BYTES).contains(&self.0.len()) && self.0.bytes().all(safe) {
            Ok(())
        } else {
            Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
        }
    }
}

/// Binds a confirmation to the plan that was shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanToken(pub String);

impl PlanToken {
    /// 64 lowercase hex digits.
    pub fn validate(&self) -> Result<()> {
        let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if self.0.len() == TOKEN_DIGITS && self.0.bytes().all(hex) {
            Ok(())
        } else {
            Err(BackendError::InvalidRequest(RequestProblem::PlanToken))
        }
    }
}

/// How an operation that needs confirmation is to run.
#[derive(Debug, Clone)]
pub enum Execution {
    /// Refused with `CONFIRMATION_REQUIRED`.
    Unconfirmed,
    /// Returns the plan and writes nothing.
    DryRun,
    /// Applies the change if the plan is still the one shown.
    Confirm(PlanToken),
    /// The owner confirmed in the graphical interface; refused from outside.
    Owner(UserConfirmed),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome<T> {
    Planned(Plan),
    Applied(T),
}

/// The exact figures a confirmation of a financial operation is bound to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FinancialPreview {
    InvoiceIssue(Box<IssuePreview>),
    InvoiceVoid(VoidPreview),
    CreditIssue(Box<CreditIssuePreview>),
    CreditVoid(VoidPreview),
    /// A recorded payment or refund with its allocations.
    Cash(Box<CashPreview>),
    /// An allocation, adjustment or reversal.
    Settlement(SettlementPreview),
    CashReversal(CashReversalPreview),
    Rate(RatePreview),
    InvoiceBatch(InvoiceBatchPreview),
    PaymentBatch(PaymentBatchPreview),
}

/// The legal number a document would get. It is shown and never reserved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProvisionalNumber {
    pub document: RecordRef,
    pub number: String,
}

/// What a confirmed operation would change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub operation: OperationId,
    pub affected: Vec<PlannedRecord>,
    pub consequences: Vec<Consequence>,
    /// The typed figures of a financial operation, bound into the token.
    pub financial: Option<Box<FinancialPreview>>,
    /// The legal numbers the documents would get. Not bound into the token.
    pub provisional: Vec<ProvisionalNumber>,
    pub token: PlanToken,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedRecord {
    pub kind: RecordKind,
    pub id: RecordId,
    pub code: Option<String>,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Consequence {
    pub code: ConsequenceCode,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsequenceCode {
    RecordArchived,
    RecordUnarchived,
    RecordCancelled,
    RecordCreated,
    ValueChanged,
    /// Open items keep their snapshots unchanged.
    OpenItemsReferencing,
    NumberAllocated,
    DocumentIssued,
    DocumentVoided,
    JobsReserved,
    JobsReleased,
    BalanceChanged,
    SharesAdjusted,
    DraftsCreated,
    MovementRecorded,
    MovementReversed,
    RateSuperseded,
    DocumentRendered,
    FilesCopied,
    FilesMoved,
    FilesLinked,
    FoldersRenamed,
    FilesTrashed,
    FilesDeletedPermanently,
    ProposalPrepared,
    ProposalExecuted,
    /// A time entry was added to a job's quantity.
    TimeApplied,
    /// A migrated dataset was staged beside the active one.
    DatasetStaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Client,
    Contact,
    HistoryEntry,
    ServiceGroup,
    Service,
    Unit,
    UnitRatio,
    Price,
    SpecialStatus,
    Project,
    Job,
    Quote,
    QuoteItem,
    Invoice,
    CreditNote,
    Payment,
    Refund,
    Settlement,
    ExchangeRate,
    NumberingSequence,
    Batch,
    LegacyInvoice,
    LegacyPayment,
    Rendition,
    Template,
    TemplateVersion,
    FileEntry,
    Issuer,
    FsOperation,
    LegacySource,
    Proposal,
    TimeSession,
    TimeEntry,
    Reminder,
    Article,
    ImportRun,
    MigrationRun,
}

impl RecordKind {
    /// Stable identifier, also the audit subject kind.
    pub fn code(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Contact => "contact",
            Self::HistoryEntry => "history_entry",
            Self::ServiceGroup => "service_group",
            Self::Service => "service",
            Self::Unit => "unit",
            Self::UnitRatio => "unit_ratio",
            Self::Price => "price",
            Self::SpecialStatus => "special_status",
            Self::Project => "project",
            Self::Job => "job",
            Self::Quote => "quote",
            Self::QuoteItem => "quote_item",
            Self::Invoice => "invoice",
            Self::CreditNote => "credit_note",
            Self::Payment => "payment",
            Self::Refund => "refund",
            Self::Settlement => "settlement",
            Self::ExchangeRate => "exchange_rate",
            Self::NumberingSequence => "numbering_sequence",
            Self::Batch => "batch",
            Self::LegacyInvoice => "legacy_invoice",
            Self::LegacyPayment => "legacy_payment",
            Self::Rendition => "rendition",
            Self::Template => "template",
            Self::TemplateVersion => "template_version",
            Self::FileEntry => "file_entry",
            Self::Issuer => "issuer",
            Self::FsOperation => "fs_operation",
            Self::LegacySource => "legacy_source",
            Self::Proposal => "proposal",
            Self::TimeSession => "time_session",
            Self::TimeEntry => "time_entry",
            Self::Reminder => "reminder",
            Self::Article => "article",
            Self::ImportRun => "import_run",
            Self::MigrationRun => "migration_run",
        }
    }
}
