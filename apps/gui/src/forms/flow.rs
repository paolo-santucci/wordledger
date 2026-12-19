//! The dry run then confirm of a definitive financial operation: the plan a
//! form holds, the request in flight and how a refusal is shown. A plan counts
//! only for the entries it was asked for, a busy store keeps it so that the
//! same commit can be sent again, and a changed record withdraws it (C53).

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    BackendError, CivilDate, Execution, FieldError, FieldId, FieldReason, Language, Plan,
    RuleViolation,
};

use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::Field;
use crate::widgets::metrics::ROW_HEIGHT;
use crate::widgets::paged::Remote;
use crate::worker::RequestTag;

pub fn refused(field: FieldId, reason: FieldReason) -> FieldError {
    FieldError { field, reason }
}

pub fn shown_date(on: CivilDate, language: Language) -> String {
    format_date(RegionalFormat::for_language(language), on)
}

/// What a form holds while it is typed.
pub trait Typed: Clone + Default + PartialEq {}

impl<E: Clone + Default + PartialEq> Typed for E {}

/// The entries of a form whose date is today until another one is typed.
pub trait Dated: Typed {
    fn on_mut(&mut self) -> &mut String;
}

/// What a reply did to a flow.
pub enum Answer {
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Planned(Box<Plan>),
    Saved,
}

/// One definitive operation: its entries, the plan they were given and the
/// request in flight.
#[derive(Default)]
pub struct Flow<E> {
    pub entries: E,
    /// The entries of an untouched form.
    baseline: E,
    /// The plan and the entries it was asked for.
    planned: Option<(E, Box<Plan>)>,
    /// The request in flight, with its entries when it is a dry run.
    pending: Option<(RequestTag, Option<E>)>,
    pub errors: Vec<FieldError>,
    pub failure: Option<Failure>,
    /// The record changed elsewhere (C53).
    pub stale: bool,
    /// The first refused field takes the focus once.
    pub focus: Option<FieldId>,
    pub today: Remote<CivilDate>,
}

impl<E: Dated> Flow<E> {
    /// Without a reply the owner types the date.
    pub fn date_today(&mut self, tag: RequestTag, today: Result<CivilDate, Failure>, to: Language) {
        if self.today.accept(tag, today)
            && let Some(&today) = self.today.value()
            && self.entries.on_mut().is_empty()
        {
            let shown = shown_date(today, to);
            self.entries.on_mut().clone_from(&shown);
            *self.baseline.on_mut() = shown;
        }
    }
}

impl<E: Typed> Flow<E> {
    /// A form opened with entries of its own, which are not yet the owner's.
    pub fn prefilled(entries: E) -> Self {
        Self {
            baseline: entries.clone(),
            entries,
            planned: None,
            pending: None,
            errors: Vec::new(),
            failure: None,
            stale: false,
            focus: None,
            today: Remote::default(),
        }
    }

    /// The same commit can no longer succeed: it is off until a new plan.
    pub fn drop_plan(&mut self) {
        self.planned = None;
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

    pub fn withdraw(&mut self) {
        self.planned = None;
        self.failure = None;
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
        self.pending = Some((tag, (!confirm).then(|| self.entries.clone())));
    }

    pub fn unreadable(&mut self, errors: Vec<FieldError>) {
        self.focus = errors.first().map(|error| error.field);
        self.errors = errors;
        self.failure = None;
    }

    /// `None` for a stale reply and for a failure, which is kept here.
    pub fn answer(
        &mut self,
        tag: RequestTag,
        result: Result<Option<Box<Plan>>, Failure>,
    ) -> Option<Answer> {
        let (_, asked) = self.pending.take_if(|(sent, _)| *sent == tag)?;
        match (result, asked) {
            (Ok(Some(plan)), Some(entries)) => {
                self.planned = Some((entries, plan.clone()));
                Some(Answer::Planned(plan))
            }
            (Ok(None), None) => Some(Answer::Saved),
            (Ok(_), _) => {
                self.failure = Some(Failure::BackendUnavailable);
                None
            }
            (Err(failure), _) => {
                self.refused(failure);
                None
            }
        }
    }

    /// Where a refusal is shown: beside its field, or as the failure. A busy
    /// store keeps the plan, so that the same commit can be sent again.
    fn refused(&mut self, failure: Failure) {
        match failure {
            Failure::Backend(BackendError::Validation(refused)) => {
                self.errors = vec![refused];
                self.focus = Some(refused.field);
            }
            Failure::Backend(BackendError::Rule(
                RuleViolation::RateRequired | RuleViolation::RateNotAllowed,
            )) => self.focus = Some(FieldId::CashRate),
            Failure::Backend(BackendError::PlanStale | BackendError::Conflict) => {
                self.planned = None;
            }
            _ => {}
        }
        self.failure = Some(failure);
    }

    pub fn error(&self, field: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    pub fn invalidate(&mut self) {
        self.planned = None;
        self.today.invalidate();
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }
}

/// What a change elsewhere does to a form that holds a plan.
pub fn outdated<E: Typed>(flow: &mut Flow<E>) -> bool {
    let changed = matches!(
        flow.failure,
        Some(Failure::Backend(
            BackendError::PlanStale | BackendError::Conflict
        ))
    );
    if changed {
        flow.stale = true;
        flow.failure = None;
    }
    changed
}

/// The C53 answer: keep the draft, or reload and drop it.
pub fn resolve<E: Typed>(flow: &mut Flow<E>, reload: bool) {
    flow.stale = false;
    if reload {
        *flow = Flow::default();
    }
}

/// The field of `id`, with its refusal and the focus it takes once.
pub fn entry<'a, E: Typed>(
    flow: &mut Flow<E>,
    id: FieldId,
    label: &'a str,
    required: bool,
) -> Field<'a> {
    let focus = flow.focus == Some(id);
    if focus {
        flow.focus = None;
    }
    Field {
        label,
        required,
        error: flow.error(id),
        focus,
    }
}

/// What a refused form says about the fields of its repeated rows.
pub struct Refused<'a> {
    pub errors: &'a [FieldError],
    pub focus: &'a mut Option<FieldId>,
}

impl Refused<'_> {
    /// The field of one row: a missing value is marked on the empty inputs
    /// only, any other refusal on the filled ones.
    pub fn field<'b>(
        &mut self,
        id: FieldId,
        label: &'b str,
        required: bool,
        text: &str,
    ) -> Field<'b> {
        let empty = text.trim().is_empty();
        let error = self
            .errors
            .iter()
            .find(|error| error.field == id)
            .map(|error| error.reason)
            .filter(|reason| (*reason == FieldReason::Required) == empty);
        let focus = error.is_some() && *self.focus == Some(id);
        if focus {
            *self.focus = None;
        }
        Field {
            label,
            required,
            error,
            focus,
        }
    }
}

/// C84: the label at the left, the figure of the backend at the right.
pub fn figure(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_HEIGHT);
        let label = ui.weak(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let value = egui::Label::new(value).selectable(true).wrap();
            ui.add(value).labelled_by(label.id);
        });
    });
}

/// The C74 words of a failure where the next action is another control.
pub fn failed(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// Which of the two commit buttons was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Plan,
    Commit,
}

/// Show the plan, then commit it: the commit names the action and is off until
/// the plan of these entries is here. Enter never accepts (C51).
pub fn commit_buttons<E: Typed>(
    ui: &mut egui::Ui,
    flow: &Flow<E>,
    plan: &'static str,
    accept: &'static str,
    texts: &'static Catalog,
) -> Option<Step> {
    let mut step = None;
    let idle = !flow.is_pending() && !flow.stale;
    if flow.is_pending() {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    if flow.plan().is_none() {
        let show = egui::Button::new(texts.tr(plan));
        if ui.add_enabled(idle, show).clicked() {
            step = Some(Step::Plan);
        }
    }
    let accept = egui::Button::new(texts.tr(accept));
    let enabled = idle && flow.plan().is_some();
    let accepted = ui.add_enabled(enabled, accept).clicked();
    if accepted && !ui.input(|input| input.key_pressed(egui::Key::Enter)) {
        step = Some(Step::Commit);
    }
    step
}
