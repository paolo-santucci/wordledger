//! The projects views: the list (V12), the confirmation (C51) and the client
//! picker. The record and the form have their own files.
// <!-- CANON GAP: V12 lists a Started date and the jobs of each project; the
// contract's list row has neither. -->

use eframe::egui;
use wl_backend_api::{
    Coded, ColumnId, Language, ProjectId, WorkStatus,
    input::{ForLanguage, RegionalFormat, format_date_time},
};

use super::model::{Intent, Model, column_id};
use super::worker::ProjectLine;
use super::{view_form, view_record};
use crate::features::{Context, Feature, Handoff, PageLayout};
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let mut intents = Vec::new();
        if self.editor.is_some() {
            view_form::show(ui, self, cx.texts, &mut intents);
        } else if self.record.is_some() {
            view_record::show(ui, self, cx.language, cx.texts, &mut intents);
        } else {
            list(ui, self, cx.language, cx.texts, &mut intents);
        }
        confirmation(ui.ctx(), self, cx.texts, &mut intents);
        let title = cx.texts.tr("projects.client.choose_title");
        if let Some(event) = self.picker.show(ui.ctx(), title, None, cx.texts) {
            intents.push(Intent::Pick(event));
        }
        if !intents.is_empty() {
            ui.ctx().request_repaint();
        }
        for intent in intents {
            self.act(intent, cx);
        }
    }

    fn invalidate(&mut self) {
        self.invalidate_reads();
    }

    fn page_layout(&self) -> PageLayout {
        if self.editor.is_some() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        Model::is_dirty(self)
    }

    fn is_saving(&self) -> bool {
        Model::is_saving(self)
    }

    fn save(&mut self, cx: &mut Context) {
        self.write(cx);
    }

    fn discard(&mut self) {
        self.discard_drafts();
    }

    fn close_editor(&mut self) {
        self.close_forms();
    }

    /// The list is on screen with nothing open over it. The route has no local
    /// search, so Ctrl+F and Esc keep their defaults.
    fn can_start_new(&self) -> bool {
        self.editor.is_none() && self.record.is_none()
    }

    fn receive(&mut self, handoff: Handoff) {
        debug_assert!(matches!(handoff, Handoff::New), "projects start new only");
        if matches!(handoff, Handoff::New) && self.can_start_new() {
            self.start_new();
        }
    }
}

/// An action as a button; `false` disables it.
pub fn action(ui: &mut egui::Ui, enabled: bool, label: &str) -> bool {
    ui.add_enabled(enabled, egui::Button::new(label)).clicked()
}

/// The C43 status in words, with its tone.
pub fn work_status(status: &Coded<WorkStatus>, texts: &'static Catalog) -> (Tone, &'static str) {
    match status.value.filter(|_| !status.needs_review) {
        Some(WorkStatus::Open) => (Tone::Neutral, texts.tr("projects.status.open")),
        Some(WorkStatus::Completed) => (Tone::Success, texts.tr("projects.status.completed")),
        Some(WorkStatus::Cancelled) => (Tone::Warning, texts.tr("projects.status.cancelled")),
        None => (Tone::Warning, texts.tr("projects.status.needs_review")),
    }
}

/// A stored date and time in the regional format; blank when there is none.
pub fn shown_date(language: Language, at: Option<wl_backend_api::CivilDateTime>) -> String {
    let format = RegionalFormat::for_language(language);
    at.map(|at| format_date_time(format, at))
        .unwrap_or_default()
}

fn list(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let create = texts.tr("projects.action.new");
    let hint = keys::hint(Shortcut::New, texts);
    if crate::widgets::button::primary(ui, create)
        .on_hover_text(hint)
        .clicked()
    {
        intents.push(Intent::New);
    }
    filters(ui, model.filter, texts, intents);
    if let Some(panel) = model.list.panel() {
        let create = (panel == Panel::NoData).then_some(create);
        match state::show(ui, panel, create, texts) {
            Some(PanelAction::Create) => intents.push(Intent::New),
            Some(PanelAction::Retry) => intents.push(Intent::Reload),
            None => {}
        }
        if panel == Panel::NoMatches {
            clear_filters(ui, texts, intents);
        }
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::MoreProjects);
    }
    projects(ui, model, language, texts, intents);
}

fn clear_filters(ui: &mut egui::Ui, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.vertical_centered(|ui| {
        // The one "Clear filters" wording the catalogs have.
        if ui.button(texts.tr("invoices.filter.clear")).clicked() {
            intents.push(Intent::Filter(None));
        }
    });
}

fn filters(
    ui: &mut egui::Ui,
    filter: Option<WorkStatus>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let options = [
        (None, "projects.filter.all"),
        (Some(WorkStatus::Open), "projects.status.open"),
        (Some(WorkStatus::Completed), "projects.status.completed"),
        (Some(WorkStatus::Cancelled), "projects.status.cancelled"),
    ];
    ui.horizontal_wrapped(|ui| {
        for (status, name) in options {
            if ui.radio(filter == status, texts.tr(name)).clicked() && filter != status {
                intents.push(Intent::Filter(status));
            }
        }
    });
}

/// A column of a list: the id of its catalogue and its title.
pub fn column(id: &str, title: &str) -> ColumnInfo {
    ColumnInfo {
        id: column_id(id),
        title: title.to_owned(),
        numeric: false,
    }
}

/// The C43 status of a project or a job as a cell.
pub fn status_cell(status: &Coded<WorkStatus>, texts: &'static Catalog) -> Cell {
    let (tone, text) = work_status(status, texts);
    Cell::status(tone, text)
}

struct ProjectRows<'a> {
    lines: &'a [ProjectLine],
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<ProjectId> for ProjectRows<'_> {
    fn len(&self) -> usize {
        self.lines.len()
    }

    fn id(&self, index: usize) -> ProjectId {
        self.lines[index].row.id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let line = &self.lines[index];
        match column.as_str() {
            "code" => Cell::text(&line.row.code),
            "name" => Cell::text(&line.row.name),
            "client" => Cell::text(&line.client_name),
            "deadline" => Cell::text(shown_date(self.language, line.row.deadline_at)),
            _ => status_cell(&line.row.status, self.texts),
        }
    }
}

fn projects(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let columns = [
        column("code", texts.tr("projects.column.code")),
        column("name", texts.tr("field.project.name")),
        column("client", texts.tr("field.project.client")),
        column("deadline", texts.tr("field.project.deadline_at")),
        column("status", texts.tr("projects.column.status")),
    ];
    let rows = ProjectRows {
        lines: model.list.rows(),
        language,
        texts,
    };
    let spec = CoreSpec {
        id_salt: "projects",
        columns: &columns,
        label: texts.tr("projects.title"),
        has_more: model.list.has_more(),
        loading: model.grid.loading_more,
        texts,
    };
    let actions = core_view::show(ui, &mut model.grid.core, &rows, &spec);
    intents.extend(actions.into_iter().filter_map(|action| match action {
        // The grid holds its own selection.
        CoreAction::Selected(_) => None,
        CoreAction::Open(id) => Some(Intent::Open(id)),
        CoreAction::More => Some(Intent::MoreProjects),
    }));
}

fn confirmation(
    ctx: &egui::Context,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(confirm) = &model.confirm else {
        return;
    };
    let args = [("name", confirm.name.as_str()), ("code", &confirm.code)];
    let title = texts.tr_args("projects.cancel.title", &args);
    let consequences = [
        texts.tr("projects.cancel.kept"),
        texts.tr("projects.cancel.final"),
    ];
    let dialog = Confirmation {
        id: "projects-confirm",
        title: &title,
        consequences: &consequences,
        accept: texts.tr("projects.cancel.accept"),
        role: crate::widgets::button::ActionRole::Destructive,
    };
    if let Some(accepted) = dialog::show(ctx, &dialog, &mut model.focus_confirm, texts) {
        intents.push(Intent::Confirm(accepted));
    }
}
