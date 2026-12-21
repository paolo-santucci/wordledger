//! The closed error set of the adapter contract.
//!
//! Every variant is payload-free apart from a nested reason, which is itself a
//! plain code, or a content digest: no path, row value or secret can reach an
//! adapter through an error. `Display` is the stable code; adapters localize.

use thiserror::Error;
use wl_domain::DomainError;
use wl_domain::finance::{ComponentProblem, FinanceError};

use crate::{FieldId, Incompatibility};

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

/// The SHA-256 that names a stored blob. A digest of content, so it discloses
/// no path or value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlobHash([u8; 32]);

impl BlobHash {
    /// `None` unless `text` is 64 lowercase hex digits.
    pub fn from_hex(text: &str) -> Option<Self> {
        let lower_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if text.len() != 64 || !text.bytes().all(lower_hex) {
            return None;
        }
        let mut digest = [0; 32];
        for (index, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[2 * index..2 * index + 2], 16).ok()?;
        }
        Some(Self(digest))
    }

    pub fn to_hex(self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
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

/// Which facts the issuer identity lacks (FR-19).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IssuerGaps {
    pub legal_name: bool,
    pub address: bool,
}

impl IssuerGaps {
    fn code(self) -> Option<&'static str> {
        match (self.legal_name, self.address) {
            (true, true) => Some("LEGAL_NAME_AND_ADDRESS"),
            (true, false) => Some("LEGAL_NAME"),
            (false, true) => Some("ADDRESS"),
            (false, false) => None,
        }
    }
}

impl Incompatibility {
    fn code(self) -> &'static str {
        match self {
            Self::DocumentType => "TYPE",
            Self::SchemaMajor => "SCHEMA_MAJOR",
            Self::Language => "LANGUAGE",
        }
    }
}

/// What a template tried that the worker refuses (FR-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderDenial {
    Plugin,
    Package,
    Path,
}

impl RenderDenial {
    fn code(self) -> &'static str {
        match self {
            Self::Plugin => "PLUGIN",
            Self::Package => "PACKAGE",
            Self::Path => "PATH",
        }
    }
}

/// The compilation limit that was exceeded (FR-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderLimitKind {
    Pages,
    Output,
    Memory,
    Time,
}

impl RenderLimitKind {
    fn code(self) -> &'static str {
        match self {
            Self::Pages => "PAGES",
            Self::Output => "OUTPUT",
            Self::Memory => "MEMORY",
            Self::Time => "TIME",
        }
    }
}

/// Why no independent PDF/A validation could be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidatorProblem {
    NotConfigured,
    NotRunnable,
    TimedOut,
}

impl ValidatorProblem {
    fn code(self) -> &'static str {
        match self {
            Self::NotConfigured => "NOT_CONFIGURED",
            Self::NotRunnable => "NOT_RUNNABLE",
            Self::TimedOut => "TIMED_OUT",
        }
    }
}

/// Why a managed path is refused (FR-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsafePathReason {
    Reserved,
    Character,
    Trailing,
    Length,
    Traversal,
}

impl UnsafePathReason {
    fn code(self) -> &'static str {
        match self {
            Self::Reserved => "RESERVED",
            Self::Character => "CHARACTER",
            Self::Trailing => "TRAILING",
            Self::Length => "LENGTH",
            Self::Traversal => "TRAVERSAL",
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
    /// A date range that runs backwards or is longer than the list allows.
    DateRange,
}

impl RequestProblem {
    fn code(self) -> &'static str {
        match self {
            Self::PageSize => "PAGE_SIZE",
            Self::Cursor => "CURSOR",
            Self::IdempotencyKey => "IDEMPOTENCY_KEY",
            Self::PlanToken => "PLAN_TOKEN",
            Self::Confirmation => "CONFIRMATION",
            Self::DateRange => "DATE_RANGE",
        }
    }
}

/// Why a saved-view definition or name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewProblem {
    UnsupportedVersion,
    /// Empty after trimming, or over 80 characters.
    Name,
    TooLarge,
    TooManyColumns,
    NoVisibleColumn,
    DuplicateColumn,
    UnknownColumn,
    ColumnWidth,
    UnknownSortKey,
    UnknownFilter,
}

impl ViewProblem {
    fn code(self) -> &'static str {
        match self {
            Self::UnsupportedVersion => "UNSUPPORTED_VERSION",
            Self::Name => "NAME",
            Self::TooLarge => "TOO_LARGE",
            Self::TooManyColumns => "TOO_MANY_COLUMNS",
            Self::NoVisibleColumn => "NO_VISIBLE_COLUMN",
            Self::DuplicateColumn => "DUPLICATE_COLUMN",
            Self::UnknownColumn => "UNKNOWN_COLUMN",
            Self::ColumnWidth => "COLUMN_WIDTH",
            Self::UnknownSortKey => "UNKNOWN_SORT_KEY",
            Self::UnknownFilter => "UNKNOWN_FILTER",
        }
    }
}

/// Why an import mapping is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingProblem {
    /// The mapping names a column the file does not have.
    UnknownColumn,
    /// The mapping names a target the scenario does not have.
    UnknownTarget,
    /// Two columns are mapped to one target.
    DuplicateTarget,
}

impl MappingProblem {
    fn code(self) -> &'static str {
        match self {
            Self::UnknownColumn => "UNKNOWN_COLUMN",
            Self::UnknownTarget => "UNKNOWN_TARGET",
            Self::DuplicateTarget => "DUPLICATE_TARGET",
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
    /// The stored bytes of a blob are missing or differ from its name.
    BlobIntegrity(BlobHash),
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
    // Documents and templates.
    IssuerIncomplete(IssuerGaps),
    DocumentLanguageRequired,
    TemplateDefaultMissing,
    TemplateIncompatible(Incompatibility),
    /// A write to a published version.
    TemplateImmutable,
    /// A write to a built-in version.
    TemplateBuiltin,
    TemplateInvalid,
    DraftConflict,
    ImportTooLarge,
    ImportUnsafeEntry,
    RenderFailed,
    RenderDenied(RenderDenial),
    RenderLimit(RenderLimitKind),
    /// The independent PDF/A validation did not pass.
    PdfValidationFailed,
    ValidationUnavailable(ValidatorProblem),
    FactsMissing,
    NumberRace,
    OriginalExists,
    // Managed files.
    PathUnsafe(UnsafePathReason),
    PathLinkEscape,
    PathCaseCollision,
    PathTooLong,
    PathOutsideRoot,
    BusinessRootNotSet,
    BusinessRootUnavailable,
    FileProtected,
    FileMissing,
    PermanentDeleteNotConfirmed,
    FsOperationPending,
    StdoutIsTerminal,
    // Lists and saved views.
    /// The cursor was issued for another operation or another query.
    CursorMismatch,
    /// Another view of the same module and kind has the same folded name.
    ViewNameTaken,
    ViewDefinitionInvalid(ViewProblem),
    /// Empty after normalisation, over 256 characters or over 16 terms.
    SearchQueryInvalid,
    // Search, time tracking and the calendar.
    /// The search index is missing or behind; the owner must rebuild it.
    SearchIndexRebuilding,
    /// A timer is already running, paused or waiting for recovery.
    TimerActive,
    /// Pause, resume or stop with no session that allows it.
    TimerNotActive,
    /// The session waits for the owner's recovery choice.
    TimerRecoveryRequired,
    /// Time is applied to a job whose unit is not hours or minutes.
    UnitNotTime,
    // Knowledgebase and structured import.
    /// The article file changed on disk since the last save: nothing was
    /// overwritten, and the owner chooses which version stays.
    KbExternalEdit,
    /// A sibling article has the same folded title.
    KbTitleTaken,
    /// The file is not UTF-8, UTF-16LE with a byte order mark, or the
    /// declared CP1252.
    ImportEncodingUnsupported,
    /// The mapping names an unknown column or target, or maps one target twice.
    ImportMappingInvalid(MappingProblem),
    // TO3000 migration.
    /// A source file's hash differs from the inventory's: nothing was staged.
    MigrationSourceChanged,
    /// A signoff presents a report hash that is not the latest reconciliation.
    MigrationReportStale,
    /// Activation without an accepted signoff.
    MigrationSignoffRequired,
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
            Self::BlobIntegrity(_) => "BLOB_INTEGRITY",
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
            Self::IssuerIncomplete(_) => "ISSUER_INCOMPLETE",
            Self::DocumentLanguageRequired => "DOCUMENT_LANGUAGE_REQUIRED",
            Self::TemplateDefaultMissing => "TEMPLATE_DEFAULT_MISSING",
            Self::TemplateIncompatible(_) => "TEMPLATE_INCOMPATIBLE",
            Self::TemplateImmutable => "TEMPLATE_IMMUTABLE",
            Self::TemplateBuiltin => "TEMPLATE_BUILTIN",
            Self::TemplateInvalid => "TEMPLATE_INVALID",
            Self::DraftConflict => "DRAFT_CONFLICT",
            Self::ImportTooLarge => "IMPORT_TOO_LARGE",
            Self::ImportUnsafeEntry => "IMPORT_UNSAFE_ENTRY",
            Self::RenderFailed => "RENDER_FAILED",
            Self::RenderDenied(_) => "RENDER_DENIED",
            Self::RenderLimit(_) => "RENDER_LIMIT",
            // Told apart from a refused field by its reason.
            Self::PdfValidationFailed => "VALIDATION_FAILED",
            Self::ValidationUnavailable(_) => "VALIDATION_UNAVAILABLE",
            Self::FactsMissing => "FACTS_MISSING",
            Self::NumberRace => "NUMBER_RACE",
            Self::OriginalExists => "ORIGINAL_EXISTS",
            Self::PathUnsafe(_) => "PATH_UNSAFE",
            Self::PathLinkEscape => "PATH_LINK_ESCAPE",
            Self::PathCaseCollision => "PATH_CASE_COLLISION",
            Self::PathTooLong => "PATH_TOO_LONG",
            Self::PathOutsideRoot => "PATH_OUTSIDE_ROOT",
            Self::BusinessRootNotSet => "BUSINESS_ROOT_NOT_SET",
            Self::BusinessRootUnavailable => "BUSINESS_ROOT_UNAVAILABLE",
            Self::FileProtected => "FILE_PROTECTED",
            Self::FileMissing => "FILE_MISSING",
            Self::PermanentDeleteNotConfirmed => "PERMANENT_DELETE_NOT_CONFIRMED",
            Self::FsOperationPending => "FS_OPERATION_PENDING",
            Self::StdoutIsTerminal => "STDOUT_IS_TERMINAL",
            Self::CursorMismatch => "CURSOR_MISMATCH",
            Self::ViewNameTaken => "VIEW_NAME_TAKEN",
            Self::ViewDefinitionInvalid(_) => "VIEW_DEFINITION_INVALID",
            Self::SearchQueryInvalid => "SEARCH_QUERY_INVALID",
            Self::SearchIndexRebuilding => "SEARCH_INDEX_REBUILDING",
            Self::TimerActive => "TIMER_ACTIVE",
            Self::TimerNotActive => "TIMER_NOT_ACTIVE",
            Self::TimerRecoveryRequired => "TIMER_RECOVERY_REQUIRED",
            Self::UnitNotTime => "UNIT_NOT_TIME",
            Self::KbExternalEdit => "KB_EXTERNAL_EDIT",
            Self::KbTitleTaken => "KB_TITLE_TAKEN",
            Self::ImportEncodingUnsupported => "IMPORT_ENCODING_UNSUPPORTED",
            Self::ImportMappingInvalid(_) => "IMPORT_MAPPING_INVALID",
            Self::MigrationSourceChanged => "MIGRATION_SOURCE_CHANGED",
            Self::MigrationReportStale => "MIGRATION_REPORT_STALE",
            Self::MigrationSignoffRequired => "MIGRATION_SIGNOFF_REQUIRED",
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
            Self::IssuerIncomplete(gaps) => gaps.code(),
            Self::TemplateIncompatible(why) => Some(why.code()),
            Self::RenderDenied(denial) => Some(denial.code()),
            Self::RenderLimit(limit) => Some(limit.code()),
            Self::PdfValidationFailed => Some("PDF_A"),
            Self::ValidationUnavailable(problem) => Some(problem.code()),
            Self::PathUnsafe(reason) => Some(reason.code()),
            Self::ViewDefinitionInvalid(problem) => Some(problem.code()),
            Self::ImportMappingInvalid(problem) => Some(problem.code()),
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
