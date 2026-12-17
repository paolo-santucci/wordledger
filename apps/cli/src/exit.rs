//! Failures of one invocation: the exit status and the stderr line of each.

use serde_json::Value;
use wl_backend_api::BackendError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Backend(BackendError),
    /// Arguments or an `--input` file that are not a request.
    Usage,
    /// The answer could not be written.
    Output,
}

impl From<BackendError> for Failure {
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

impl Failure {
    pub fn status(self) -> u8 {
        match self {
            Self::Backend(error) => backend_status(error),
            Self::Usage => 2,
            Self::Output => 1,
        }
    }

    /// The JSON line for stderr. It carries stable codes only, never what was
    /// entered.
    pub fn line(self) -> String {
        let (code, reason, field) = match self {
            Self::Backend(error) => (error.code(), error.reason_code(), error.field_code()),
            Self::Usage => ("INVALID_REQUEST", None, None),
            Self::Output => ("OUTPUT_FAILED", None, None),
        };
        format!(
            r#"{{"error":{{"code":"{code}","reason":{},"field":{}}},"exit":{}}}"#,
            Value::from(reason),
            Value::from(field),
            self.status()
        )
    }
}

/// Exit status of an export whose bundle omits a file it could not carry. The
/// same as a business rule that refuses (5): the bytes on stdout are whole
/// and valid, but they are not the complete document, and a script that
/// ignores the status would archive them as if they were.
pub const INCOMPLETE_BUNDLE_STATUS: u8 = 5;

/// CLI-04 exit status of each backend failure.
fn backend_status(error: BackendError) -> u8 {
    use BackendError as E;
    match error {
        E::PermissionDenied
        | E::DiskFull
        | E::Cancelled
        | E::DatasetNotInitialized
        | E::RenderFailed => 1,
        E::InvalidRequest(_) | E::StdoutIsTerminal => 2,
        E::AccessDenied => 3,
        E::NotFound | E::FileMissing => 4,
        E::InvalidValue
        | E::NeedsReview
        | E::ArithmeticOverflow
        | E::UnknownCurrency
        | E::CurrencyMismatch
        | E::SyntheticRequired
        | E::DatasetNotEmpty
        | E::DestinationRejected(_)
        | E::IdentityLocationRejected(_)
        | E::RecipientInvalid
        | E::Validation(_)
        | E::Rule(_)
        | E::IdempotencyMismatch
        | E::IssuerIncomplete(_)
        | E::DocumentLanguageRequired
        | E::TemplateDefaultMissing
        | E::TemplateIncompatible(_)
        | E::TemplateImmutable
        | E::TemplateBuiltin
        | E::TemplateInvalid
        | E::ImportTooLarge
        | E::ImportUnsafeEntry
        | E::RenderDenied(_)
        | E::RenderLimit(_)
        | E::PdfValidationFailed
        | E::ValidationUnavailable(_)
        | E::FactsMissing
        | E::OriginalExists
        | E::PathUnsafe(_)
        | E::PathLinkEscape
        | E::PathCaseCollision
        | E::PathTooLong
        | E::PathOutsideRoot
        | E::BusinessRootNotSet
        | E::BusinessRootUnavailable
        | E::FileProtected
        | E::CursorMismatch
        | E::ViewNameTaken
        | E::ViewDefinitionInvalid(_)
        | E::SearchQueryInvalid
        | E::TimerActive
        | E::TimerNotActive
        | E::TimerRecoveryRequired
        | E::UnitNotTime
        | E::KbTitleTaken
        | E::ImportEncodingUnsupported
        | E::ImportMappingInvalid(_) => 5,
        E::Conflict
        | E::PlanStale
        | E::DraftConflict
        | E::NumberRace
        | E::KbExternalEdit
        | E::MigrationSourceChanged
        | E::MigrationReportStale => 6,
        // The index is not ready: the same retry-later status as a busy dataset.
        E::Busy | E::FsOperationPending | E::SearchIndexRebuilding => 7,
        E::Storage
        | E::SchemaUpgradeRequired
        | E::SchemaTooNew
        | E::SchemaChecksumMismatch
        | E::DatasetForeign
        | E::DatasetDamaged
        | E::PreOperationBackupFailed
        | E::ArchiveRejected(_)
        | E::BlobIntegrity(_) => 8,
        E::ConfirmationRequired | E::PermanentDeleteNotConfirmed | E::MigrationSignoffRequired => 9,
        E::Unsupported => 10,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::{
        ArchiveRejection, FieldError, FieldId, FieldReason, MappingProblem, PathRejection,
        RequestProblem, RuleViolation,
    };

    #[test]
    fn every_error_has_its_contract_exit_code() {
        use BackendError as E;
        for (error, expected) in [
            (E::AccessDenied, 3),
            (E::Conflict, 6),
            (E::InvalidValue, 5),
            (E::Storage, 8),
            (E::Busy, 7),
            (E::DatasetNotInitialized, 1),
            (E::SchemaUpgradeRequired, 8),
            (E::SchemaTooNew, 8),
            (E::SchemaChecksumMismatch, 8),
            (E::DatasetForeign, 8),
            (E::DatasetDamaged, 8),
            (E::PermissionDenied, 1),
            (E::DiskFull, 1),
            (E::NeedsReview, 5),
            (E::ArithmeticOverflow, 5),
            (E::UnknownCurrency, 5),
            (E::CurrencyMismatch, 5),
            (E::ConfirmationRequired, 9),
            (E::PreOperationBackupFailed, 8),
            (E::SyntheticRequired, 5),
            (E::DatasetNotEmpty, 5),
            (E::ArchiveRejected(ArchiveRejection::HashMismatch), 8),
            (E::DestinationRejected(PathRejection::Missing), 5),
            (E::IdentityLocationRejected(PathRejection::Missing), 5),
            (E::RecipientInvalid, 5),
            (E::Cancelled, 1),
            (E::InvalidRequest(RequestProblem::Cursor), 2),
            (E::NotFound, 4),
            (E::RenderFailed, 1),
            (E::StdoutIsTerminal, 2),
            (E::CursorMismatch, 5),
            (E::SearchQueryInvalid, 5),
            (E::SearchIndexRebuilding, 7),
            (E::TimerActive, 5),
            (E::TimerNotActive, 5),
            (E::TimerRecoveryRequired, 5),
            (E::UnitNotTime, 5),
            (E::KbTitleTaken, 5),
            (E::KbExternalEdit, 6),
            (E::ImportEncodingUnsupported, 5),
            (E::ImportMappingInvalid(MappingProblem::UnknownColumn), 5),
            (E::MigrationSourceChanged, 6),
            (E::MigrationReportStale, 6),
            (E::MigrationSignoffRequired, 9),
            (E::FileMissing, 4),
            (E::TemplateInvalid, 5),
            (E::DraftConflict, 6),
            (E::NumberRace, 6),
            (E::FsOperationPending, 7),
            (E::PermanentDeleteNotConfirmed, 9),
            (
                E::Validation(FieldError {
                    field: FieldId::ClientName,
                    reason: FieldReason::Required,
                }),
                5,
            ),
            (E::Rule(RuleViolation::NoPrice), 5),
            (E::IdempotencyMismatch, 5),
            (E::PlanStale, 6),
            (E::Unsupported, 10),
        ] {
            assert_eq!(Failure::from(error).status(), expected, "{error}");
        }
    }

    #[test]
    fn the_error_line_names_the_rule_and_the_field() {
        let error = BackendError::Validation(FieldError {
            field: FieldId::ClientName,
            reason: FieldReason::Required,
        });
        assert_eq!(
            Failure::from(error).line(),
            r#"{"error":{"code":"VALIDATION_FAILED","reason":"REQUIRED","field":"client.name"},"exit":5}"#
        );
        assert_eq!(
            Failure::Usage.line(),
            r#"{"error":{"code":"INVALID_REQUEST","reason":null,"field":null},"exit":2}"#
        );
    }
}
