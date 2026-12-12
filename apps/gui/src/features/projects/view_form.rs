//! The form of a project (V14, V60), with the C53 comparison of a record changed
//! elsewhere.
// <!-- CANON GAP: V14/V60 name an editable project code, a PM contact and a
// Completed choice; the code is allocated by the backend, projects have no
// contact and completion is an action of the record. -->
// <!-- CANON GAP: V137 special status colours have no canon palette here; the
// colour is named in words and not painted (OQ-27). -->
// <!-- CANON GAP: C31 asks for a fixed commit bar; it scrolls with the shell's
// one scroll area. -->

use eframe::egui;
use wl_backend_api::{BackendError, FieldId, SpecialStatusView, StatusColour};

use super::form::Form;
use super::model::{Editor, Intent, Model, Target};
use super::view_record::failure_line;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::conflict::{self, Difference};
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::state;

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let offered: Vec<SpecialStatusView> = model.offered_statuses().into_iter().cloned().collect();
    let statuses_failure = model.statuses.failure();
    let Some(editor) = &mut model.editor else {
        return;
    };
    let title = match editor.target {
        Target::New => "projects.form.new",
        Target::Project { .. } => "projects.form.edit",
    };
    ui.strong(texts.tr(title));
    comparison(ui, editor, &offered, texts, intents);
    form::error_summary(ui, editor.draft.errors(), texts);
    // Field refusals are shown beside their fields.
    if let Some(error) = editor.draft.failure()
        && !matches!(error, BackendError::Validation(_))
    {
        failure_line(ui, Failure::from(error), texts);
    }
    client(ui, editor, texts, intents);
    input(ui, editor, FieldId::ProjectName, texts);
    input(ui, editor, FieldId::ProjectStartAt, texts);
    input(ui, editor, FieldId::ProjectDeadlineAt, texts);
    special_statuses(ui, editor, &offered, texts, intents);
    if let Some(failure) = statuses_failure
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Reload);
    }
    input(ui, editor, FieldId::ProjectDescription, texts);
    let (dirty, saving) = (editor.draft.is_dirty(), editor.draft.is_saving());
    intents.extend(
        form::commit_bar(ui, dirty, saving, texts).map(|commit| match commit {
            Commit::Save => Intent::Save,
            Commit::Cancel => Intent::Cancel,
        }),
    );
}

/// Chosen once, for a new project.
fn client(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let name = editor.client_name.as_deref();
    let name = name.unwrap_or_else(|| texts.tr("projects.client.none"));
    form::read_only(ui, texts.tr("field.project.client"), name);
    if editor.target != Target::New {
        return;
    }
    let choose = ui.button(texts.tr("projects.action.choose_client"));
    if editor.focus == Some(FieldId::ProjectClient) {
        editor.focus = None;
        choose.request_focus();
    }
    if choose.clicked() {
        intents.push(Intent::ChooseClient);
    }
    if let Some(reason) = editor.draft.error(FieldId::ProjectClient) {
        form::validation(ui, reason, texts);
    }
    ui.add_space(FIELD_GAP);
}

fn input(ui: &mut egui::Ui, editor: &mut Editor, id: FieldId, texts: &'static Catalog) {
    let focus = editor.focus == Some(id);
    if focus {
        editor.focus = None;
    }
    let field = Field {
        label: field_name(id, texts),
        required: id == FieldId::ProjectName,
        error: editor.draft.error(id),
        focus,
    };
    let form = editor.draft.value_mut();
    match id {
        FieldId::ProjectName => form::text(ui, field, &mut form.name, texts),
        FieldId::ProjectStartAt => form::date_time(ui, field, &mut form.start, texts),
        FieldId::ProjectDeadlineAt => form::date_time(ui, field, &mut form.deadline, texts),
        _ => form::multiline(ui, field, &mut form.description, texts),
    };
}

fn field_name(field: FieldId, texts: &'static Catalog) -> &'static str {
    // An unknown context would be returned as it is, borrowed from here.
    match field {
        FieldId::ProjectClient => texts.tr("field.project.client"),
        FieldId::ProjectName => texts.tr("field.project.name"),
        FieldId::ProjectStartAt => texts.tr("field.project.start_at"),
        FieldId::ProjectDeadlineAt => texts.tr("field.project.deadline_at"),
        FieldId::ProjectDescription => texts.tr("field.project.description"),
        FieldId::ProjectSpecialStatuses => texts.tr("field.project.special_statuses"),
        _ => "",
    }
}

/// A special status with its colour in words and whether it is archived.
pub fn status_name(status: &SpecialStatusView, texts: &'static Catalog) -> String {
    let colour = match status.colour.value {
        Some(StatusColour::Amber) => texts.tr("projects.colour.amber"),
        Some(StatusColour::Blue) => texts.tr("projects.colour.blue"),
        Some(StatusColour::Green) => texts.tr("projects.colour.green"),
        Some(StatusColour::Red) => texts.tr("projects.colour.red"),
        Some(StatusColour::Violet) => texts.tr("projects.colour.violet"),
        Some(StatusColour::Grey) => texts.tr("projects.colour.grey"),
        None => &status.colour.code,
    };
    let context = if status.archived_at.is_some() {
        "projects.special.archived"
    } else {
        "projects.special.named"
    };
    texts.tr_args(context, &[("name", &status.name), ("colour", colour)])
}

fn special_statuses(
    ui: &mut egui::Ui,
    editor: &Editor,
    offered: &[SpecialStatusView],
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.label(texts.tr("field.project.special_statuses"));
    if offered.is_empty() {
        ui.weak(texts.tr("projects.special.none"));
    }
    for status in offered {
        let mut assigned = editor.draft.value().statuses.contains(&status.id);
        if ui
            .checkbox(&mut assigned, status_name(status, texts))
            .changed()
        {
            intents.push(Intent::ToggleStatus(status.id));
        }
    }
    if let Some(reason) = editor.draft.error(FieldId::ProjectSpecialStatuses) {
        form::validation(ui, reason, texts);
    }
    ui.add_space(FIELD_GAP);
}

/// A value of the comparison in words.
fn shown(
    form: &Form,
    field: FieldId,
    offered: &[SpecialStatusView],
    texts: &'static Catalog,
) -> String {
    match field {
        FieldId::ProjectName => form.name.clone(),
        FieldId::ProjectStartAt => form.start.clone(),
        FieldId::ProjectDeadlineAt => form.deadline.clone(),
        FieldId::ProjectDescription => form.description.clone(),
        FieldId::ProjectSpecialStatuses => {
            let names: Vec<String> = offered
                .iter()
                .filter(|status| form.statuses.contains(&status.id))
                .map(|status| status_name(status, texts))
                .collect();
            names.join(", ")
        }
        _ => String::new(),
    }
}

fn comparison(
    ui: &mut egui::Ui,
    editor: &Editor,
    offered: &[SpecialStatusView],
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(conflict) = &editor.conflict else {
        return;
    };
    let Some((current, _)) = &conflict.current else {
        match conflict.failure {
            Some(failure) => failure_line(ui, failure, texts),
            None => {
                ui.spinner();
            }
        }
        return;
    };
    let draft = editor.draft.value();
    let differences: Vec<Difference> = editor
        .differing()
        .into_iter()
        .map(|field| {
            Difference::new(
                field_name(field, texts),
                shown(draft, field, offered, texts),
                shown(current, field, offered, texts),
            )
        })
        .collect();
    let resolution = conflict::show(ui, &differences, texts);
    intents.extend(resolution.map(Intent::Resolve));
}
