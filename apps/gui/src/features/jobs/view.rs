//! The jobs views: the list (V01) on the shared grid, the picker and the C51
//! cancellation. The record and the form have their own files. Views draw what
//! the model holds and return what the owner asked for.
// <!-- CANON GAP: V01 billing column and the billing and project filters are
// not offered: the job row carries billing as a typed state with no catalog
// text, and the list query takes no billing or project filter yet. -->
// <!-- CANON GAP: C23 proposes a 250 ms debounce; the search applies on Enter or
// on the Search button, which keeps one query for one decision. -->
// <!-- CANON GAP: V01 "select multiple for eligible completion or invoice
// preview" has no bulk operation behind it yet, so the grid offers no bulk
// action; its export menu answers that export is not available. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date_time};
use wl_backend_api::{CivilDateTime, Coded, JobId, Language, WorkStatus};

use super::grid::{self, DateProblem, Rows};
use super::model::{Front, Intent, Notice, Panel, Pick};
use super::{Model, view_form, view_record};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout, RecordHost};
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::grid::view::{self as grid_view, DateChip, GridAction, GridSpec};
use crate::widgets::state::{self, Panel as ListState, PanelAction};
use crate::widgets::status::Tone;

/// What C23 lets the search entry take; the backend refuses more.
const SEARCH_LIMIT: usize = 256;

const STATUSES: [(Option<WorkStatus>, &str); 4] = [
    (None, "jobs.filter.any"),
    (Some(WorkStatus::Open), "jobs.status.open"),
    (Some(WorkStatus::Completed), "jobs.status.completed"),
    (Some(WorkStatus::Cancelled), "jobs.status.cancelled"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        notice(ui, self.notice, texts);
        match self.front_shown() {
            Front::Editor => view_form::show(ui, self, texts, &mut intents),
            Front::Record => view_record::show(ui, self, texts, &mut intents),
            Front::List => list(ui, self, texts, &mut intents),
        }
        cancellation(ui.ctx(), self, texts, &mut intents);
        if let Some(pick) = self.pick
            && let Some(event) = self.picker.show(ui.ctx(), title(pick, texts), None, texts)
        {
            intents.push(Intent::Picker(event));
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
        match self.front_shown() {
            Front::Editor => PageLayout::OwnScroll,
            Front::Record | Front::List => PageLayout::ShellScroll,
        }
    }

    fn is_dirty(&self) -> bool {
        self.editors.is_dirty()
    }

    fn is_saving(&self) -> bool {
        self.editors.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        if let Some(draft) = self.editors.active_id() {
            self.save_draft(draft, cx);
        }
    }

    fn discard(&mut self) {
        if let Some(draft) = self.editors.active_id() {
            self.editors.discard(draft);
        }
    }

    fn close_editor(&mut self) {
        if let Some(draft) = self.editors.active_id() {
            self.editors.close(draft);
            self.settle_front();
        }
    }

    fn records(&mut self) -> Option<&mut dyn RecordHost> {
        Some(self)
    }

    /// The list and the form, which opens one more beside itself; a record
    /// read offers no New.
    fn can_start_new(&self) -> bool {
        self.front_shown() != Front::Record && !self.editors.is_saving()
    }

    fn local_search(&self) -> Option<egui::Id> {
        (self.front_shown() == Front::List).then(search_id)
    }

    fn escape(&mut self) -> bool {
        self.front_shown() == Front::List && self.clear_local_search()
    }

    fn receive(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::New => self.start_new(),
            _ => debug_assert!(false, "unexpected hand-off for jobs"),
        }
    }
}

fn search_id() -> egui::Id {
    egui::Id::new("jobs-local-search")
}

/// Why something asked for did not happen (C50).
fn notice(ui: &mut egui::Ui, notice: Option<Notice>, texts: &'static Catalog) {
    let Some(notice) = notice else {
        return;
    };
    let (context, warn) = match notice {
        Notice::EditorsFull => ("jobs.notice.editors_full", true),
        Notice::ExportUnavailable => ("jobs.notice.export", false),
    };
    if warn {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, format!("⚠ {}", texts.tr(context)));
    } else {
        ui.weak(texts.tr(context));
    }
}

fn title(pick: Pick, texts: &'static Catalog) -> &'static str {
    texts.tr(match pick {
        Pick::Filter | Pick::Client => "field.job.client",
        Pick::Project | Pick::Move => "field.job.project",
        Pick::Contact => "field.job.contact",
    })
}

/// The C43 words of a work status; an unknown one needs review.
pub fn status_text(status: &Coded<WorkStatus>, texts: &'static Catalog) -> (Tone, String) {
    match status.value.filter(|_| !status.needs_review) {
        Some(WorkStatus::Open) => (Tone::Neutral, texts.tr("jobs.status.open").to_owned()),
        Some(WorkStatus::Completed) => {
            (Tone::Success, texts.tr("jobs.status.completed").to_owned())
        }
        Some(WorkStatus::Cancelled) => {
            (Tone::Warning, texts.tr("jobs.status.cancelled").to_owned())
        }
        None => {
            let args = [("code", status.code.as_str())];
            (
                Tone::Warning,
                texts.tr_args("jobs.status.needs_review", &args),
            )
        }
    }
}

pub fn when(at: Option<CivilDateTime>, language: Language) -> String {
    let format = RegionalFormat::for_language(language);
    at.map(|at| format_date_time(format, at))
        .unwrap_or_default()
}

fn list(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    actions(ui, model, texts, intents);
    filters(ui, model, texts, intents);
    search(ui, model, texts, intents);
    table(ui, model, texts, intents);
    if let Some(panel) = model.list.panel() {
        let create = Some(texts.tr("jobs.new"));
        match state::show(ui, panel, create, texts) {
            Some(PanelAction::Create) => intents.push(Intent::New),
            Some(PanelAction::Retry) => intents.push(Intent::Retry),
            None => {}
        }
    } else if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
}

fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let selection = model.browse.grid.selection();
    let only: Option<JobId> = selection
        .ids()
        .next()
        .copied()
        .filter(|_| selection.len() == 1);
    ui.horizontal_wrapped(|ui| {
        let new = crate::widgets::button::primary(ui, texts.tr("jobs.new"));
        if new
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
        {
            intents.push(Intent::New);
        }
        if let Some(id) = only
            && ui.button(texts.tr("jobs.open")).clicked()
        {
            intents.push(Intent::Open(id));
        }
    });
}

fn filters(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        for (status, name) in STATUSES {
            let chosen = model.browse.query().status == status;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let client = model.browse.client.as_ref();
        if ui
            .radio(client.is_none(), texts.tr("jobs.filter.all_clients"))
            .clicked()
        {
            intents.push(Intent::AllClients);
        }
        let label = match client {
            Some((_, name)) => texts.tr_args("jobs.filter.of_client", &[("client", name)]),
            None => texts.tr("jobs.filter.client").to_owned(),
        };
        if ui.radio(client.is_some(), label).clicked() {
            intents.push(Intent::Choose(Pick::Filter));
        }
    });
}

/// C23: a persistent label, the entry, and what it asks for or clears.
fn search(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(texts.tr("jobs.search"));
        let entry = crate::widgets::form::line(&mut model.browse.search)
            .id(search_id())
            .char_limit(SEARCH_LIMIT);
        let hint = keys::hint(Shortcut::LocalSearch, texts);
        let entry = ui.add(entry).labelled_by(label.id).on_hover_text(hint);
        let by_enter = entry.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui.button(texts.tr("jobs.search.apply")).clicked() || by_enter {
            intents.push(Intent::Search);
        }
        if ui.button(texts.tr("jobs.search.clear")).clicked() {
            intents.push(Intent::ClearSearch);
        }
    });
    if model.browse.search_refused {
        let color = ui.visuals().error_fg_color;
        ui.colored_label(color, format!("⚠ {}", texts.tr("jobs.search.invalid")));
    }
}

/// The grid (C38 to C42, C73) over the rows the backend ordered. It stays
/// drawn while a page is on its way, so that the header keeps the focus.
fn table(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let language = model.language();
    let infos = grid::infos(texts);
    let dates = model.browse.dates_text(language);
    let problem = model.browse.date_problem.map(|problem| match problem {
        DateProblem::Malformed => texts.tr("jobs.date.malformed"),
        DateProblem::Inverted => texts.tr("jobs.date.inverted"),
    });
    let spec = GridSpec {
        id_salt: "jobs",
        columns: &infos,
        has_more: model.list.has_more(),
        loading: matches!(model.list.panel(), Some(ListState::Loading)),
        date: Some(DateChip {
            field: texts.tr("field.job.deadline_at"),
            shown: dates.as_deref(),
            error: problem,
        }),
        bulk: &[],
        texts,
    };
    let group = model.browse.grid.group().cloned();
    let rows = Rows {
        rows: model.list.rows(),
        language,
        texts,
        group: group.as_ref(),
    };
    let found = grid_view::show(ui, &mut model.browse.grid, &rows, &spec);
    intents.extend(found.into_iter().filter_map(|action| match action {
        GridAction::Query(_) => Some(Intent::Requery),
        GridAction::Open(id) => Some(Intent::Open(id)),
        GridAction::More => Some(Intent::More),
        GridAction::Export(_) => Some(Intent::Export),
        GridAction::DateRange(typed) => Some(Intent::Dates(typed)),
        GridAction::Bulk(_) => None,
    }));
}

/// C51: cancelling keeps the record and cannot be undone in M3.
fn cancellation(
    ctx: &egui::Context,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(Panel::Cancel { focus }) = &mut model.panel else {
        return;
    };
    let code = model.record.value().map(|record| record.job.code.as_str());
    let title = texts.tr_args("jobs.cancel.title", &[("code", code.unwrap_or_default())]);
    let dialog = Confirmation {
        id: "jobs-cancel",
        title: &title,
        consequences: &[texts.tr("jobs.cancel.body")],
        accept: texts.tr("jobs.cancel_accept"),
        role: crate::widgets::button::ActionRole::Destructive,
    };
    if let Some(accepted) = dialog::show(ctx, &dialog, focus, texts) {
        intents.push(Intent::ConfirmCancel(accepted));
    }
}
