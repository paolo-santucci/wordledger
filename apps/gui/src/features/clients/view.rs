//! The clients views: the list (V05, V52), the confirmations (C51) and the
//! entity picker. The record and the forms have their own files.

use eframe::egui;
use wl_backend_api::{ArchivedFilter, ClientRow, Coded, PartyKind};

use super::Model;
use super::model::{Confirm, Intent};
use super::{view_form, view_record};
use crate::features::{Context, Feature};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let mut intents = Vec::new();
        ui.heading(cx.texts.tr("clients.title"));
        if self.editor.is_some() {
            view_form::show(ui, self, cx.texts, &mut intents);
        } else if self.record.is_some() {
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
    let prospect = model.filter.kind == Some(PartyKind::Prospect);
    let (kind, create) = if prospect {
        (PartyKind::Prospect, texts.tr("clients.action.new_prospect"))
    } else {
        (PartyKind::Client, texts.tr("clients.action.new_client"))
    };
    if crate::widgets::button::primary(ui, create).clicked() {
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
        let search = ui.add(crate::widgets::form::line(&mut filter.search));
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

fn grid(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = [
        Column::text(texts.tr("clients.column.code"), 120.0),
        Column::text(texts.tr("field.client.name"), 220.0),
        Column::text(texts.tr("field.client.company"), 200.0),
        Column::text(texts.tr("field.client.country"), 80.0),
        Column::text(texts.tr("clients.column.status"), 130.0),
    ];
    let rows = model.list.rows();
    let row = |index: usize| client_row(&rows[index], texts);
    let has_more = model.list.has_more();
    let selected = model.selected;
    let event = grid::show(
        ui,
        "clients",
        &columns,
        rows.len(),
        selected,
        has_more,
        row,
        texts,
    );
    intents.extend(event.map(|event| match event {
        GridEvent::Select(index) => Intent::Select(index),
        GridEvent::Open(index) => Intent::Open(rows[index].id),
        GridEvent::More => Intent::MoreClients,
    }));
}

fn client_row(client: &ClientRow, texts: &'static Catalog) -> Row {
    let (tone, status) = record_status(client.archived, client.kind.needs_review, texts);
    Row::new([
        client.code.clone(),
        client.name.clone(),
        client.company.clone().unwrap_or_default(),
        client.country.clone().unwrap_or_default(),
    ])
    .status(tone, status)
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
        Confirm::ArchiveClient { name, code, .. } => (
            texts.tr_args("clients.archive.title", &[("name", name), ("code", code)]),
            vec![texts.tr("clients.archive.client")],
            texts.tr("clients.action.archive"),
        ),
        Confirm::ArchiveContact { name, .. } => (
            texts.tr_args("clients.archive.contact_title", &[("name", name)]),
            vec![texts.tr("clients.archive.contact")],
            texts.tr("clients.action.archive"),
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
