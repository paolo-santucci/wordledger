//! The clients views: the list (V05, V52), the confirmations (C51) and the
//! entity picker. The record and the forms have their own files.

use eframe::egui;
use wl_backend_api::{ArchivedFilter, Coded, PartyKind};

use super::Model;
use super::grid::{ClientRows, client_columns};
use super::model::{Confirm, Intent};
use super::{view_form, view_record};
use crate::features::{Context, Feature, Handoff, PageLayout};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

/// The C23 local search, which Ctrl+F focuses.
const SEARCH: &str = "clients-search";

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let mut intents = Vec::new();
        if self.editor.is_some() {
            view_form::show(ui, self, cx.texts, &mut intents);
        } else if self.record.is_some() {
            if let Some(toast) = &mut self.undo
                && let Some(event) = crate::widgets::undo::show(ui, toast, cx.texts)
            {
                intents.push(Intent::Undo(event));
            }
            view_record::show(ui, self, cx.language, cx.texts, &mut intents);
        } else {
            list(ui, self, cx.texts, &mut intents);
        }
        confirmation(ui.ctx(), self, cx.texts, &mut intents);
        let title = cx.texts.tr("clients.pm.title");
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
        self.editor.as_ref().is_some_and(|editor| editor.is_dirty())
    }

    fn is_saving(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| editor.draft.is_saving())
    }

    fn save(&mut self, cx: &mut Context) {
        self.write(cx);
    }

    fn discard(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.draft.discard();
            editor.conflict = None;
        }
    }

    fn close_editor(&mut self) {
        self.editor = None;
    }

    fn can_start_new(&self) -> bool {
        self.shows_list() && self.confirm.is_none() && !self.is_busy()
    }

    fn local_search(&self) -> Option<egui::Id> {
        self.shows_list().then(|| egui::Id::new(SEARCH))
    }

    fn escape(&mut self) -> bool {
        if !self.shows_list() || self.filter.search.is_empty() {
            return false;
        }
        self.filter.search.clear();
        // The next frame reads the list again, with the other filters.
        self.list.invalidate();
        true
    }

    fn receive(&mut self, handoff: Handoff) {
        if matches!(handoff, Handoff::New) && self.can_start_new() {
            self.start_new(new_kind(self.filter.kind));
        }
    }
}

impl Model {
    fn shows_list(&self) -> bool {
        self.record.is_none() && self.editor.is_none()
    }
}

/// What New creates on the list filtered to this kind.
fn new_kind(filter: Option<PartyKind>) -> PartyKind {
    match filter {
        Some(PartyKind::Prospect) => PartyKind::Prospect,
        _ => PartyKind::Client,
    }
}

/// An action as a button; `false` disables it.
pub fn action(ui: &mut egui::Ui, enabled: bool, label: &str) -> bool {
    ui.add_enabled(enabled, egui::Button::new(label)).clicked()
}

pub fn failure_line(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.colored_label(color, detail);
    }
}

/// The C43 status of a record: archived, needing review or active.
pub fn record_status(
    archived: bool,
    needs_review: bool,
    texts: &'static Catalog,
) -> (Tone, &'static str) {
    if needs_review {
        (Tone::Warning, texts.tr("clients.status.needs_review"))
    } else if archived {
        (Tone::Warning, texts.tr("clients.status.archived"))
    } else {
        (Tone::Neutral, texts.tr("clients.status.active"))
    }
}

/// A stored code in words; an unknown one stays as stored.
pub fn coded<T>(coded: &Coded<T>, names: &[(&str, &str)], texts: &'static Catalog) -> String {
    let name = names.iter().find(|(code, _)| *code == coded.code);
    match name {
        Some((_, name)) if !coded.needs_review => texts.tr(name).to_owned(),
        _ => {
            let review = texts.tr("clients.status.needs_review");
            format!("{} ({review})", coded.code)
        }
    }
}

fn list(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let kind = new_kind(model.filter.kind);
    let create = match kind {
        PartyKind::Prospect => texts.tr("clients.action.new_prospect"),
        PartyKind::Client => texts.tr("clients.action.new_client"),
    };
    let button = crate::widgets::button::primary(ui, create);
    if button
        .on_hover_text(keys::hint(Shortcut::New, texts))
        .clicked()
    {
        intents.push(Intent::NewClient(kind));
    }
    filters(ui, model, texts, intents);
    if let Some(panel) = model.list.panel() {
        let create = (panel == Panel::NoData).then_some(create);
        match state::show(ui, panel, create, texts) {
            Some(PanelAction::Create) => intents.push(Intent::NewClient(kind)),
            Some(PanelAction::Retry) => intents.push(Intent::Reload),
            None => {}
        }
        if panel == Panel::NoMatches {
            let clear = ui.vertical_centered(|ui| ui.button(texts.tr("invoices.filter.clear")));
            if clear.inner.clicked() {
                intents.push(Intent::ClearFilters);
            }
        }
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::MoreClients);
    }
    grid(ui, model, texts, intents);
}

fn filters(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let filter = &mut model.filter;
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(texts.tr("clients.search"));
        let field = crate::widgets::form::line(&mut filter.search).id(egui::Id::new(SEARCH));
        let search = ui
            .add(field)
            .on_hover_text(keys::hint(Shortcut::LocalSearch, texts));
        changed |= search.labelled_by(label.id).changed();
    });
    ui.horizontal_wrapped(|ui| {
        let kinds = [
            (None, "clients.filter.all"),
            (Some(PartyKind::Client), "clients.filter.clients"),
            (Some(PartyKind::Prospect), "clients.filter.prospects"),
        ];
        for (kind, name) in kinds {
            changed |= ui
                .radio_value(&mut filter.kind, kind, texts.tr(name))
                .changed();
        }
        ui.separator();
        let archived = [
            (ArchivedFilter::Active, "clients.filter.active"),
            (ArchivedFilter::Archived, "clients.filter.archived"),
            (ArchivedFilter::All, "clients.filter.any"),
        ];
        for (value, name) in archived {
            changed |= ui
                .radio_value(&mut filter.archived, value, texts.tr(name))
                .changed();
        }
    });
    if changed {
        intents.push(Intent::Search);
    }
}

fn grid(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = client_columns(texts);
    let rows = ClientRows {
        rows: model.list.rows(),
        texts,
    };
    let spec = CoreSpec {
        id_salt: "clients",
        columns: &columns,
        label: texts.tr("clients.title"),
        has_more: model.list.has_more(),
        loading: false,
        texts,
    };
    let actions = core_view::show(ui, &mut model.grid, &rows, &spec);
    intents.extend(actions.into_iter().map(|action| match action {
        CoreAction::Selected(id) => Intent::Select(id),
        CoreAction::Open(id) => Intent::Open(id),
        CoreAction::More => Intent::MoreClients,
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
    let (title, consequences, accept) = match confirm {
        Confirm::Convert { name, code, .. } => (
            texts.tr_args("clients.convert.title", &[("name", name), ("code", code)]),
            vec![
                texts.tr("clients.convert.identity"),
                texts.tr("clients.convert.history"),
            ],
            texts.tr("clients.action.convert"),
        ),
    };
    let dialog = Confirmation {
        id: "clients-confirm",
        title: &title,
        consequences: &consequences,
        accept,
        role: crate::widgets::button::ActionRole::Primary,
    };
    if let Some(accepted) = dialog::show(ctx, &dialog, &mut model.focus_confirm, texts) {
        intents.push(Intent::Confirm(accepted));
    }
}
