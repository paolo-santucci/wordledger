//! The definitive operations of one invoice: issue (V63) and void (V90) send a
//! dry run and then confirm the plan it returned. Discarding a draft and
//! correcting a void invoice are here too.

use wl_backend_api::{
    BackendError, CivilDate, Execution, FieldError, FieldId, IdempotencyKey, InvoiceId, Plan,
    RuleViolation,
};

use super::Model;
use super::form::{Entries, new_key, shown_date};
use super::model::{Intent, Shown};
use super::worker::{Record, Reply, Request, Target};
use crate::features::Context;
use crate::messages::Failure;
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};

pub(super) const TODAY: &str = "invoices_today";
pub(super) const COMMIT: &str = "invoices_commit";
pub(super) const ACTION: &str = "invoices_action";

pub enum Kind {
    /// The key names this commit, so a retry cannot issue twice.
    Issue(IdempotencyKey),
    Void,
}

pub struct Operation {
    pub kind: Kind,
    pub entries: Entries,
    /// The plan and the entries it was asked for.
    planned: Option<(Entries, Box<Plan>)>,
    /// The request in flight, with its entries when it is a dry run.
    pending: Option<(RequestTag, Option<Entries>)>,
    pub errors: Vec<FieldError>,
    pub failure: Option<Failure>,
    /// The plan no longer matches the data (C53).
    pub stale: bool,
    /// The field a rule refused: its words are shown there (C30).
    pub failure_at: Option<FieldId>,
    /// The first refused field takes the focus once.
    pub focus: Option<FieldId>,
    /// The void dialog gives the focus to Cancel when it opens.
    pub opening: bool,
    pub(super) today: Remote<CivilDate>,
}

impl Operation {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            entries: Entries::default(),
            planned: None,
            pending: None,
            errors: Vec::new(),
            failure: None,
            stale: false,
            failure_at: None,
            focus: None,
            opening: true,
            today: Remote::default(),
        }
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The plan of the entries as they are now; a changed entry withdraws it.
    pub fn plan(&self) -> Option<&Plan> {
        let planned = self.planned.as_ref();
        let current = planned.filter(|(entries, _)| *entries == self.entries);
        current.map(|(_, plan)| plan.as_ref())
    }

    pub fn error(&self, field: FieldId) -> Option<wl_backend_api::FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    pub(super) fn invalidate(&mut self) {
        self.planned = None;
        self.today.invalidate();
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }

    fn request(
        &self,
        id: InvoiceId,
        revision: i64,
        language: wl_backend_api::Language,
        execution: Execution,
    ) -> Result<Request, Vec<FieldError>> {
        Ok(match &self.kind {
            Kind::Issue(key) => {
                let issue = Box::new(self.entries.issue(language)?);
                Request::Issue(id, revision, issue, key.clone(), execution)
            }
            Kind::Void => Request::Void(id, revision, self.entries.void(language)?, execution),
        })
    }

    /// Where a refusal is shown: beside its field, or as the failure.
    fn refused(&mut self, failure: Failure) {
        let field = match failure {
            Failure::Backend(BackendError::Validation(refused)) => {
                self.errors = vec![refused];
                Some(refused.field)
            }
            Failure::Backend(BackendError::Rule(
                RuleViolation::RateRequired | RuleViolation::RateNotAllowed,
            )) => Some(FieldId::InvoiceRate),
            Failure::Backend(BackendError::Rule(RuleViolation::DueBeforeIssue)) => {
                Some(FieldId::InvoiceDueOn)
            }
            _ => None,
        };
        self.failure = Some(failure);
        self.failure_at =
            field.filter(|_| matches!(failure, Failure::Backend(BackendError::Rule(_))));
        self.focus = field;
    }
}

/// A draft discard or a correction of the shown invoice.
#[derive(Default)]
pub struct Action {
    /// The correction keeps its key until it succeeds.
    correction: Option<(InvoiceId, IdempotencyKey)>,
    pub pending: Option<RequestTag>,
    pub failure: Option<Failure>,
    /// The discard confirmation is open; set when its focus is still to place.
    pub discarding: Option<bool>,
}

impl Model {
    /// The invoice shown, at the revision last read.
    fn current(&self) -> Option<(InvoiceId, i64)> {
        match self.record.value()? {
            Record::Invoice(invoice) => Some((invoice.detail.id, invoice.detail.revision)),
            Record::Legacy(_) => None,
        }
    }

    pub(super) fn start(&mut self, intent: &Intent) {
        self.action.failure = None;
        let kind = match intent {
            Intent::Review => Kind::Issue(new_key()),
            _ => Kind::Void,
        };
        self.operation = Some(Operation::new(kind));
    }

    pub(super) fn operation_intent(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Plan => self.send(false, cx),
            Intent::Commit => self.send(true, cx),
            Intent::Close => self.operation = None,
            Intent::Keep => {
                if let Some(operation) = &mut self.operation {
                    operation.stale = false;
                    operation.failure = None;
                }
            }
            Intent::Reload => {
                if let Some(operation) = &mut self.operation {
                    operation.entries = Entries::default();
                    operation.stale = false;
                    operation.failure = None;
                    operation.errors.clear();
                    operation.today.invalidate();
                }
            }
            _ => {}
        }
    }

    /// A dry run, or the confirmation of the plan now shown.
    fn send(&mut self, confirm: bool, cx: &mut Context) {
        let current = self.current();
        let (Some(operation), Some((id, revision))) = (&mut self.operation, current) else {
            return;
        };
        if operation.is_pending() || operation.stale {
            return;
        }
        let execution = match operation.plan() {
            Some(plan) if confirm => Execution::Confirm(plan.token.clone()),
            _ if confirm => return,
            _ => Execution::DryRun,
        };
        operation.errors.clear();
        operation.failure = None;
        operation.failure_at = None;
        match operation.request(id, revision, cx.language, execution) {
            Ok(request) => {
                let tag = cx.tags.next(COMMIT);
                let asked = (!confirm).then(|| operation.entries.clone());
                operation.pending = Some((tag, asked));
                cx.send(Command::Invoices(tag, request));
            }
            Err(errors) => {
                operation.focus = errors.first().map(|error| error.field);
                operation.errors = errors;
            }
        }
    }

    pub(super) fn apply_commit(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(operation) = &mut self.operation else {
            return;
        };
        let Some((_, asked)) = operation.pending.take_if(|(sent, _)| *sent == tag) else {
            return;
        };
        let failure = match (result, asked) {
            (Ok(Reply::Planned(plan)), Some(entries)) => {
                operation.planned = Some((entries, plan));
                return;
            }
            (Ok(Reply::Saved(_)), None) => {
                self.operation = None;
                self.record.invalidate();
                self.list.invalidate();
                return;
            }
            (Ok(_), _) => Failure::BackendUnavailable,
            (Err(failure), _) => failure,
        };
        let changed = matches!(
            failure,
            Failure::Backend(BackendError::PlanStale | BackendError::Conflict)
        );
        if changed {
            operation.planned = None;
            operation.stale = true;
            operation.failure = None;
            self.record.invalidate();
            self.list.invalidate();
        } else {
            operation.refused(failure);
        }
    }

    pub(super) fn apply_today(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let language = self.language();
        let Some(operation) = &mut self.operation else {
            return;
        };
        let today = result.and_then(|reply| match reply {
            Reply::Today(today) => Ok(today),
            _ => Err(Failure::BackendUnavailable),
        });
        // Without it the owner types the date.
        if operation.today.accept(tag, today)
            && let Some(&today) = operation.today.value()
            && operation.entries.on.is_empty()
        {
            operation.entries.on = shown_date(today, language);
        }
    }

    pub(super) fn action_intent(&mut self, intent: Intent, cx: &mut Context) {
        let Some((id, revision)) = self.current() else {
            return;
        };
        if self.action.pending.is_some() {
            return;
        }
        let request = match intent {
            Intent::Discard => {
                self.action.discarding = Some(true);
                return;
            }
            Intent::DecideDiscard(accept) => {
                self.action.discarding = None;
                if !accept {
                    return;
                }
                Request::Discard(id, revision)
            }
            Intent::Correct => {
                let kept = self.action.correction.take();
                let kept = kept.filter(|(of, _)| *of == id);
                let (of, key) = kept.unwrap_or_else(|| (id, new_key()));
                self.action.correction = Some((of, key.clone()));
                Request::Correct(id, revision, key)
            }
            _ => return,
        };
        self.action.failure = None;
        let tag = cx.tags.next(ACTION);
        self.action.pending = Some(tag);
        cx.send(Command::Invoices(tag, request));
    }

    pub(super) fn apply_action(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.action.pending != Some(tag) {
            return;
        }
        self.action.pending = None;
        match result {
            Ok(Reply::Saved(id)) => {
                let client = self.shown.as_ref().map(|shown| shown.client.clone());
                self.action.correction = None;
                self.show_record(Shown {
                    target: Target::Invoice(id),
                    client: client.unwrap_or_default(),
                });
            }
            Ok(Reply::Discarded) => {
                self.shown = None;
                self.selected = None;
                self.record.invalidate();
            }
            Ok(_) => self.action.failure = Some(Failure::BackendUnavailable),
            Err(failure) => {
                self.action.failure = Some(failure);
                if failure == Failure::Backend(BackendError::Conflict) {
                    self.record.invalidate();
                }
            }
        }
        self.list.invalidate();
    }
}
