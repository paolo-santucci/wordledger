//! The closed, payload-free error set of the adapter contract.

use std::collections::HashSet;

use wl_backend_api::{
    ArchiveRejection, BackendError, BlobHash, CancelToken, FieldError, FieldId, FieldReason,
    Language, PathRejection, RequestProblem, RuleViolation,
};
use wl_domain::DomainError;
use wl_domain::finance::{ComponentProblem, FinanceError};

/// Every payload-free variant plus one instance of each variant with a reason.
const EVERY_VARIANT: [BackendError; 25] = [
    BackendError::AccessDenied,
    BackendError::Conflict,
    BackendError::InvalidValue,
    BackendError::Storage,
    BackendError::Busy,
    BackendError::DatasetNotInitialized,
    BackendError::SchemaUpgradeRequired,
    BackendError::SchemaTooNew,
    BackendError::SchemaChecksumMismatch,
    BackendError::DatasetForeign,
    BackendError::DatasetDamaged,
    BackendError::PermissionDenied,
    BackendError::DiskFull,
    BackendError::NeedsReview,
    BackendError::ArithmeticOverflow,
    BackendError::UnknownCurrency,
    BackendError::CurrencyMismatch,
    BackendError::ConfirmationRequired,
    BackendError::PreOperationBackupFailed,
    BackendError::SyntheticRequired,
    BackendError::DatasetNotEmpty,
    BackendError::ArchiveRejected(ArchiveRejection::NotAnArchive),
    BackendError::DestinationRejected(PathRejection::NotAbsolute),
    BackendError::IdentityLocationRejected(PathRejection::NotAbsolute),
    BackendError::RecipientInvalid,
];
const CANCELLED: BackendError = BackendError::Cancelled;
const BUSINESS: [BackendError; 7] = [
    BackendError::NotFound,
    BackendError::InvalidRequest(RequestProblem::PageSize),
    BackendError::Validation(FieldError {
        field: FieldId::ClientName,
        reason: FieldReason::Required,
    }),
    BackendError::Rule(RuleViolation::ClientMismatch),
    BackendError::PlanStale,
    BackendError::IdempotencyMismatch,
    BackendError::Unsupported,
];

const EVERY_ARCHIVE_REASON: [ArchiveRejection; 19] = [
    ArchiveRejection::NotAnArchive,
    ArchiveRejection::DecryptionFailed,
    ArchiveRejection::IdentityUnreadable,
    ArchiveRejection::Truncated,
    ArchiveRejection::ManifestMissing,
    ArchiveRejection::ManifestInvalid,
    ArchiveRejection::UnsupportedFormatVersion,
    ArchiveRejection::HashMismatch,
    ArchiveRejection::UnsafePath,
    ArchiveRejection::DuplicateEntry,
    ArchiveRejection::LinkEntry,
    ArchiveRejection::Oversize,
    ArchiveRejection::UnlistedEntry,
    ArchiveRejection::MissingEntry,
    ArchiveRejection::SchemaTooNew,
    ArchiveRejection::IntegrityFailed,
    ArchiveRejection::ReconciliationMismatch,
    ArchiveRejection::ForeignDataset,
    ArchiveRejection::ForbiddenContent,
];
const EVERY_PATH_REASON: [PathRejection; 9] = [
    PathRejection::NotAbsolute,
    PathRejection::NotADirectory,
    PathRejection::Missing,
    PathRejection::NotWritable,
    PathRejection::InsideProfile,
    PathRejection::ContainsProfile,
    PathRejection::InsideDestination,
    PathRejection::AlreadyExists,
    PathRejection::Duplicate,
];

const EXPECTED_CODES: [&str; 34] = [
    "ACCESS_DENIED",
    "REVISION_CONFLICT",
    "INVALID_VALUE",
    "STORAGE_UNAVAILABLE",
    "MAINTENANCE_BUSY",
    "DATASET_NOT_INITIALIZED",
    "SCHEMA_UPGRADE_REQUIRED",
    "SCHEMA_TOO_NEW",
    "SCHEMA_CHECKSUM_MISMATCH",
    "DATASET_FOREIGN",
    "DATASET_DAMAGED",
    "PERMISSION_DENIED",
    "DISK_FULL",
    "NEEDS_REVIEW_READ_ONLY",
    "ARITHMETIC_OVERFLOW",
    "UNKNOWN_CURRENCY",
    "CURRENCY_MISMATCH",
    "CONFIRMATION_REQUIRED",
    "PRE_OPERATION_BACKUP_FAILED",
    "SYNTHETIC_DATASET_REQUIRED",
    "DATASET_NOT_EMPTY",
    "ARCHIVE_REJECTED",
    "DESTINATION_REJECTED",
    "IDENTITY_LOCATION_REJECTED",
    "RECIPIENT_INVALID",
    "OPERATION_CANCELLED",
    "NOT_FOUND",
    "INVALID_REQUEST",
    "VALIDATION_FAILED",
    "RULE_VIOLATION",
    "PLAN_STALE",
    "IDEMPOTENCY_KEY_REUSED",
    "UNSUPPORTED_FEATURE",
    "BLOB_INTEGRITY",
];

fn every_variant() -> impl Iterator<Item = BackendError> {
    let blob = BlobHash::from_hex(&"0f".repeat(32)).unwrap();
    assert_eq!(blob.to_hex(), "0f".repeat(32));
    (EVERY_VARIANT.into_iter().chain([CANCELLED]).chain(BUSINESS))
        .chain([BackendError::BlobIntegrity(blob)])
}

fn assert_copy<T: Copy + Send + Sync + 'static>() {}

#[test]
fn every_variant_displays_exactly_its_stable_code() {
    assert_copy::<BackendError>();
    let codes: Vec<&str> = every_variant().map(|error| error.code()).collect();
    assert_eq!(codes, EXPECTED_CODES);
    for error in every_variant() {
        assert_eq!(error.to_string(), error.code());
    }
}

#[test]
fn codes_are_unique() {
    let codes: HashSet<&str> = every_variant().map(BackendError::code).collect();
    assert_eq!(codes.len(), EXPECTED_CODES.len());
}

#[test]
fn only_variants_with_a_nested_reason_report_one() {
    let with_reason: Vec<&str> = every_variant()
        .filter(|error| error.reason_code().is_some())
        .map(BackendError::code)
        .collect();
    assert_eq!(
        with_reason,
        [
            "ARCHIVE_REJECTED",
            "DESTINATION_REJECTED",
            "IDENTITY_LOCATION_REJECTED",
            "INVALID_REQUEST",
            "VALIDATION_FAILED",
            "RULE_VIOLATION"
        ]
    );
}

#[test]
fn reason_codes_are_distinct_stable_identifiers() {
    let archive = EVERY_ARCHIVE_REASON.map(BackendError::ArchiveRejected);
    let path = EVERY_PATH_REASON.map(BackendError::DestinationRejected);
    for errors in [&archive[..], &path[..]] {
        let reasons: HashSet<&str> = errors.iter().filter_map(|e| e.reason_code()).collect();
        assert_eq!(reasons.len(), errors.len());
        assert!(
            reasons
                .iter()
                .all(|reason| reason.bytes().all(|b| b.is_ascii_uppercase() || b == b'_'))
        );
    }
    assert_eq!(
        BackendError::IdentityLocationRejected(PathRejection::InsideDestination).reason_code(),
        Some("INSIDE_DESTINATION")
    );
}

#[test]
fn business_reasons_and_fields_are_exact_codes() {
    use BackendError as E;
    use FieldReason as F;
    use RequestProblem as P;
    use RuleViolation as R;
    let validation = |reason| {
        E::Validation(FieldError {
            field: FieldId::JobDeadlineAt,
            reason,
        })
    };
    let fields = [
        (F::Required, "REQUIRED"),
        (F::TooLong, "TOO_LONG"),
        (F::Malformed, "MALFORMED"),
        (F::OutOfRange, "OUT_OF_RANGE"),
        (F::ExcessScale, "EXCESS_SCALE"),
        (F::DateOrder, "DATE_ORDER"),
        (F::Duplicate, "DUPLICATE"),
        (F::UnknownCode, "UNKNOWN_CODE"),
    ];
    for (reason, code) in fields {
        let error = validation(reason);
        assert_eq!(error.reason_code(), Some(code));
        assert_eq!(error.field_code(), Some("job.deadline_at"));
        assert_eq!(error.to_string(), "VALIDATION_FAILED");
    }
    for (problem, code) in [
        (P::PageSize, "PAGE_SIZE"),
        (P::Cursor, "CURSOR"),
        (P::IdempotencyKey, "IDEMPOTENCY_KEY"),
        (P::PlanToken, "PLAN_TOKEN"),
        (P::Confirmation, "CONFIRMATION"),
    ] {
        let error = E::InvalidRequest(problem);
        assert_eq!(
            (error.reason_code(), error.field_code()),
            (Some(code), None)
        );
    }
    for (violation, code) in [
        (R::ArchivedReference, "ARCHIVED_REFERENCE"),
        (R::ProspectNotAllowed, "PROSPECT_NOT_ALLOWED"),
        (R::NotAProspect, "NOT_A_PROSPECT"),
        (R::ClientMismatch, "CLIENT_MISMATCH"),
        (R::ModeForbidsProject, "MODE_FORBIDS_PROJECT"),
        (R::ModeForbidsProjectJob, "MODE_FORBIDS_PROJECT_JOB"),
        (R::ModeRequiresProject, "MODE_REQUIRES_PROJECT"),
        (R::ModeForbidsDetach, "MODE_FORBIDS_DETACH"),
        (R::QuoteNotEditable, "QUOTE_NOT_EDITABLE"),
        (R::QuoteNotAccepted, "QUOTE_NOT_ACCEPTED"),
        (R::QuoteAlreadyConverted, "QUOTE_ALREADY_CONVERTED"),
        (R::QuoteEmpty, "QUOTE_EMPTY"),
        (R::NoPrice, "NO_PRICE"),
        (R::UnitMismatch, "UNIT_MISMATCH"),
        (R::DuplicateActivePrice, "DUPLICATE_ACTIVE_PRICE"),
        (R::DuplicateActiveRatio, "DUPLICATE_ACTIVE_RATIO"),
        (R::DuplicateName, "DUPLICATE_NAME"),
        (R::PrimaryChannelRequired, "PRIMARY_CHANNEL_REQUIRED"),
        (R::HierarchyCycle, "HIERARCHY_CYCLE"),
        (R::InvalidTransition, "INVALID_TRANSITION"),
        (R::RecordCancelled, "RECORD_CANCELLED"),
        (
            R::FinancialRestatementRequired,
            "FINANCIAL_RESTATEMENT_REQUIRED",
        ),
    ] {
        let error = E::Rule(violation);
        assert_eq!(
            (error.reason_code(), error.field_code()),
            (Some(code), None)
        );
    }
    for error in [
        E::NotFound,
        E::PlanStale,
        E::IdempotencyMismatch,
        E::Unsupported,
    ] {
        assert_eq!((error.reason_code(), error.field_code()), (None, None));
    }
}

#[test]
fn domain_failures_map_to_their_public_codes() {
    use DomainError as D;
    for (domain, expected) in [
        (D::UnknownCurrency, BackendError::UnknownCurrency),
        (D::CurrencyMismatch, BackendError::CurrencyMismatch),
        (D::Overflow, BackendError::ArithmeticOverflow),
        (D::InvalidDecimal, BackendError::InvalidValue),
        (D::ExcessScale, BackendError::InvalidValue),
        (D::InvalidShare, BackendError::InvalidValue),
        (D::NonPositiveRate, BackendError::InvalidValue),
        (D::NeedsReview, BackendError::NeedsReview),
        (D::InvalidValue, BackendError::InvalidValue),
    ] {
        assert_eq!(BackendError::from(domain), expected, "{domain:?}");
    }
}

#[test]
fn cancellation_is_shared_between_clones_and_language_defaults_to_italian() {
    let token = CancelToken::default();
    let observer = token.clone();
    assert!(!observer.is_cancelled());
    token.cancel();
    assert!(observer.is_cancelled());
    assert_eq!(Language::default(), Language::It);
}

const FINANCE_RULES: [(RuleViolation, &str); 46] = {
    use RuleViolation as R;
    [
        (R::JobNotCompleted, "JOB_NOT_COMPLETED"),
        (R::JobAlreadyBilled, "JOB_ALREADY_BILLED"),
        (R::JobBilled, "JOB_BILLED"),
        (R::JobLegacyBilled, "JOB_LEGACY_BILLED"),
        (R::JobHasNoAmount, "JOB_HAS_NO_AMOUNT"),
        (R::NotADraft, "NOT_A_DRAFT"),
        (R::DraftEmpty, "DRAFT_EMPTY"),
        (R::TotalNotPositive, "TOTAL_NOT_POSITIVE"),
        (R::NegativeNet, "NEGATIVE_NET"),
        (R::NegativeTaxBasis, "NEGATIVE_TAX_BASIS"),
        (R::DueBeforeIssue, "DUE_BEFORE_ISSUE"),
        (R::RateRequired, "RATE_REQUIRED"),
        (R::RateNotAllowed, "RATE_NOT_ALLOWED"),
        (R::DocumentNotIssued, "DOCUMENT_NOT_ISSUED"),
        (R::DocumentVoid, "DOCUMENT_VOID"),
        (R::VoidBlocked, "VOID_BLOCKED"),
        (R::NotVoided, "NOT_VOIDED"),
        (R::LegacyReadOnly, "LEGACY_READ_ONLY"),
        (R::CreditExceedsInvoice, "CREDIT_EXCEEDS_INVOICE"),
        (R::CreditExceedsRefundable, "CREDIT_EXCEEDS_REFUNDABLE"),
        (R::CreditLineExceeded, "CREDIT_LINE_EXCEEDED"),
        (R::CreditVoidOrder, "CREDIT_VOID_ORDER"),
        (R::CreditNothingLeft, "CREDIT_NOTHING_LEFT"),
        (R::NumberCollision, "NUMBER_COLLISION"),
        (R::SequenceOverlap, "SEQUENCE_OVERLAP"),
        (R::SequenceFormat, "SEQUENCE_FORMAT"),
        (R::NextValueUsed, "NEXT_VALUE_USED"),
        (R::NumberingNotConfigured, "NUMBERING_NOT_CONFIGURED"),
        (R::BaseCurrencyLocked, "BASE_CURRENCY_LOCKED"),
        (R::OverAllocatedDocument, "OVER_ALLOCATED_DOCUMENT"),
        (R::OverAllocatedCash, "OVER_ALLOCATED_CASH"),
        (R::AllocationBeforePosting, "ALLOCATION_BEFORE_POSTING"),
        (R::AmountsRequired, "AMOUNTS_REQUIRED"),
        (R::SameCurrencyAmountsDiffer, "SAME_CURRENCY_AMOUNTS_DIFFER"),
        (R::AlreadyReversed, "ALREADY_REVERSED"),
        (R::ReversalBeforePosting, "REVERSAL_BEFORE_POSTING"),
        (R::ActiveAllocations, "ACTIVE_ALLOCATIONS"),
        (R::CreditDependsOnPayment, "CREDIT_DEPENDS_ON_PAYMENT"),
        (R::RefundExceedsCredit, "REFUND_EXCEEDS_CREDIT"),
        (R::NetOnlyNotAllowed, "NET_ONLY_NOT_ALLOWED"),
        (R::BatchTooLarge, "BATCH_TOO_LARGE"),
        (R::BatchEmpty, "BATCH_EMPTY"),
        // M3 codes that M4 operations reuse (OQ-52).
        (R::ClientMismatch, "CLIENT_MISMATCH"),
        (R::RecordCancelled, "RECORD_CANCELLED"),
        (R::DuplicateName, "DUPLICATE_NAME"),
        (R::InvalidTransition, "INVALID_TRANSITION"),
    ]
};

#[test]
fn finance_rules_are_rule_violations_with_exact_codes() {
    for (violation, code) in FINANCE_RULES {
        let error = BackendError::Rule(violation);
        assert_eq!(error.to_string(), "RULE_VIOLATION");
        assert_eq!(error.reason_code(), Some(code));
    }
}

#[test]
fn amount_reasons_are_exact_codes() {
    for (reason, code) in [
        (FieldReason::Negative, "NEGATIVE"),
        (FieldReason::NotPositive, "NOT_POSITIVE"),
        (FieldReason::PercentNotAllowed, "PERCENT_NOT_ALLOWED"),
    ] {
        let error = BackendError::Validation(FieldError {
            field: FieldId::InvoiceComponents,
            reason,
        });
        assert_eq!(error.reason_code(), Some(code));
        assert_eq!(error.field_code(), Some("invoice.components"));
    }
}

#[test]
fn finance_failures_map_to_their_public_codes() {
    use FinanceError as F;
    use RuleViolation as R;
    let component = |problem| F::Component {
        position: 3,
        problem,
    };
    let refused = |reason| {
        BackendError::Validation(FieldError {
            field: FieldId::InvoiceComponents,
            reason,
        })
    };
    for (finance, expected) in [
        (
            F::Domain(DomainError::Overflow),
            BackendError::ArithmeticOverflow,
        ),
        (F::Negative, BackendError::InvalidValue),
        (F::OutOfRange, BackendError::InvalidValue),
        (
            component(ComponentProblem::PercentNotAllowed),
            refused(FieldReason::PercentNotAllowed),
        ),
        (
            component(ComponentProblem::FixedNotAllowed),
            refused(FieldReason::Malformed),
        ),
        (
            component(ComponentProblem::ComputedOnly),
            refused(FieldReason::Malformed),
        ),
        (
            component(ComponentProblem::Negative),
            refused(FieldReason::Negative),
        ),
    ] {
        assert_eq!(BackendError::from(finance), expected, "{finance:?}");
    }
    for (finance, rule) in [
        (F::NegativeNet, R::NegativeNet),
        (F::NegativeTaxBasis, R::NegativeTaxBasis),
        (F::TotalNotPositive, R::TotalNotPositive),
        (F::DraftEmpty, R::DraftEmpty),
        (F::CreditExceedsInvoice, R::CreditExceedsInvoice),
        (F::CreditLineExceeded, R::CreditLineExceeded),
        (F::CreditNothingLeft, R::CreditNothingLeft),
        (F::CreditExceedsRefundable, R::CreditExceedsRefundable),
        (F::OverAllocatedDocument, R::OverAllocatedDocument),
        (F::OverAllocatedCash, R::OverAllocatedCash),
        (F::AlreadyReversed, R::AlreadyReversed),
        (F::AmountsRequired, R::AmountsRequired),
        (F::SameCurrencyAmountsDiffer, R::SameCurrencyAmountsDiffer),
        (F::RateRequired, R::RateRequired),
        (F::RateNotAllowed, R::RateNotAllowed),
        (F::SequenceFormat, R::SequenceFormat),
    ] {
        assert_eq!(
            BackendError::from(finance),
            BackendError::Rule(rule),
            "{finance:?}"
        );
    }
}
