//! The dry run then confirm that the issue and the void follow. A plan counts
//! only for the entries it was asked for, a busy store keeps it so that the
//! same commit can be sent again, and a changed record withdraws it (C53).

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    BackendError, CivilDate, Execution, FieldError, FieldId, FieldReason, IssueCreditNote,
    Language, Plan, VoidDocument,
};

use super::worker::Why;
use crate::features::documents::{Options, Review};
use crate::forms::input::Input;
use crate::messages::Failure;
use crate::widgets::paged::Remote;
use crate::worker::RequestTag;

/// What the owner types: the issue or void date, and the reason of a void.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entries {
    pub on: String,
    pub reason: String,
    /// What the document of an issue is made with.
    pub document: Options,
}

fn required(field: FieldId) -> FieldError {
    FieldError {
        field,
        reason: FieldReason::Required,
    }
}

impl Entries {
    fn date(&self, field: FieldId, language: Language) -> Result<CivilDate, Vec<FieldError>> {
        let mut input = Input::new(language);
        let on = input.date(field, &self.on);
        input.finish(())?;
        on.ok_or_else(|| vec![required(field)])
    }

    pub fn issue(&self, language: Language) -> Result<IssueCreditNote, Vec<FieldError>> {
        let issue_on = self.date(FieldId::CreditNoteIssueOn, language)?;
        Ok(IssueCreditNote {
            document: self.document.request(),
            issue_on,
        })
    }

    pub fn void(&self, language: Language) -> Result<VoidDocument, Vec<FieldError>> {
        let reason = self.reason.trim();
        let voided_on = self.date(FieldId::DocumentVoidedOn, language);
        match (voided_on, reason.is_empty()) {
            (Ok(voided_on), false) => Ok(VoidDocument {
                voided_on,
                reason: reason.to_owned(),
            }),
            (voided_on, empty) => {
                let mut errors = voided_on.err().unwrap_or_default();
                if empty {
                    errors.push(required(FieldId::DocumentVoidReason));
                }
                Err(errors)
            }
        }
    }
}

#[derive(Default)]
pub struct Flow {
    pub entries: Entries,
    /// The entries of an untouched form.
    baseline: Entries,
    /// The plan and the entries it was asked for.
    planned: Option<(Entries, Box<Plan>)>,
    /// The request in flight, with its entries when it is a dry run.
    pending: Option<(RequestTag, Option<Entries>)>,
    pub errors: Vec<FieldError>,
    pub failure: Option<Failure>,
    /// What explains the failure.
    pub why: Option<Why>,
    /// The record changed elsewhere (C53).
    pub stale: bool,
    /// The first refused field takes the focus once.
    pub focus: Option<FieldId>,
    pub today: Remote<CivilDate>,
    /// The document of an issue: its choices and what refused it.
    pub review: Review,
}

impl Flow {
    /// Without a reply the owner types the date.
    pub fn date_today(&mut self, tag: RequestTag, today: Result<CivilDate, Failure>, to: Language) {
        if self.today.accept(tag, today)
            && let Some(&today) = self.today.value()
            && self.entries.on.is_empty()
        {
            self.entries.on = format_date(RegionalFormat::for_language(to), today);
            self.baseline.on.clone_from(&self.entries.on);
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.entries != self.baseline
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_committing(&self) -> bool {
        matches!(self.pending, Some((_, None)))
    }

    /// The plan of the entries as they are now; a changed entry withdraws it.
    pub fn plan(&self) -> Option<&Plan> {
        let planned = self.planned.as_ref();
        let current = planned.filter(|(entries, _)| *entries == self.entries);
        current.map(|(_, plan)| plan.as_ref())
    }

    /// A dry run, or the confirmation of the plan now shown.
    pub fn execution(&self, confirm: bool) -> Option<Execution> {
        if self.is_pending() || self.stale {
            return None;
        }
        match self.plan() {
            Some(plan) if confirm => Some(Execution::Confirm(plan.token.clone())),
            _ if confirm => None,
            _ => Some(Execution::DryRun),
        }
    }

    pub fn sent(&mut self, tag: RequestTag, confirm: bool) {
        self.errors.clear();
        self.failure = None;
        self.why = None;
        self.review.clear();
        self.pending = Some((tag, (!confirm).then(|| self.entries.clone())));
    }

    pub fn unreadable(&mut self, errors: Vec<FieldError>) {
        self.focus = errors.first().map(|error| error.field);
        self.errors = errors;
        self.failure = None;
        self.why = None;
    }

    /// Whether `tag` answers the request in flight; then it is over, and the
    /// entries it was a dry run of are given.
    pub fn answered(&mut self, tag: RequestTag) -> Option<Option<Entries>> {
        let pending = self.pending.take_if(|(sent, _)| *sent == tag);
        pending.map(|(_, entries)| entries)
    }

    pub fn planned(&mut self, entries: Entries, plan: Box<Plan>) {
        self.planned = Some((entries, plan));
    }

    /// Where a refusal is shown: beside its field, or as the failure. `true`
    /// when the record changed and has to be read again.
    pub fn refused(&mut self, failure: Failure, why: Option<Why>) -> bool {
        match failure {
            Failure::Backend(BackendError::PlanStale | BackendError::Conflict) => {
                self.planned = None;
                self.stale = true;
                return true;
            }
            Failure::Backend(BackendError::Validation(refused)) => {
                self.errors = vec![refused];
                self.focus = Some(refused.field);
            }
            _ => {}
        }
        self.failure = Some(failure);
        self.why = why;
        false
    }

    pub fn error(&self, field: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    pub fn invalidate(&mut self) {
        self.planned = None;
        self.today.invalidate();
        self.review.invalidate();
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }
}
