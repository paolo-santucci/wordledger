//! The catalog messages of the failures the GUI can show.

use wl_backend_api::{ArchiveRejection, BackendError, PathRejection};

use crate::i18n::Catalog;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Backend(BackendError),
    /// The worker thread that owns the backend could not be started or reached.
    BackendUnavailable,
}

impl From<BackendError> for Failure {
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

impl Failure {
    pub fn message(self, texts: &'static Catalog) -> &'static str {
        texts.tr(match self {
            Self::Backend(error) => backend_context(error),
            Self::BackendUnavailable => "failure.backend_unavailable",
        })
    }

    /// Why a chosen path or an archive was refused (canon V85, V70).
    pub fn detail(self, texts: &'static Catalog) -> Option<&'static str> {
        use BackendError as E;
        let context = match self {
            Self::Backend(E::DestinationRejected(reason) | E::IdentityLocationRejected(reason)) => {
                path_context(reason)
            }
            Self::Backend(E::ArchiveRejected(reason)) => archive_context(reason),
            _ => return None,
        };
        Some(texts.tr(context))
    }
}

fn archive_context(reason: ArchiveRejection) -> &'static str {
    use ArchiveRejection as A;
    match reason {
        A::NotAnArchive => "archive.not_an_archive",
        A::DecryptionFailed => "archive.decryption_failed",
        A::IdentityUnreadable => "archive.identity_unreadable",
        A::Truncated => "archive.truncated",
        A::ManifestMissing => "archive.manifest_missing",
        A::ManifestInvalid => "archive.manifest_invalid",
        A::UnsupportedFormatVersion => "archive.unsupported_format_version",
        A::HashMismatch => "archive.hash_mismatch",
        A::UnsafePath => "archive.unsafe_path",
        A::DuplicateEntry => "archive.duplicate_entry",
        A::LinkEntry => "archive.link_entry",
        A::Oversize => "archive.oversize",
        A::UnlistedEntry => "archive.unlisted_entry",
        A::MissingEntry => "archive.missing_entry",
        A::SchemaTooNew => "archive.schema_too_new",
        A::IntegrityFailed => "archive.integrity_failed",
        A::ReconciliationMismatch => "archive.reconciliation_mismatch",
        A::ForeignDataset => "archive.foreign_dataset",
        A::ForbiddenContent => "archive.forbidden_content",
    }
}

fn path_context(reason: PathRejection) -> &'static str {
    use PathRejection as P;
    match reason {
        P::NotAbsolute => "path.not_absolute",
        P::NotADirectory => "path.not_a_directory",
        P::Missing => "path.missing",
        P::NotWritable => "path.not_writable",
        P::InsideProfile => "path.inside_profile",
        P::ContainsProfile => "path.contains_profile",
        P::InsideDestination => "path.inside_destination",
        P::AlreadyExists => "path.already_exists",
        P::Duplicate => "path.duplicate",
    }
}

/// The catalog context of each backend failure.
fn backend_context(error: BackendError) -> &'static str {
    use BackendError as E;
    match error {
        E::AccessDenied => "failure.access_denied",
        E::Conflict => "failure.conflict",
        E::InvalidValue => "failure.invalid_value",
        E::Storage => "failure.storage",
        E::Busy => "failure.busy",
        E::DatasetNotInitialized => "failure.dataset_not_initialized",
        E::SchemaUpgradeRequired => "failure.schema_upgrade_required",
        E::SchemaTooNew => "failure.schema_too_new",
        E::SchemaChecksumMismatch => "failure.schema_checksum_mismatch",
        E::DatasetForeign => "failure.dataset_foreign",
        E::DatasetDamaged => "failure.dataset_damaged",
        E::PermissionDenied => "failure.permission_denied",
        E::DiskFull => "failure.disk_full",
        E::NeedsReview => "failure.needs_review",
        E::ArithmeticOverflow => "failure.arithmetic_overflow",
        E::UnknownCurrency => "failure.unknown_currency",
        E::CurrencyMismatch => "failure.currency_mismatch",
        E::ConfirmationRequired => "failure.confirmation_required",
        E::PreOperationBackupFailed => "failure.pre_operation_backup_failed",
        E::SyntheticRequired => "failure.synthetic_required",
        E::DatasetNotEmpty => "failure.dataset_not_empty",
        E::ArchiveRejected(_) => "failure.archive_rejected",
        E::DestinationRejected(_) => "failure.destination_rejected",
        E::IdentityLocationRejected(_) => "failure.identity_location_rejected",
        E::RecipientInvalid => "failure.recipient_invalid",
        E::Cancelled => "failure.cancelled",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::catalog;
    use std::collections::HashSet;
    use wl_backend_api::Language;

    const EVERY_BACKEND_ERROR: [BackendError; 26] = [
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
        BackendError::DestinationRejected(PathRejection::Missing),
        BackendError::IdentityLocationRejected(PathRejection::Missing),
        BackendError::RecipientInvalid,
        BackendError::Cancelled,
    ];

    #[test]
    fn every_path_rejection_has_a_distinct_bilingual_reason() {
        let reasons = [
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
        let [italian, english] = [Language::It, Language::En].map(catalog);
        let reason = |rejection, texts| {
            Failure::from(BackendError::DestinationRejected(rejection))
                .detail(texts)
                .expect("a reason")
        };
        for texts in [italian, english] {
            let shown: HashSet<&str> = reasons.iter().map(|&r| reason(r, texts)).collect();
            assert_eq!(shown.len(), reasons.len());
        }
        for rejection in reasons {
            assert_ne!(reason(rejection, italian), reason(rejection, english));
        }
    }

    #[test]
    fn every_archive_rejection_has_a_distinct_bilingual_message() {
        use ArchiveRejection as A;
        let rejections = [
            A::NotAnArchive,
            A::DecryptionFailed,
            A::IdentityUnreadable,
            A::Truncated,
            A::ManifestMissing,
            A::ManifestInvalid,
            A::UnsupportedFormatVersion,
            A::HashMismatch,
            A::UnsafePath,
            A::DuplicateEntry,
            A::LinkEntry,
            A::Oversize,
            A::UnlistedEntry,
            A::MissingEntry,
            A::SchemaTooNew,
            A::IntegrityFailed,
            A::ReconciliationMismatch,
            A::ForeignDataset,
            A::ForbiddenContent,
        ];
        let [italian, english] = [Language::It, Language::En].map(catalog);
        let detail = |rejection, texts| {
            Failure::from(BackendError::ArchiveRejected(rejection))
                .detail(texts)
                .expect("a reason")
        };
        for texts in [italian, english] {
            let shown: HashSet<&str> = rejections.iter().map(|&r| detail(r, texts)).collect();
            assert_eq!(shown.len(), rejections.len());
            assert!(shown.iter().all(|text| !text.starts_with("archive.")));
        }
        for rejection in rejections {
            assert_ne!(detail(rejection, italian), detail(rejection, english));
        }
    }

    #[test]
    fn every_failure_has_a_distinct_bilingual_message() {
        let failures: Vec<Failure> = EVERY_BACKEND_ERROR
            .into_iter()
            .map(Failure::from)
            .chain([Failure::BackendUnavailable])
            .collect();
        let [italian, english] = [Language::It, Language::En].map(catalog);
        for texts in [italian, english] {
            let messages: HashSet<&str> = failures.iter().map(|f| f.message(texts)).collect();
            assert_eq!(messages.len(), failures.len());
            assert!(messages.iter().all(|message| !message.is_empty()));
        }
        for failure in failures {
            assert_ne!(failure.message(italian), failure.message(english));
        }
    }
}
