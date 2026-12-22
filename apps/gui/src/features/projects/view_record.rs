//! The record of a project (V13) with its jobs and its lifecycle actions. Every
//! value shown is the one the backend returned.
// <!-- CANON GAP: V13 names a PM contact, files, notes and calendar entries; M3
// projects have none of them. -->
// <!-- CANON GAP: C20 requires an explicit "Now" shortcut; M3 has no local
// time-zone source without a new dependency (OQ-24). -->

use eframe::egui;
use wl_backend_api::{BackendError, ColumnId, FieldId, JobId, JobRow, Language};

use super::model::{Completion, Intent, Model, Record};
use super::view::{action, column, shown_date, status_cell, work_status};
use super::worker::ProjectRecord;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Field};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, GridRows};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::{special_status, status};

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let code = model.project().map(|record| record.view.code.clone());
    let allowed = model.actions().complete;
    if let Some(completion) = &mut model.completion {
        // Leaving goes through the prompt, so that the guard sees what was typed.
        let code = code.unwrap_or_default();
        prompt(ui, completion, allowed, &code, texts, intents);
    } else if ui.button(texts.tr("projects.action.back")).clicked() {
        intents.push(Intent::CloseRecord);
    }
    let Some(record) = &model.record else {
        return;
    };
    let Some(project) = record.project.value() else {
        let failure = record.project.failure();
        let panel = failure.map_or(Panel::Loading, Panel::Error);
        if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
            intents.push(Intent::Reload);
        }
        return;
    };
    heading(ui, project, texts);
    if model.completion.is_none() {
        actions(ui, model, project, texts, intents);
    }
    details(ui, model, project, language, texts, intents);
    ui.add_space(SECTION_GAP);
    if let Some(record) = &mut model.record {
        jobs(ui, record, language, texts, intents);
    }
}

/// The completion date, typed and sent without leaving the record.
fn prompt(
    ui: &mut egui::Ui,
    completion: &mut Completion,
    allowed: bool,
    code: &str,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.strong(texts.tr_args("projects.completion.title", &[("code", code)]));
    if let Some(error) = completion.draft.failure()
        && !matches!(error, BackendError::Validation(_))
    {
        failure_line(ui, Failure::from(error), texts);
    }
    let field = Field {
        label: texts.tr("field.project.completed_at"),
        required: true,
        error: completion.draft.error(FieldId::ProjectCompletedAt),
        focus: std::mem::take(&mut completion.focus),
    };
    form::date_time(ui, field, completion.draft.value_mut(), texts);
    let saving = completion.draft.is_saving();
    ui.horizontal_wrapped(|ui| {
        if action(
            ui,
            allowed && !saving,
            texts.tr("projects.action.confirm_completion"),
        ) {
            intents.push(Intent::Complete);
        }
        if ui
            .button(texts.tr("projects.action.close_completion"))
            .clicked()
        {
            intents.push(Intent::CloseCompletion);
        }
        if saving {
            ui.spinner();
        }
    });
    ui.separator();
}

fn heading(ui: &mut egui::Ui, project: &ProjectRecord, texts: &'static Catalog) {
    let view = &project.view;
    ui.strong(format!("{} · {}", view.code, view.name));
    let (tone, text) = work_status(&view.status, texts);
    status::label(ui, tone, text);
}

/// All four stay visible; what the status does not allow is disabled and says
/// why.
fn actions(
    ui: &mut egui::Ui,
    model: &Model,
    project: &ProjectRecord,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let allowed = model.actions();
    let idle = !model.is_busy();
    let buttons = [
        (allowed.edit, "projects.action.edit", Intent::Edit),
        (
            allowed.complete,
            "projects.action.complete",
            Intent::AskComplete,
        ),
        (allowed.reopen, "projects.action.reopen", Intent::Reopen),
        (allowed.cancel, "projects.action.cancel", Intent::AskCancel),
    ];
    ui.horizontal_wrapped(|ui| {
        for (enabled, label, intent) in buttons {
            let enabled = enabled && idle;
            // Cancelling ends the project: C12 (FR-27).
            let clicked = if matches!(intent, Intent::AskCancel) {
                button::add(ui, ActionRole::Destructive, enabled, texts.tr(label)).clicked()
            } else {
                action(ui, enabled, texts.tr(label))
            };
            if clicked {
                intents.push(intent);
            }
        }
        if !idle {
            ui.spinner();
        }
    });
    let status = &project.view.status;
    let locked = if !allowed.edit && status.needs_review {
        Some("projects.locked.unknown")
    } else if !allowed.edit {
        Some("projects.locked.cancelled")
    } else if allowed.reopen {
        Some("projects.locked.completed")
    } else {
        None
    };
    if let Some(reason) = locked {
        ui.weak(texts.tr(reason));
    }
    if let Some(failure) = model.failure {
        failure_line(ui, failure, texts);
    }
}

pub fn failure_line(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.colored_label(color, detail);
    }
}

fn details(
    ui: &mut egui::Ui,
    model: &Model,
    project: &ProjectRecord,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let view = &project.view;
    let absent = texts.tr("projects.value.none");
    let or_absent = |text: String| {
        if text.is_empty() {
            absent.to_owned()
        } else {
            text
        }
    };
    let assigned: Vec<String> = view
        .special_statuses
        .iter()
        .map(|&id| {
            let known = model.statuses.value().into_iter().flatten();
            let found = known.into_iter().find(|status| status.id == id);
            let unread = || match model.statuses.is_loading() {
                true => texts.tr("shell.state.loading").to_owned(),
                false => id.0.to_string(),
            };
            found.map_or_else(unread, |status| special_status::name(status, texts))
        })
        .collect();
    let values = [
        ("field.project.client", project.client_name.clone()),
        (
            "field.project.start_at",
            shown_date(language, view.start_at),
        ),
        (
            "field.project.deadline_at",
            shown_date(language, view.deadline_at),
        ),
        (
            "field.project.completed_at",
            shown_date(language, view.completed_at),
        ),
        ("field.project.special_statuses", assigned.join("\n")),
        (
            "field.project.description",
            view.description.clone().unwrap_or_default(),
        ),
    ];
    for (label, value) in values {
        form::read_only(ui, texts.tr(label), &or_absent(value));
    }
    if let Some(failure) = model.statuses.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Reload);
    }
}

/// The jobs of the open project only: the query names it.
struct JobRows<'a> {
    jobs: &'a [JobRow],
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<JobId> for JobRows<'_> {
    fn len(&self) -> usize {
        self.jobs.len()
    }

    fn id(&self, index: usize) -> JobId {
        self.jobs[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let job = &self.jobs[index];
        match column.as_str() {
            "code" => Cell::text(&job.code),
            "name" => Cell::text(&job.name),
            "deadline" => Cell::text(shown_date(self.language, job.deadline_at)),
            _ => status_cell(&job.status, self.texts),
        }
    }
}

fn jobs(
    ui: &mut egui::Ui,
    record: &mut Record,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.heading(texts.tr("projects.jobs.title"));
    if let Some(panel) = record.jobs.panel() {
        if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
            intents.push(Intent::Reload);
        }
        return;
    }
    if let Some(failure) = record.jobs.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::MoreJobs);
    }
    let columns = [
        column("code", texts.tr("projects.column.code")),
        column("name", texts.tr("field.job.name")),
        column("deadline", texts.tr("field.job.deadline_at")),
        column("status", texts.tr("projects.column.status")),
    ];
    let rows = JobRows {
        jobs: record.jobs.rows(),
        language,
        texts,
    };
    let spec = CoreSpec {
        id_salt: "project-jobs",
        columns: &columns,
        label: texts.tr("projects.jobs.title"),
        has_more: record.jobs.has_more(),
        loading: record.grid.loading_more,
        texts,
    };
    let actions = core_view::show(ui, &mut record.grid.core, &rows, &spec);
    intents.extend(actions.into_iter().filter_map(|action| match action {
        CoreAction::Selected(_) => None,
        CoreAction::Open(job) => Some(Intent::SelectJob(job)),
        CoreAction::More => Some(Intent::MoreJobs),
    }));
}
