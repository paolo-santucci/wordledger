//! The closed, payload-free error set of the adapter contract.

use std::collections::HashSet;

use wl_backend_api::{ArchiveRejection, BackendError, CancelToken, Language, PathRejection};
use wl_domain::DomainError;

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

const EXPECTED_CODES: [&str; 26] = [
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
];

fn every_variant() -> impl Iterator<Item = BackendError> {
    EVERY_VARIANT.into_iter().chain([CANCELLED])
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
            "IDENTITY_LOCATION_REJECTED"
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
