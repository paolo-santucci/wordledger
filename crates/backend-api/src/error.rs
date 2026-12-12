//! The closed error set of the adapter contract.
//!
//! Every variant is payload-free apart from a nested reason, which is itself a
//! plain code: no path, row value or secret can reach an adapter through an
//! error. `Display` is the stable code; adapters localize.

use thiserror::Error;
use wl_domain::DomainError;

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
        }
    }

    /// Stable identifier of the nested reason, for the variants that have one.
    pub fn reason_code(&self) -> Option<&'static str> {
        match self {
            Self::ArchiveRejected(reason) => Some(reason.code()),
            Self::DestinationRejected(reason) | Self::IdentityLocationRejected(reason) => {
                Some(reason.code())
            }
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
