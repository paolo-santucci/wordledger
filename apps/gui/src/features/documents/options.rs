//! What the owner chooses for the document of one issue (C63, C86) and the way
//! out of a validation that cannot be had (V121, V122).

use wl_backend_api::{
    ArchiveChoice, BackendError, IssueDocumentOptions, Language, LocalizedText, TemplateVersionId,
};

use super::stages::{Evidence, problem_reason};
use crate::messages::Failure;
use crate::widgets::paged::Remote;

/// Part of the entries of an issue, so that a change withdraws the plan: the
/// confirmation is bound to these.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// `None`: the default of the library.
    pub template: Option<TemplateVersionId>,
    /// `None`: the language of the client.
    pub language: Option<Language>,
    /// The owner confirmed an ordinary PDF for this one document.
    pub ordinary: bool,
}

impl Options {
    pub fn request(&self) -> IssueDocumentOptions {
        IssueDocumentOptions {
            template: self.template,
            language: self.language,
            format: if self.ordinary {
                ArchiveChoice::OrdinaryConfirmed
            } else {
                ArchiveChoice::PdfA2u
            },
        }
    }
}

/// A published version of the library the issue may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateChoice {
    pub version: TemplateVersionId,
    pub name: LocalizedText,
    pub version_no: u32,
}

impl TemplateChoice {
    pub fn label(&self, language: Language) -> String {
        let name = match language {
            Language::It => &self.name.it,
            Language::En => &self.name.en,
        };
        format!("{name} v{}", self.version_no)
    }
}

/// Why the independent validation blocks the issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blocked {
    /// The catalog context of the reason.
    pub reason: &'static str,
}

impl Blocked {
    pub fn of(failure: Failure) -> Option<Self> {
        let reason = match failure {
            Failure::Backend(BackendError::PdfValidationFailed) => "documents.reason.failed",
            Failure::Backend(BackendError::ValidationUnavailable(problem)) => {
                problem_reason(problem)
            }
            _ => return None,
        };
        Some(Self { reason })
    }
}

/// What the owner asks of the panels of an issue review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Sends the same commit again (V121).
    Retry,
    /// Opens the confirmation of an ordinary PDF (V122).
    ChooseOrdinary,
    CancelOrdinary,
    ConfirmOrdinary,
}

/// The state of an issue review that is not an entry.
#[derive(Default)]
pub struct Review {
    pub choices: Remote<Vec<TemplateChoice>>,
    /// Set while the validation blocks the issue (V121).
    pub blocked: Option<Blocked>,
    /// The confirmation of an ordinary PDF is open (V122).
    pub ordinary_open: bool,
    /// What the last refused attempt left (V105).
    pub attempt: Option<Evidence>,
}

impl Review {
    /// Takes the refusal of a commit. Returns `true` when the validation is the
    /// reason, which has its own panel.
    pub fn refused(&mut self, failure: Failure) -> bool {
        self.blocked = Blocked::of(failure);
        let renders = matches!(
            failure,
            Failure::Backend(
                BackendError::RenderFailed
                    | BackendError::RenderDenied(_)
                    | BackendError::RenderLimit(_)
                    | BackendError::TemplateInvalid
            )
        );
        self.attempt = (self.blocked.is_some() || renders).then_some(Evidence::Refused(failure));
        self.blocked.is_some()
    }

    /// The owner chose an ordinary PDF for this document: the old refusal is
    /// history, and the plan has to be asked again.
    pub fn ordinary_confirmed(&mut self) {
        self.ordinary_open = false;
        self.blocked = None;
        self.attempt = None;
    }

    pub fn clear(&mut self) {
        self.blocked = None;
        self.attempt = None;
    }

    pub fn invalidate(&mut self) {
        self.choices.invalidate();
    }
}
