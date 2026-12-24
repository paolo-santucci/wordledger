//! The job form (V03, V04) in the canon order: context, work and pricing, then
//! the timeline and notes.
// <!-- CANON GAP: C19 has no search for services in the M3 contract, so service
// group and service are finite choices. The V03 "Completed" controls are the
// completion action of the record. -->

use std::cell::RefCell;

use eframe::egui;
use wl_backend_api::{
    BackendError, Coded, FieldError, FieldId, RuleViolation, ServiceId, WorkStatus,
};

use super::Model;
use super::fields::{EditorField, first_refused};
use super::form::{JobForm, needs_review};
use super::model::{Intent, Pick};
use super::view::status_text;
use super::view_record::stored_pricing;
use super::worker::Refs;
use crate::features::catalog::editing;
use crate::forms::pricing_editor::{Entry, localized};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::conflict;
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::special_status;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

/// The errors of the form and the one field that takes the focus.
struct Marks {
    errors: Vec<FieldError>,
    focus: Option<FieldId>,
}

impl Marks {
    fn field<'a>(&self, label: &'a str, id: FieldId, required: bool) -> Field<'a> {
        let error = self.errors.iter().find(|error| error.field == id);
        Field {
            label,
            required,
            error: error.map(|error| error.reason),
            focus: self.focus == Some(id),
        }
    }
}

/// The rules that are about the project of the job (V75).
fn project_rule(failure: Option<Failure>) -> bool {
    use RuleViolation as R;
    matches!(
        failure,
        Some(Failure::Backend(BackendError::Rule(
            R::ModeForbidsProject
                | R::ModeForbidsProjectJob
                | R::ModeRequiresProject
                | R::ModeForbidsDetach
        )))
    )
}

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(draft) = model.editors.active_id() else {
        return;
    };
    let take = model.editors.take_focus(draft);
    let failure = model.editors.failure(draft);
    let Some(open) = model.editors.active() else {
        return;
    };
    let errors = open.draft().errors().to_vec();
    let (new, marked) = (open.record().is_none(), open.is_marked());
    let initial = if new {
        FieldId::JobClient
    } else {
        FieldId::JobName
    };
    let first = if project_rule(failure) {
        FieldId::JobProject
    } else {
        first_refused(&errors).unwrap_or(initial)
    };
    let marks = Marks {
        errors,
        focus: take.then_some(first),
    };
    let state = RefCell::new((&mut *model, &mut *intents));
    form::editor(
        ui,
        egui::Id::new("job-form"),
        |ui| {
            let mut shared = state.borrow_mut();
            let (model, intents) = &mut *shared;
            heading(ui, (new, marked), &marks, model, texts, intents);
            intents.extend(messages(ui, model, texts));
            drop(shared);
            // The two columns are drawn one after the other.
            form::columns(
                ui,
                |ui| {
                    let mut shared = state.borrow_mut();
                    let (model, intents) = &mut *shared;
                    context(ui, model, &marks, texts, intents);
                    work(ui, model, &marks, texts, intents);
                },
                |ui| {
                    let mut shared = state.borrow_mut();
                    let (model, intents) = &mut *shared;
                    timeline(ui, model, &marks, texts);
                    special_statuses(ui, model, &marks, texts, intents);
                    folder_access(ui, model, texts, intents);
                },
            );
        },
        |ui| {
            let mut shared = state.borrow_mut();
            let (model, intents) = &mut *shared;
            intents.extend(bar(ui, model, texts));
        },
    );
}

/// Back, the title and what is wrong with the form as a whole.
fn heading(
    ui: &mut egui::Ui,
    (new, marked): (bool, bool),
    marks: &Marks,
    model: &Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if ui.button(texts.tr("jobs.back")).clicked() {
        intents.push(Intent::Back);
    }
    ui.strong(texts.tr(if new {
        "jobs.form.new"
    } else {
        "jobs.form.edit"
    }));
    if marked {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(
            color,
            format!("⚠ {}", texts.tr("shell.record.dataset_refused")),
        );
    }
    form::error_summary(ui, &marks.errors, texts);
    if let Some(failure) = model.refs.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Retry);
    }
}

/// The failure and the comparison with the job as it is now (C53, C74). They
/// scroll with the fields, so the commit bar stays in view.
fn messages(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let open = model.editors.active()?;
    if let Some(failure) = model.editors.failure(open.id()) {
        let color = ui.visuals().error_fg_color;
        ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
        if let Some(detail) = failure.detail(texts) {
            ui.label(detail);
        }
    }
    let compared = open
        .conflict()
        .filter(|found| found.current_revision().is_some());
    compared
        .and_then(|found| conflict::show_record(ui, open.title(), found.differences(), texts))
        .map(Intent::Resolve)
}

/// The commit bar (C31): Save, also Ctrl+S, and Cancel rightmost.
fn bar(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let draft = model.editors.active()?.draft();
    let commit = form::commit_bar(ui, draft.is_dirty(), draft.is_saving(), texts);
    commit.map(|commit| match commit {
        Commit::Save => Intent::Save,
        Commit::Cancel => Intent::CancelEdit,
    })
}

/// A C19 field: the chosen name and the actions that change it.
fn picked(
    ui: &mut egui::Ui,
    field: Field,
    name: Option<&str>,
    (choose, pick): (&str, Pick),
    clear: Option<(&str, Intent)>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let label = if field.required {
        texts.tr_args("shell.field.required", &[("label", field.label)])
    } else {
        field.label.to_owned()
    };
    form::read_only(ui, &label, name.unwrap_or(texts.tr("jobs.value.none")));
    ui.horizontal_wrapped(|ui| {
        let button = ui.button(texts.tr(choose));
        if field.focus {
            button.request_focus();
        }
        if button.clicked() {
            intents.push(Intent::Choose(pick));
        }
        if let Some((label, intent)) = clear
            && name.is_some()
            && ui.button(texts.tr(label)).clicked()
        {
            intents.push(intent);
        }
    });
    if let Some(reason) = field.error {
        form::validation(ui, reason, texts);
    }
}

/// Client, project and contact, then the references of the client.
fn context(
    ui: &mut egui::Ui,
    model: &mut Model,
    marks: &Marks,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let failure = model
        .editors
        .active_id()
        .and_then(|draft| model.editors.failure(draft));
    let Some(open) = model.editors.active_mut() else {
        return;
    };
    let value = open.draft_mut().value_mut();
    let new = value.saved.is_none();
    let client = value.client.as_ref().map(|(_, name)| name.as_str());
    let field = marks.field(texts.tr("field.job.client"), FieldId::JobClient, true);
    if new {
        let choose = ("jobs.choose_client", Pick::Client);
        picked(ui, field, client, choose, None, texts, intents);
    } else {
        form::read_only(ui, field.label, client.unwrap_or_default());
    }
    let project = value.project.as_ref().map(|(_, name)| name.as_str());
    let field = marks.field(texts.tr("field.job.project"), FieldId::JobProject, false);
    if value.client.is_none() {
        ui.weak(texts.tr("jobs.choose_client_first"));
    } else if new {
        let choose = ("jobs.choose_project", Pick::Project);
        let clear = Some(("jobs.clear_project", Intent::ClearProject));
        picked(ui, field, project, choose, clear, texts, intents);
    } else {
        let none = texts.tr("jobs.value.none");
        form::read_only(ui, field.label, project.unwrap_or(none));
    }
    if project_rule(failure)
        && let Some(detail) = failure.and_then(|failure| failure.detail(texts))
    {
        status::label(ui, Tone::Danger, detail);
    }
    if value.client.is_some() {
        let contact = value.contact.as_ref().map(|(_, name)| name.as_str());
        let field = marks.field(texts.tr("field.job.contact"), FieldId::JobContact, false);
        let choose = ("jobs.choose_contact", Pick::Contact);
        let clear = Some(("jobs.clear_contact", Intent::ClearContact));
        picked(ui, field, contact, choose, clear, texts, intents);
    }
    for (label, id, text) in [
        (
            "field.job.client_reference",
            FieldId::JobClientReference,
            &mut value.client_reference,
        ),
        (
            "field.job.po_number",
            FieldId::JobPoNumber,
            &mut value.po_number,
        ),
    ] {
        form::text(ui, marks.field(texts.tr(label), id, false), text, texts);
    }
}

/// Name, service and price.
fn work(
    ui: &mut egui::Ui,
    model: &mut Model,
    marks: &Marks,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let currency = model.currency().unwrap_or_default().to_owned();
    let language = model.language();
    let empty = Refs::default();
    let refs = model.refs.value().map_or(&empty, |refs| refs);
    let Some(open) = model.editors.active_mut() else {
        return;
    };
    let value = open.draft_mut().value_mut();
    let field = marks.field(texts.tr("field.job.name"), FieldId::JobName, true);
    form::text(ui, field, &mut value.name, texts);
    services(ui, value, refs, marks, texts);
    if !value.prices() {
        if let Some(saved) = &value.saved {
            let pricing = saved.pricing.clone();
            if ui.button(texts.tr("jobs.change_pricing")).clicked() {
                intents.push(Intent::ChangePricing);
            }
            stored_pricing(ui, &pricing, model, texts);
        }
        return;
    }
    if let Some(saved) = &value.saved {
        let total = localized(language, &saved.pricing.total.amount);
        let label = texts.tr("jobs.stored_total");
        form::derived_amount(ui, label, Some(&total), &currency, texts);
        if needs_review(&saved.pricing) {
            status::label(ui, Tone::Warning, texts.tr("jobs.pricing_needs_review"));
        }
    }
    let pricing_error = marks
        .errors
        .iter()
        .any(|error| error.field == FieldId::JobPricing);
    let refused = value.pricing.pricing(language).err();
    let refused = refused.filter(|_| pricing_error).unwrap_or_default();
    let entry = Entry {
        refused: &refused,
        focus: marks.focus == Some(FieldId::JobPricing),
        currency: &currency,
        language,
    };
    model.pricing.show(ui, &mut value.pricing, entry, texts);
}

/// C18: the active groups and services, and the one already chosen.
fn services(
    ui: &mut egui::Ui,
    value: &mut JobForm,
    refs: &Refs,
    marks: &Marks,
    texts: &'static Catalog,
) {
    let groups: Vec<_> = refs
        .groups
        .iter()
        .filter(|group| group.archived_at.is_none() || Some(group.id) == value.service_group)
        .map(|group| (group.id, group.name.as_str()))
        .collect();
    let label = texts.tr("field.job.service_group");
    let field = marks.field(label, FieldId::JobServiceGroup, false);
    let before = value.service_group;
    editing::choice(ui, field, &mut value.service_group, &groups, texts);
    let chosen_group = value.service_group;
    let in_group = |id: ServiceId| {
        let found = refs.services.iter().find(|service| service.id == id);
        found.is_some_and(|service| chosen_group.is_none_or(|group| service.group == group))
    };
    // Only a new choice of group drops the service; stored values stay.
    if chosen_group != before && value.service.is_some_and(|id| !in_group(id)) {
        value.service = None;
    }
    let services: Vec<_> = refs
        .services
        .iter()
        .filter(|service| service.archived_at.is_none() || Some(service.id) == value.service)
        .filter(|service| in_group(service.id) || Some(service.id) == value.service)
        .map(|service| (service.id, service.name.as_str()))
        .collect();
    let label = texts.tr("field.job.service");
    let field = marks.field(label, FieldId::JobService, false);
    editing::choice(ui, field, &mut value.service, &services, texts);
}

/// Assigned and deadline dates, work notes (C28) and instructions.
fn timeline(ui: &mut egui::Ui, model: &mut Model, marks: &Marks, texts: &'static Catalog) {
    let Some(open) = model.editors.active_mut() else {
        return;
    };
    let value = open.draft_mut().value_mut();
    for (label, id, text) in [
        (
            "field.job.assigned_at",
            FieldId::JobAssignedAt,
            &mut value.assigned_at,
        ),
        (
            "field.job.deadline_at",
            FieldId::JobDeadlineAt,
            &mut value.deadline_at,
        ),
    ] {
        form::date_time(ui, marks.field(texts.tr(label), id, false), text, texts);
    }
    work_status(ui, value, texts);
    for (label, id, text) in [
        (
            "field.job.work_notes",
            FieldId::JobWorkNotes,
            &mut value.work_notes,
        ),
        (
            "field.job.instructions",
            FieldId::JobInstructions,
            &mut value.instructions,
        ),
    ] {
        form::multiline(ui, marks.field(texts.tr(label), id, false), text, texts);
    }
}

/// The special statuses (FR-25); assigning one changes nothing else.
fn special_statuses(
    ui: &mut egui::Ui,
    model: &mut Model,
    marks: &Marks,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let (Some(open), Some(refs)) = (model.editors.active(), model.refs.value()) else {
        return;
    };
    let value = open.draft().value();
    let saved = value.saved.as_ref();
    let stored = saved.map_or(&[][..], |saved| &saved.form.statuses);
    let offered = refs.offered_statuses(&[stored, &value.statuses]);
    let field = marks.field(
        texts.tr("field.job.special_statuses"),
        FieldId::JobSpecialStatuses,
        false,
    );
    form::caption(ui, field.label);
    if offered.is_empty() {
        ui.weak(texts.tr("jobs.special.none"));
    }
    let toggled = special_status::checklist(ui, &offered, &value.statuses, field.focus, texts);
    intents.extend(toggled.map(Intent::ToggleStatus));
    if let Some(reason) = field.error {
        form::validation(ui, reason, texts);
    }
    ui.add_space(FIELD_GAP);
}

/// The work status, shown and not typed: completing, reopening and cancelling
/// are actions of the record, so the status never changes by saving the form.
fn work_status(ui: &mut egui::Ui, value: &JobForm, texts: &'static Catalog) {
    let label = texts.tr(EditorField::WorkStatus.label());
    let text = match &value.saved {
        Some(saved) => status_text(&saved.status, texts).1,
        None => status_text(&open_status(), texts).1,
    };
    form::read_only(ui, label, &text);
}

/// What a job that was never saved is: open.
fn open_status() -> Coded<WorkStatus> {
    Coded {
        value: Some(WorkStatus::Open),
        code: "open".to_owned(),
        needs_review: false,
    }
}

/// The way from the job to its files: the Files module lists them. A job that
/// is not saved has none yet, and says why.
// <!-- CANON GAP: V02 names folder actions enabled by domain; the files module
// cannot be asked for the folder of one job from here, so this opens the files
// module, which finds the job's files by its code. -->
fn folder_access(
    ui: &mut egui::Ui,
    model: &Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let saved = model
        .editors
        .active()
        .is_some_and(|open| open.record().is_some());
    ui.label(texts.tr(EditorField::FolderAccess.label()));
    let open = ui.add_enabled(saved, egui::Button::new(texts.tr("jobs.folder.open")));
    if saved {
        if open.clicked() {
            intents.push(Intent::OpenFolder);
        }
    } else {
        ui.weak(texts.tr("jobs.folder.save_first"));
    }
    ui.add_space(FIELD_GAP);
}
