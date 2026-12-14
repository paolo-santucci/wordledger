//! The closed error set of the adapter contract.
//!
//! Every variant is payload-free apart from a nested reason, which is itself a
//! plain code: no path, row value or secret can reach an adapter through an
//! error. `Display` is the stable code; adapters localize.

use thiserror::Error;
use wl_domain::DomainError;
use wl_domain::finance::{ComponentProblem, FinanceError};

use crate::FieldId;

/// Why an archive failed restore verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveRejection {
    NotAnArchive,
    DecryptionFailed,
    IdentityUnreadable,
    Truncated,
    ManifestMissing,
    ManifestInvalid,
    UnsupportedFormatVersion,
    HashMismatch,
    UnsafePath,
    DuplicateEntry,
    LinkEntry,
    Oversize,
    UnlistedEntry,
    MissingEntry,
    SchemaTooNew,
    IntegrityFailed,
    ReconciliationMismatch,
    ForeignDataset,
    ForbiddenContent,
}

impl ArchiveRejection {
    fn code(self) -> &'static str {
        match self {
            Self::NotAnArchive => "NOT_AN_ARCHIVE",
            Self::DecryptionFailed => "DECRYPTION_FAILED",
            Self::IdentityUnreadable => "IDENTITY_UNREADABLE",
            Self::Truncated => "TRUNCATED",
            Self::ManifestMissing => "MANIFEST_MISSING",
            Self::ManifestInvalid => "MANIFEST_INVALID",
            Self::UnsupportedFormatVersion => "UNSUPPORTED_FORMAT_VERSION",
            Self::HashMismatch => "HASH_MISMATCH",
            Self::UnsafePath => "UNSAFE_PATH",
            Self::DuplicateEntry => "DUPLICATE_ENTRY",
            Self::LinkEntry => "LINK_ENTRY",
            Self::Oversize => "OVERSIZE",
            Self::UnlistedEntry => "UNLISTED_ENTRY",
            Self::MissingEntry => "MISSING_ENTRY",
            Self::SchemaTooNew => "SCHEMA_TOO_NEW",
            Self::IntegrityFailed => "INTEGRITY_FAILED",
            Self::ReconciliationMismatch => "RECONCILIATION_MISMATCH",
            Self::ForeignDataset => "FOREIGN_DATASET",
            Self::ForbiddenContent => "FORBIDDEN_CONTENT",
        }
    }
}

/// Why a user-chosen path was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRejection {
    NotAbsolute,
    NotADirectory,
    Missing,
    NotWritable,
    InsideProfile,
    ContainsProfile,
    InsideDestination,
    AlreadyExists,
    Duplicate,
}

impl PathRejection {
    fn code(self) -> &'static str {
        match self {
            Self::NotAbsolute => "NOT_ABSOLUTE",
            Self::NotADirectory => "NOT_A_DIRECTORY",
            Self::Missing => "MISSING",
            Self::NotWritable => "NOT_WRITABLE",
            Self::InsideProfile => "INSIDE_PROFILE",
            Self::ContainsProfile => "CONTAINS_PROFILE",
            Self::InsideDestination => "INSIDE_DESTINATION",
            Self::AlreadyExists => "ALREADY_EXISTS",
            Self::Duplicate => "DUPLICATE",
        }
    }
}

/// The request field a validation failure is about, and why. The entered text
/// is never carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldError {
    pub field: FieldId,
    pub reason: FieldReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldReason {
    Required,
    TooLong,
    Malformed,
    OutOfRange,
    ExcessScale,
    DateOrder,
    Duplicate,
    UnknownCode,
    Negative,
    NotPositive,
    PercentNotAllowed,
}

impl FieldReason {
    fn code(self) -> &'static str {
        match self {
            Self::Required => "REQUIRED",
            Self::TooLong => "TOO_LONG",
            Self::Malformed => "MALFORMED",
            Self::OutOfRange => "OUT_OF_RANGE",
            Self::ExcessScale => "EXCESS_SCALE",
            Self::DateOrder => "DATE_ORDER",
            Self::Duplicate => "DUPLICATE",
            Self::UnknownCode => "UNKNOWN_CODE",
            Self::Negative => "NEGATIVE",
            Self::NotPositive => "NOT_POSITIVE",
            Self::PercentNotAllowed => "PERCENT_NOT_ALLOWED",
        }
    }
}

/// A part of a request that is wrong before any record is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestProblem {
    PageSize,
    Cursor,
    IdempotencyKey,
    PlanToken,
    Confirmation,
}

impl RequestProblem {
    fn code(self) -> &'static str {
        match self {
            Self::PageSize => "PAGE_SIZE",
            Self::Cursor => "CURSOR",
            Self::IdempotencyKey => "IDEMPOTENCY_KEY",
            Self::PlanToken => "PLAN_TOKEN",
            Self::Confirmation => "CONFIRMATION",
        }
    }
}

/// The business rule a request breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleViolation {
    ArchivedReference,
    ProspectNotAllowed,
    NotAProspect,
    ClientMismatch,
    ModeForbidsProject,
    ModeForbidsProjectJob,
    ModeRequiresProject,
    ModeForbidsDetach,
    QuoteNotEditable,
    QuoteNotAccepted,
    QuoteAlreadyConverted,
    QuoteEmpty,
    NoPrice,
    UnitMismatch,
    DuplicateActivePrice,
    DuplicateActiveRatio,
    DuplicateName,
    PrimaryChannelRequired,
    HierarchyCycle,
    InvalidTransition,
    RecordCancelled,
    FinancialRestatementRequired,
    // Eligibility and billing.
    JobNotCompleted,
    JobAlreadyBilled,
    JobBilled,
    JobLegacyBilled,
    JobHasNoAmount,
    // Documents.
    NotADraft,
    DraftEmpty,
    TotalNotPositive,
    NegativeNet,
    NegativeTaxBasis,
    DueBeforeIssue,
    RateRequired,
    RateNotAllowed,
    DocumentNotIssued,
    DocumentVoid,
    VoidBlocked,
    NotVoided,
    LegacyReadOnly,
    CreditExceedsInvoice,
    CreditExceedsRefundable,
    CreditLineExceeded,
    CreditVoidOrder,
    CreditNothingLeft,
    // Numbering and settings.
    NumberCollision,
    SequenceOverlap,
    SequenceFormat,
    NextValueUsed,
    NumberingNotConfigured,
    BaseCurrencyLocked,
    // Settlement.
    OverAllocatedDocument,
    OverAllocatedCash,
    AllocationBeforePosting,
    AmountsRequired,
    SameCurrencyAmountsDiffer,
    AlreadyReversed,
    ReversalBeforePosting,
    ActiveAllocations,
    CreditDependsOnPayment,
    RefundExceedsCredit,
    NetOnlyNotAllowed,
    // Batches.
    BatchTooLarge,
    BatchEmpty,
}

impl RuleViolation {
    fn code(self) -> &'static str {
        match self {
            Self::ArchivedReference => "ARCHIVED_REFERENCE",
            Self::ProspectNotAllowed => "PROSPECT_NOT_ALLOWED",
            Self::NotAProspect => "NOT_A_PROSPECT",
            Self::ClientMismatch => "CLIENT_MISMATCH",
            Self::ModeForbidsProject => "MODE_FORBIDS_PROJECT",
            Self::ModeForbidsProjectJob => "MODE_FORBIDS_PROJECT_JOB",
            Self::ModeRequiresProject => "MODE_REQUIRES_PROJECT",
            Self::ModeForbidsDetach => "MODE_FORBIDS_DETACH",
            Self::QuoteNotEditable => "QUOTE_NOT_EDITABLE",
            Self::QuoteNotAccepted => "QUOTE_NOT_ACCEPTED",
            Self::QuoteAlreadyConverted => "QUOTE_ALREADY_CONVERTED",
            Self::QuoteEmpty => "QUOTE_EMPTY",
            Self::NoPrice => "NO_PRICE",
            Self::UnitMismatch => "UNIT_MISMATCH",
            Self::DuplicateActivePrice => "DUPLICATE_ACTIVE_PRICE",
            Self::DuplicateActiveRatio => "DUPLICATE_ACTIVE_RATIO",
            Self::DuplicateName => "DUPLICATE_NAME",
            Self::PrimaryChannelRequired => "PRIMARY_CHANNEL_REQUIRED",
            Self::HierarchyCycle => "HIERARCHY_CYCLE",
            Self::InvalidTransition => "INVALID_TRANSITION",
            Self::RecordCancelled => "RECORD_CANCELLED",
            Self::FinancialRestatementRequired => "FINANCIAL_RESTATEMENT_REQUIRED",
            Self::JobNotCompleted => "JOB_NOT_COMPLETED",
            Self::JobAlreadyBilled => "JOB_ALREADY_BILLED",
            Self::JobBilled => "JOB_BILLED",
            Self::JobLegacyBilled => "JOB_LEGACY_BILLED",
            Self::JobHasNoAmount => "JOB_HAS_NO_AMOUNT",
            Self::NotADraft => "NOT_A_DRAFT",
            Self::DraftEmpty => "DRAFT_EMPTY",
            Self::TotalNotPositive => "TOTAL_NOT_POSITIVE",
            Self::NegativeNet => "NEGATIVE_NET",
            Self::NegativeTaxBasis => "NEGATIVE_TAX_BASIS",
            Self::DueBeforeIssue => "DUE_BEFORE_ISSUE",
            Self::RateRequired => "RATE_REQUIRED",
            Self::RateNotAllowed => "RATE_NOT_ALLOWED",
            Self::DocumentNotIssued => "DOCUMENT_NOT_ISSUED",
            Self::DocumentVoid => "DOCUMENT_VOID",
            Self::VoidBlocked => "VOID_BLOCKED",
            Self::NotVoided => "NOT_VOIDED",
            Self::LegacyReadOnly => "LEGACY_READ_ONLY",
            Self::CreditExceedsInvoice => "CREDIT_EXCEEDS_INVOICE",
            Self::CreditExceedsRefundable => "CREDIT_EXCEEDS_REFUNDABLE",
            Self::CreditLineExceeded => "CREDIT_LINE_EXCEEDED",
            Self::CreditVoidOrder => "CREDIT_VOID_ORDER",
            Self::CreditNothingLeft => "CREDIT_NOTHING_LEFT",
            Self::NumberCollision => "NUMBER_COLLISION",
            Self::SequenceOverlap => "SEQUENCE_OVERLAP",
            Self::SequenceFormat => "SEQUENCE_FORMAT",
            Self::NextValueUsed => "NEXT_VALUE_USED",
            Self::NumberingNotConfigured => "NUMBERING_NOT_CONFIGURED",
            Self::BaseCurrencyLocked => "BASE_CURRENCY_LOCKED",
            Self::OverAllocatedDocument => "OVER_ALLOCATED_DOCUMENT",
            Self::OverAllocatedCash => "OVER_ALLOCATED_CASH",
            Self::AllocationBeforePosting => "ALLOCATION_BEFORE_POSTING",
            Self::AmountsRequired => "AMOUNTS_REQUIRED",
            Self::SameCurrencyAmountsDiffer => "SAME_CURRENCY_AMOUNTS_DIFFER",
            Self::AlreadyReversed => "ALREADY_REVERSED",
            Self::ReversalBeforePosting => "REVERSAL_BEFORE_POSTING",
            Self::ActiveAllocations => "ACTIVE_ALLOCATIONS",
            Self::CreditDependsOnPayment => "CREDIT_DEPENDS_ON_PAYMENT",
            Self::RefundExceedsCredit => "REFUND_EXCEEDS_CREDIT",
            Self::NetOnlyNotAllowed => "NET_ONLY_NOT_ALLOWED",
            Self::BatchTooLarge => "BATCH_TOO_LARGE",
            Self::BatchEmpty => "BATCH_EMPTY",
        }
    }
}

/// Failure of a backend operation, as seen by every adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{}", self.code())]
pub enum BackendError {
    AccessDenied,
    /// Stale revision, including one read before a restore.
    Conflict,
    InvalidValue,
    /// Residual, unclassified I/O failure.
    Storage,
    /// Another interface holds the data; retry later. Never a revocation.
    Busy,
    DatasetNotInitialized,
    SchemaUpgradeRequired,
    SchemaTooNew,
    SchemaChecksumMismatch,
    DatasetForeign,
    DatasetDamaged,
    PermissionDenied,
    DiskFull,
    /// A write targets a stored value this version does not know.
    NeedsReview,
    ArithmeticOverflow,
    UnknownCurrency,
    CurrencyMismatch,
    ConfirmationRequired,
    PreOperationBackupFailed,
    SyntheticRequired,
    DatasetNotEmpty,
    ArchiveRejected(ArchiveRejection),
    DestinationRejected(PathRejection),
    IdentityLocationRejected(PathRejection),
    RecipientInvalid,
    /// Cancellation honoured before the commit boundary.
    Cancelled,
    /// No record has the requested identifier.
    NotFound,
    InvalidRequest(RequestProblem),
    Validation(FieldError),
    Rule(RuleViolation),
    /// The confirmed plan no longer matches the data.
    PlanStale,
    /// An idempotency key was reused with a different payload.
    IdempotencyMismatch,
    Unsupported,
}

impl BackendError {
    /// Stable identifier of the failure, shared by every interface.
    pub fn code(self) -> &'static str {
        match self {
            Self::AccessDenied => "ACCESS_DENIED",
            Self::Conflict => "REVISION_CONFLICT",
            Self::InvalidValue => "INVALID_VALUE",
            Self::Storage => "STORAGE_UNAVAILABLE",
            Self::Busy => "MAINTENANCE_BUSY",
            Self::DatasetNotInitialized => "DATASET_NOT_INITIALIZED",
            Self::SchemaUpgradeRequired => "SCHEMA_UPGRADE_REQUIRED",
            Self::SchemaTooNew => "SCHEMA_TOO_NEW",
            Self::SchemaChecksumMismatch => "SCHEMA_CHECKSUM_MISMATCH",
            Self::DatasetForeign => "DATASET_FOREIGN",
            Self::DatasetDamaged => "DATASET_DAMAGED",
            Self::PermissionDenied => "PERMISSION_DENIED",
            Self::DiskFull => "DISK_FULL",
            Self::NeedsReview => "NEEDS_REVIEW_READ_ONLY",
            Self::ArithmeticOverflow => "ARITHMETIC_OVERFLOW",
            Self::UnknownCurrency => "UNKNOWN_CURRENCY",
            Self::CurrencyMismatch => "CURRENCY_MISMATCH",
            Self::ConfirmationRequired => "CONFIRMATION_REQUIRED",
            Self::PreOperationBackupFailed => "PRE_OPERATION_BACKUP_FAILED",
            Self::SyntheticRequired => "SYNTHETIC_DATASET_REQUIRED",
            Self::DatasetNotEmpty => "DATASET_NOT_EMPTY",
            Self::ArchiveRejected(_) => "ARCHIVE_REJECTED",
            Self::DestinationRejected(_) => "DESTINATION_REJECTED",
            Self::IdentityLocationRejected(_) => "IDENTITY_LOCATION_REJECTED",
            Self::RecipientInvalid => "RECIPIENT_INVALID",
            Self::Cancelled => "OPERATION_CANCELLED",
            Self::NotFound => "NOT_FOUND",
            Self::InvalidRequest(_) => "INVALID_REQUEST",
            Self::Validation(_) => "VALIDATION_FAILED",
            Self::Rule(_) => "RULE_VIOLATION",
            Self::PlanStale => "PLAN_STALE",
            Self::IdempotencyMismatch => "IDEMPOTENCY_KEY_REUSED",
            Self::Unsupported => "UNSUPPORTED_FEATURE",
        }
    }

    /// Stable identifier of the nested reason, for the variants that have one.
    pub fn reason_code(&self) -> Option<&'static str> {
        match self {
            Self::ArchiveRejected(reason) => Some(reason.code()),
            Self::DestinationRejected(reason) | Self::IdentityLocationRejected(reason) => {
                Some(reason.code())
            }
            Self::InvalidRequest(problem) => Some(problem.code()),
            Self::Validation(failure) => Some(failure.reason.code()),
            Self::Rule(violation) => Some(violation.code()),
            _ => None,
        }
    }

    /// The request field of a validation failure.
    pub fn field_code(&self) -> Option<&'static str> {
        match self {
            Self::Validation(failure) => Some(failure.field.code()),
            _ => None,
        }
    }
}

impl From<DomainError> for BackendError {
    fn from(error: DomainError) -> Self {
        match error {
            DomainError::UnknownCurrency => Self::UnknownCurrency,
            DomainError::CurrencyMismatch => Self::CurrencyMismatch,
            DomainError::Overflow => Self::ArithmeticOverflow,
            DomainError::NeedsReview => Self::NeedsReview,
            DomainError::InvalidDecimal
            | DomainError::ExcessScale
            | DomainError::InvalidShare
            | DomainError::NonPositiveRate
            | DomainError::InvalidValue => Self::InvalidValue,
        }
    }
}

/// A refusal of the financial arithmetic. A value refused outside an entered
/// component names no field: the service that knows it validates first.
impl From<FinanceError> for BackendError {
    fn from(error: FinanceError) -> Self {
        use FinanceError as F;
        use RuleViolation as R;
        let rule = match error {
            F::Domain(error) => return error.into(),
            F::Negative | F::OutOfRange => return Self::InvalidValue,
            F::Component { problem, .. } => return refused_component(problem),
            F::NegativeNet => R::NegativeNet,
            F::NegativeTaxBasis => R::NegativeTaxBasis,
            F::TotalNotPositive => R::TotalNotPositive,
            F::DraftEmpty => R::DraftEmpty,
            F::CreditExceedsInvoice => R::CreditExceedsInvoice,
            F::CreditLineExceeded => R::CreditLineExceeded,
            F::CreditNothingLeft => R::CreditNothingLeft,
            F::CreditExceedsRefundable => R::CreditExceedsRefundable,
            F::OverAllocatedDocument => R::OverAllocatedDocument,
            F::OverAllocatedCash => R::OverAllocatedCash,
            F::AlreadyReversed => R::AlreadyReversed,
            F::AmountsRequired => R::AmountsRequired,
            F::SameCurrencyAmountsDiffer => R::SameCurrencyAmountsDiffer,
            F::RateRequired => R::RateRequired,
            F::RateNotAllowed => R::RateNotAllowed,
            F::SequenceFormat => R::SequenceFormat,
        };
        Self::Rule(rule)
    }
}

/// A fixed tax and an entered minimum fee are values of the wrong form.
fn refused_component(problem: ComponentProblem) -> BackendError {
    let reason = match problem {
        ComponentProblem::PercentNotAllowed => FieldReason::PercentNotAllowed,
        ComponentProblem::Negative => FieldReason::Negative,
        ComponentProblem::FixedNotAllowed | ComponentProblem::ComputedOnly => {
            FieldReason::Malformed
        }
    };
    BackendError::Validation(FieldError {
        field: FieldId::InvoiceComponents,
        reason,
    })
}
