//! The stages of an issue as the owner reads them (C78). A stage is complete
//! only when the backend said so: a plan, a refusal or a stored rendition is
//! the evidence, a choice made on screen is not, and a preview never counts as
//! an issue. Nothing here draws or asks.

use wl_backend_api::{
    BackendError, DocumentStatus, FinancialPreview, IssueDocumentOptions, IssuedDocument, Language,
    Plan, RenditionView, SkipReason, UnavailableValidator, ValidationView, ValidatorProblem,
    WorkingCopy,
};

use super::options::TemplateChoice;
use crate::messages::Failure;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    // The review before an issue (V104).
    DraftDocument,
    Template,
    Locale,
    Snapshot,
    Financial,
    Render,
    ArchiveResult,
    // The result of an issue (V105).
    DocumentId,
    Issuance,
    Pdf,
    Validation,
    Archive,
}

impl Stage {
    /// The catalog context of the stage name.
    pub fn label(self) -> &'static str {
        match self {
            Self::DraftDocument => "documents.stage.draft",
            Self::Template => "documents.stage.template",
            Self::Locale => "documents.stage.locale",
            Self::Snapshot => "documents.stage.snapshot",
            Self::Financial => "documents.stage.financial",
            Self::Render => "documents.stage.render",
            Self::ArchiveResult => "documents.stage.archive_result",
            Self::DocumentId => "documents.stage.document_id",
            Self::Issuance => "documents.stage.issuance",
            Self::Pdf => "documents.stage.pdf",
            Self::Validation => "documents.stage.validation",
            Self::Archive => "documents.stage.archive_status",
        }
    }
}

/// What is known of one stage. Each word is distinct: not run, running, done,
/// failed and unavailable are never shown as one another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    NotRun,
    Pending,
    /// The backend confirmed it, with what it said.
    Done(Option<String>),
    /// The backend refused or reported a failure.
    Failed(Failure),
    /// It could not be had; the catalog context of the reason.
    Unavailable(&'static str),
    /// An ordinary PDF was chosen for this document: nothing to verify.
    NotRequested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub stage: Stage,
    pub outcome: Outcome,
}

/// An issued document as the backend stored it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issued {
    pub number: Option<String>,
    pub document: IssuedDocument,
    /// The stored rendition, which holds the validation; unread when this fails.
    pub rendition: Result<RenditionView, Failure>,
}

/// What an attempt to issue left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evidence {
    Issued(Box<Issued>),
    /// Nothing was issued or numbered.
    Refused(Failure),
}

fn row(stage: Stage, outcome: Outcome) -> Row {
    Row { stage, outcome }
}

/// The options the plan is bound to, as the backend resolved them.
fn planned_options(plan: &Plan) -> Option<&IssueDocumentOptions> {
    match plan.financial.as_deref()? {
        FinancialPreview::InvoiceIssue(preview) => preview.document.as_ref(),
        FinancialPreview::CreditIssue(preview) => preview.document.as_ref(),
        _ => None,
    }
}

pub fn language_code(language: Language) -> &'static str {
    match language {
        Language::It => "it",
        Language::En => "en",
    }
}

/// The review before the issue (V104): the record and the plan are evidence,
/// the render, the snapshot and the archive are not run until the commit.
pub fn review_rows(
    status: DocumentStatus,
    plan: Option<&Plan>,
    choices: &[TemplateChoice],
) -> Vec<Row> {
    let resolved = plan.and_then(planned_options);
    let template = resolved
        .and_then(|options| options.template)
        .map(|version| {
            let found = choices.iter().find(|choice| choice.version == version);
            Outcome::Done(found.map(|choice| choice.name.en.clone()))
        });
    let locale = resolved
        .and_then(|options| options.language)
        .map(|language| Outcome::Done(Some(language_code(language).to_owned())));
    let draft = match status {
        DocumentStatus::Draft => Outcome::Done(None),
        _ => Outcome::NotRun,
    };
    let financial = plan.map_or(Outcome::NotRun, |_| Outcome::Done(None));
    vec![
        row(Stage::DraftDocument, draft),
        row(Stage::Template, template.unwrap_or(Outcome::NotRun)),
        row(Stage::Locale, locale.unwrap_or(Outcome::NotRun)),
        row(Stage::Snapshot, Outcome::NotRun),
        row(Stage::Financial, financial),
        row(Stage::Render, Outcome::NotRun),
        row(Stage::ArchiveResult, Outcome::NotRun),
    ]
}

fn unavailable_reason(why: UnavailableValidator) -> &'static str {
    match why {
        UnavailableValidator::NotConfigured => "documents.reason.not_configured",
        UnavailableValidator::NotRunnable => "documents.reason.not_runnable",
        UnavailableValidator::VersionUnreadable => "documents.reason.version_unreadable",
    }
}

pub fn problem_reason(problem: ValidatorProblem) -> &'static str {
    match problem {
        ValidatorProblem::NotConfigured => "documents.reason.not_configured",
        ValidatorProblem::NotRunnable => "documents.reason.not_runnable",
        ValidatorProblem::TimedOut => "documents.reason.timed_out",
    }
}

fn skip_reason(why: SkipReason) -> &'static str {
    match why {
        SkipReason::NoBusinessRoot => "documents.reason.no_root",
        SkipReason::RootUnavailable => "documents.reason.root_unavailable",
        SkipReason::PathRefused => "documents.reason.path_refused",
        SkipReason::WriteFailed => "documents.reason.write_failed",
    }
}

/// What the independent validator said of a stored rendition.
pub fn validation_outcome(validation: &ValidationView) -> Outcome {
    match validation {
        ValidationView::Passed(run) => Outcome::Done(Some(format!(
            "{} {} · {}",
            run.tool, run.version, run.profile
        ))),
        ValidationView::Failed(_) => {
            Outcome::Failed(Failure::Backend(BackendError::PdfValidationFailed))
        }
        ValidationView::TimedOut => Outcome::Unavailable("documents.reason.timed_out"),
        ValidationView::Unavailable(why) => Outcome::Unavailable(unavailable_reason(*why)),
        ValidationView::NotRequested => Outcome::NotRequested,
    }
}

fn copy_outcome(copy: WorkingCopy) -> Outcome {
    match copy {
        WorkingCopy::Published(_) => Outcome::Done(None),
        WorkingCopy::Pending => Outcome::Pending,
        WorkingCopy::Skipped(why) => Outcome::Unavailable(skip_reason(why)),
    }
}

/// The result of an attempt to issue (V105): issue, PDF, validation and archive
/// each with their own outcome.
pub fn result_rows(evidence: &Evidence) -> Vec<Row> {
    match evidence {
        Evidence::Issued(issued) => issued_rows(issued),
        Evidence::Refused(failure) => refused_rows(*failure),
    }
}

fn issued_rows(issued: &Issued) -> Vec<Row> {
    let number = issued.number.clone();
    let validation = match &issued.rendition {
        Ok(rendition) => validation_outcome(&rendition.validation),
        Err(_) => Outcome::Unavailable("documents.reason.unread"),
    };
    let hash = issued.rendition.as_ref().ok().map(|rendition| {
        let short: String = rendition.pdf_sha256.chars().take(12).collect();
        format!("sha256 {short}")
    });
    vec![
        row(
            Stage::DocumentId,
            number.map_or(Outcome::NotRun, |number| Outcome::Done(Some(number))),
        ),
        row(Stage::Issuance, Outcome::Done(None)),
        row(Stage::Pdf, Outcome::Done(hash)),
        row(Stage::Validation, validation),
        row(Stage::Archive, copy_outcome(issued.document.working_copy)),
    ]
}

/// The backend reports a validation refusal only after the render succeeded,
/// and a render refusal before any validation ran.
fn refused_rows(failure: Failure) -> Vec<Row> {
    use BackendError as E;
    let (pdf, validation) = match failure {
        Failure::Backend(E::PdfValidationFailed) => (Outcome::Done(None), Outcome::Failed(failure)),
        Failure::Backend(E::ValidationUnavailable(problem)) => (
            Outcome::Done(None),
            Outcome::Unavailable(problem_reason(problem)),
        ),
        Failure::Backend(
            E::RenderFailed | E::RenderDenied(_) | E::RenderLimit(_) | E::TemplateInvalid,
        ) => (Outcome::Failed(failure), Outcome::NotRun),
        _ => (Outcome::NotRun, Outcome::NotRun),
    };
    let issuance = match failure {
        Failure::Backend(E::NumberRace) => Outcome::Failed(failure),
        _ => Outcome::NotRun,
    };
    vec![
        row(Stage::DocumentId, Outcome::NotRun),
        row(Stage::Issuance, issuance),
        row(Stage::Pdf, pdf),
        row(Stage::Validation, validation),
        row(Stage::Archive, Outcome::NotRun),
    ]
}

/// The one thing to do next, in words. It never offers a second issue.
pub fn next_action(evidence: &Evidence) -> &'static str {
    use BackendError as E;
    match evidence {
        Evidence::Issued(_) => "documents.next.open_archive",
        Evidence::Refused(Failure::Backend(
            E::PdfValidationFailed | E::ValidationUnavailable(_),
        )) => "documents.next.validation",
        Evidence::Refused(Failure::Backend(
            E::RenderFailed | E::RenderDenied(_) | E::RenderLimit(_) | E::TemplateInvalid,
        )) => "documents.next.template",
        Evidence::Refused(_) => "documents.next.retry",
    }
}
