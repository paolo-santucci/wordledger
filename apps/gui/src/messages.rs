//! The catalog messages of the failures the GUI can show.

use wl_backend_api::{
    ArchiveRejection, BackendError, FieldReason, IssuerGaps, PathRejection, RequestProblem,
    RuleViolation,
};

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

    /// Why a path, an archive or a request was refused (canon V85, V70).
    pub fn detail(self, texts: &'static Catalog) -> Option<&'static str> {
        use BackendError as E;
        let context = match self {
            Self::Backend(E::DestinationRejected(reason) | E::IdentityLocationRejected(reason)) => {
                path_context(reason)
            }
            Self::Backend(E::ArchiveRejected(reason)) => archive_context(reason),
            Self::Backend(E::InvalidRequest(problem)) => request_context(problem),
            Self::Backend(E::Validation(failure)) => field_reason_context(failure.reason),
            Self::Backend(E::Rule(violation)) => rule_context(violation),
            Self::Backend(E::IssuerIncomplete(gaps)) => issuer_context(gaps),
            _ => return None,
        };
        Some(texts.tr(context))
    }
}

/// The words of a stable code of a batch item: why it was excluded, or which
/// rule refused it. A code without words is shown as it is.
pub fn reason_text(code: &str, refused: bool, texts: &'static Catalog) -> String {
    let lower = code.to_ascii_lowercase();
    let mut prefixes = ["invoices.exclusion.", "rule."];
    if refused {
        prefixes.reverse();
    }
    let found = prefixes.iter().find_map(|prefix| {
        let context = format!("{prefix}{lower}");
        let text = texts.tr(&context);
        (text != context).then(|| text.to_owned())
    });
    found.unwrap_or_else(|| code.to_owned())
}

/// Names each field the issuer still lacks (FR-19).
fn issuer_context(gaps: IssuerGaps) -> &'static str {
    match (gaps.legal_name, gaps.address) {
        (true, false) => "issuer_gaps.legal_name",
        (false, true) => "issuer_gaps.address",
        _ => "issuer_gaps.both",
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

fn request_context(problem: RequestProblem) -> &'static str {
    use RequestProblem as P;
    match problem {
        P::PageSize => "request.page_size",
        P::Cursor => "request.cursor",
        P::IdempotencyKey => "request.idempotency_key",
        P::PlanToken => "request.plan_token",
        P::Confirmation => "request.confirmation",
        P::DateRange => "request.date_range",
    }
}

fn field_reason_context(reason: FieldReason) -> &'static str {
    use FieldReason as F;
    match reason {
        F::Required => "field_reason.required",
        F::TooLong => "field_reason.too_long",
        F::Malformed => "field_reason.malformed",
        F::OutOfRange => "field_reason.out_of_range",
        F::ExcessScale => "field_reason.excess_scale",
        F::DateOrder => "field_reason.date_order",
        F::Duplicate => "field_reason.duplicate",
        F::UnknownCode => "field_reason.unknown_code",
        F::Negative => "field_reason.negative",
        F::NotPositive => "field_reason.not_positive",
        F::PercentNotAllowed => "field_reason.percent_not_allowed",
    }
}

fn rule_context(violation: RuleViolation) -> &'static str {
    use RuleViolation as R;
    match violation {
        R::ArchivedReference => "rule.archived_reference",
        R::ProspectNotAllowed => "rule.prospect_not_allowed",
        R::NotAProspect => "rule.not_a_prospect",
        R::ClientMismatch => "rule.client_mismatch",
        R::ModeForbidsProject => "rule.mode_forbids_project",
        R::ModeForbidsProjectJob => "rule.mode_forbids_project_job",
        R::ModeRequiresProject => "rule.mode_requires_project",
        R::ModeForbidsDetach => "rule.mode_forbids_detach",
        R::QuoteNotEditable => "rule.quote_not_editable",
        R::QuoteNotAccepted => "rule.quote_not_accepted",
        R::QuoteAlreadyConverted => "rule.quote_already_converted",
        R::QuoteEmpty => "rule.quote_empty",
        R::NoPrice => "rule.no_price",
        R::UnitMismatch => "rule.unit_mismatch",
        R::DuplicateActivePrice => "rule.duplicate_active_price",
        R::DuplicateActiveRatio => "rule.duplicate_active_ratio",
        R::DuplicateName => "rule.duplicate_name",
        R::PrimaryChannelRequired => "rule.primary_channel_required",
        R::HierarchyCycle => "rule.hierarchy_cycle",
        R::InvalidTransition => "rule.invalid_transition",
        R::RecordCancelled => "rule.record_cancelled",
        R::FinancialRestatementRequired => "rule.financial_restatement_required",
        R::JobNotCompleted => "rule.job_not_completed",
        R::JobAlreadyBilled => "rule.job_already_billed",
        R::JobBilled => "rule.job_billed",
        R::JobLegacyBilled => "rule.job_legacy_billed",
        R::JobHasNoAmount => "rule.job_has_no_amount",
        R::NotADraft => "rule.not_a_draft",
        R::DraftEmpty => "rule.draft_empty",
        R::TotalNotPositive => "rule.total_not_positive",
        R::NegativeNet => "rule.negative_net",
        R::NegativeTaxBasis => "rule.negative_tax_basis",
        R::DueBeforeIssue => "rule.due_before_issue",
        R::RateRequired => "rule.rate_required",
        R::RateNotAllowed => "rule.rate_not_allowed",
        R::DocumentNotIssued => "rule.document_not_issued",
        R::DocumentVoid => "rule.document_void",
        R::VoidBlocked => "rule.void_blocked",
        R::NotVoided => "rule.not_voided",
        R::LegacyReadOnly => "rule.legacy_read_only",
        R::CreditExceedsInvoice => "rule.credit_exceeds_invoice",
        R::CreditExceedsRefundable => "rule.credit_exceeds_refundable",
        R::CreditLineExceeded => "rule.credit_line_exceeded",
        R::CreditVoidOrder => "rule.credit_void_order",
        R::CreditNothingLeft => "rule.credit_nothing_left",
        R::NumberCollision => "rule.number_collision",
        R::SequenceOverlap => "rule.sequence_overlap",
        R::SequenceFormat => "rule.sequence_format",
        R::NextValueUsed => "rule.next_value_used",
        R::NumberingNotConfigured => "rule.numbering_not_configured",
        R::BaseCurrencyLocked => "rule.base_currency_locked",
        R::OverAllocatedDocument => "rule.over_allocated_document",
        R::OverAllocatedCash => "rule.over_allocated_cash",
        R::AllocationBeforePosting => "rule.allocation_before_posting",
        R::AmountsRequired => "rule.amounts_required",
        R::SameCurrencyAmountsDiffer => "rule.same_currency_amounts_differ",
        R::AlreadyReversed => "rule.already_reversed",
        R::ReversalBeforePosting => "rule.reversal_before_posting",
        R::ActiveAllocations => "rule.active_allocations",
        R::CreditDependsOnPayment => "rule.credit_depends_on_payment",
        R::RefundExceedsCredit => "rule.refund_exceeds_credit",
        R::NetOnlyNotAllowed => "rule.net_only_not_allowed",
        R::BatchTooLarge => "rule.batch_too_large",
        R::BatchEmpty => "rule.batch_empty",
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
        E::BlobIntegrity(_) => "failure.blob_integrity",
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
        E::NotFound => "failure.not_found",
        E::InvalidRequest(_) => "failure.invalid_request",
        E::Validation(_) => "failure.validation_failed",
        E::Rule(_) => "failure.rule_violation",
        E::PlanStale => "failure.plan_stale",
        E::IdempotencyMismatch => "failure.idempotency_key_reused",
        E::Unsupported => "failure.unsupported",
        E::IssuerIncomplete(_) => "failure.issuer_incomplete",
        E::DocumentLanguageRequired => "failure.document_language_required",
        E::TemplateDefaultMissing => "failure.template_default_missing",
        E::TemplateIncompatible(_) => "failure.template_incompatible",
        E::TemplateImmutable => "failure.template_immutable",
        E::TemplateBuiltin => "failure.template_builtin",
        E::TemplateInvalid => "failure.template_invalid",
        E::DraftConflict => "failure.draft_conflict",
        E::ImportTooLarge => "failure.import_too_large",
        E::ImportUnsafeEntry => "failure.import_unsafe_entry",
        E::RenderFailed => "failure.render_failed",
        E::RenderDenied(_) => "failure.render_denied",
        E::RenderLimit(_) => "failure.render_limit",
        E::PdfValidationFailed => "failure.pdf_validation_failed",
        E::ValidationUnavailable(_) => "failure.validation_unavailable",
        E::FactsMissing => "failure.facts_missing",
        E::NumberRace => "failure.number_race",
        E::OriginalExists => "failure.original_exists",
        E::PathUnsafe(_) => "failure.path_unsafe",
        E::PathLinkEscape => "failure.path_link_escape",
        E::PathCaseCollision => "failure.path_case_collision",
        E::PathTooLong => "failure.path_too_long",
        E::PathOutsideRoot => "failure.path_outside_root",
        E::BusinessRootNotSet => "failure.business_root_not_set",
        E::BusinessRootUnavailable => "failure.business_root_unavailable",
        E::FileProtected => "failure.file_protected",
        E::FileMissing => "failure.file_missing",
        E::PermanentDeleteNotConfirmed => "failure.permanent_delete_not_confirmed",
        E::FsOperationPending => "failure.fs_operation_pending",
        E::StdoutIsTerminal => "failure.stdout_is_terminal",
        E::CursorMismatch => "failure.cursor_mismatch",
        E::ViewNameTaken => "failure.view_name_taken",
        E::ViewDefinitionInvalid(_) => "failure.view_definition_invalid",
        E::SearchQueryInvalid => "failure.search_query_invalid",
        E::SearchIndexRebuilding => "failure.search_index_rebuilding",
        E::TimerActive => "failure.timer_active",
        E::TimerNotActive => "failure.timer_not_active",
        E::TimerRecoveryRequired => "failure.timer_recovery_required",
        E::UnitNotTime => "failure.unit_not_time",
        E::KbExternalEdit => "failure.kb_external_edit",
        E::KbTitleTaken => "failure.kb_title_taken",
        E::ImportEncodingUnsupported => "failure.import_encoding_unsupported",
        E::ImportMappingInvalid(_) => "failure.import_mapping_invalid",
        E::MigrationSourceChanged => "failure.migration_source_changed",
        E::MigrationReportStale => "failure.migration_report_stale",
        E::MigrationSignoffRequired => "failure.migration_signoff_required",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::catalog;
    use std::collections::HashSet;
    use wl_backend_api::{
        BlobHash, FieldError, FieldId, Incompatibility, Language, MappingProblem, RenderDenial,
        RenderLimitKind, UnsafePathReason, ValidatorProblem, ViewProblem,
    };

    fn every_backend_error() -> [BackendError; 80] {
        [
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
            BackendError::BlobIntegrity(BlobHash::from_hex(&"ab".repeat(32)).unwrap()),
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
            BackendError::NotFound,
            BackendError::InvalidRequest(RequestProblem::PageSize),
            BackendError::Validation(FieldError {
                field: FieldId::ClientName,
                reason: FieldReason::Required,
            }),
            BackendError::Rule(RuleViolation::NoPrice),
            BackendError::PlanStale,
            BackendError::IdempotencyMismatch,
            BackendError::Unsupported,
            BackendError::IssuerIncomplete(IssuerGaps {
                legal_name: true,
                address: false,
            }),
            BackendError::DocumentLanguageRequired,
            BackendError::TemplateDefaultMissing,
            BackendError::TemplateIncompatible(Incompatibility::Language),
            BackendError::TemplateImmutable,
            BackendError::TemplateBuiltin,
            BackendError::TemplateInvalid,
            BackendError::DraftConflict,
            BackendError::ImportTooLarge,
            BackendError::ImportUnsafeEntry,
            BackendError::RenderFailed,
            BackendError::RenderDenied(RenderDenial::Path),
            BackendError::RenderLimit(RenderLimitKind::Time),
            BackendError::PdfValidationFailed,
            BackendError::ValidationUnavailable(ValidatorProblem::NotConfigured),
            BackendError::FactsMissing,
            BackendError::NumberRace,
            BackendError::OriginalExists,
            BackendError::PathUnsafe(UnsafePathReason::Reserved),
            BackendError::PathLinkEscape,
            BackendError::PathCaseCollision,
            BackendError::PathTooLong,
            BackendError::PathOutsideRoot,
            BackendError::BusinessRootNotSet,
            BackendError::BusinessRootUnavailable,
            BackendError::FileProtected,
            BackendError::FileMissing,
            BackendError::PermanentDeleteNotConfirmed,
            BackendError::FsOperationPending,
            BackendError::StdoutIsTerminal,
            BackendError::CursorMismatch,
            BackendError::ViewNameTaken,
            BackendError::ViewDefinitionInvalid(ViewProblem::UnsupportedVersion),
            BackendError::SearchQueryInvalid,
            BackendError::SearchIndexRebuilding,
            BackendError::TimerActive,
            BackendError::TimerNotActive,
            BackendError::TimerRecoveryRequired,
            BackendError::UnitNotTime,
            BackendError::KbExternalEdit,
            BackendError::KbTitleTaken,
            BackendError::ImportEncodingUnsupported,
            BackendError::ImportMappingInvalid(MappingProblem::DuplicateTarget),
            BackendError::MigrationSourceChanged,
            BackendError::MigrationReportStale,
            BackendError::MigrationSignoffRequired,
        ]
    }

    #[test]
    fn fr_tpl_04_an_incomplete_issuer_names_each_missing_field() {
        let detail = |legal_name, address, texts| {
            let gaps = IssuerGaps {
                legal_name,
                address,
            };
            Failure::from(BackendError::IssuerIncomplete(gaps))
                .detail(texts)
                .expect("the missing fields")
        };
        for language in [Language::It, Language::En] {
            let texts = catalog(language);
            let (name, address) = (
                texts.tr("settings.issuer.legal_name"),
                texts.tr("settings.issuer.address"),
            );
            assert!(detail(true, false, texts).contains(name));
            assert!(!detail(true, false, texts).contains(address));
            assert!(detail(false, true, texts).contains(address));
            let both = detail(true, true, texts);
            assert!(both.contains(name) && both.contains(address), "{both}");
        }
    }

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

    fn assert_distinct_bilingual_details(errors: &[BackendError]) {
        let [italian, english] = [Language::It, Language::En].map(catalog);
        let detail = |error, texts| Failure::from(error).detail(texts).expect("a reason");
        for texts in [italian, english] {
            let shown: HashSet<&str> = errors.iter().map(|&e| detail(e, texts)).collect();
            assert_eq!(shown.len(), errors.len());
            let missing = |text: &&str| {
                ["request.", "field_reason.", "rule."]
                    .iter()
                    .any(|prefix| text.starts_with(prefix))
            };
            assert!(!shown.iter().any(missing), "{shown:?}");
        }
        for &error in errors {
            assert_ne!(detail(error, italian), detail(error, english), "{error:?}");
        }
    }

    #[test]
    fn every_request_problem_has_a_distinct_bilingual_reason() {
        use RequestProblem as P;
        let problems = [
            P::PageSize,
            P::Cursor,
            P::IdempotencyKey,
            P::PlanToken,
            P::Confirmation,
            P::DateRange,
        ];
        assert_distinct_bilingual_details(&problems.map(BackendError::InvalidRequest));
    }

    #[test]
    fn every_field_reason_has_a_distinct_bilingual_message() {
        use FieldReason as F;
        let reasons = [
            F::Required,
            F::TooLong,
            F::Malformed,
            F::OutOfRange,
            F::ExcessScale,
            F::DateOrder,
            F::Duplicate,
            F::UnknownCode,
            F::Negative,
            F::NotPositive,
            F::PercentNotAllowed,
        ];
        assert_distinct_bilingual_details(&reasons.map(|reason| {
            BackendError::Validation(FieldError {
                field: FieldId::ClientName,
                reason,
            })
        }));
    }

    #[test]
    fn every_rule_violation_has_a_distinct_bilingual_message() {
        use RuleViolation as R;
        let violations = [
            R::ArchivedReference,
            R::ProspectNotAllowed,
            R::NotAProspect,
            R::ClientMismatch,
            R::ModeForbidsProject,
            R::ModeForbidsProjectJob,
            R::ModeRequiresProject,
            R::ModeForbidsDetach,
            R::QuoteNotEditable,
            R::QuoteNotAccepted,
            R::QuoteAlreadyConverted,
            R::QuoteEmpty,
            R::NoPrice,
            R::UnitMismatch,
            R::DuplicateActivePrice,
            R::DuplicateActiveRatio,
            R::DuplicateName,
            R::PrimaryChannelRequired,
            R::HierarchyCycle,
            R::InvalidTransition,
            R::RecordCancelled,
            R::FinancialRestatementRequired,
            R::JobNotCompleted,
            R::JobAlreadyBilled,
            R::JobBilled,
            R::JobLegacyBilled,
            R::JobHasNoAmount,
            R::NotADraft,
            R::DraftEmpty,
            R::TotalNotPositive,
            R::NegativeNet,
            R::NegativeTaxBasis,
            R::DueBeforeIssue,
            R::RateRequired,
            R::RateNotAllowed,
            R::DocumentNotIssued,
            R::DocumentVoid,
            R::VoidBlocked,
            R::NotVoided,
            R::LegacyReadOnly,
            R::CreditExceedsInvoice,
            R::CreditExceedsRefundable,
            R::CreditLineExceeded,
            R::CreditVoidOrder,
            R::CreditNothingLeft,
            R::NumberCollision,
            R::SequenceOverlap,
            R::SequenceFormat,
            R::NextValueUsed,
            R::NumberingNotConfigured,
            R::BaseCurrencyLocked,
            R::OverAllocatedDocument,
            R::OverAllocatedCash,
            R::AllocationBeforePosting,
            R::AmountsRequired,
            R::SameCurrencyAmountsDiffer,
            R::AlreadyReversed,
            R::ReversalBeforePosting,
            R::ActiveAllocations,
            R::CreditDependsOnPayment,
            R::RefundExceedsCredit,
            R::NetOnlyNotAllowed,
            R::BatchTooLarge,
            R::BatchEmpty,
        ];
        assert_distinct_bilingual_details(&violations.map(BackendError::Rule));
    }

    #[test]
    fn every_field_code_has_a_bilingual_name() {
        for texts in [Language::It, Language::En].map(catalog) {
            for field in FieldId::ALL {
                let context = format!("field.{}", field.code());
                assert_ne!(texts.tr(&context), context);
            }
        }
    }

    #[test]
    fn every_failure_has_a_distinct_bilingual_message() {
        let failures: Vec<Failure> = every_backend_error()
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
