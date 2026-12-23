//! The quotes views: the list (V15) and the picker. The record with its V74
//! review and the forms have their own files. Views draw what the model holds
//! and return what the owner asked for.
// <!-- CANON GAP: V15 sent and deadline columns, date filters, columns and
// export have no M3 data; QuoteRow does not say whether a quote was converted,
// so the list shows its status and the record says so. -->

use eframe::egui;
use wl_backend_api::{Coded, Language, QuoteStatus};

use super::model::{Intent, Pick};
use super::worker::Listed;
use super::{Model, view_form, view_record};
use crate::features::catalog::editing::EditIntent;
use crate::features::{Context, Feature, PageLayout};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status::Tone;

const STATUSES: [(Option<QuoteStatus>, &str); 6] = [
    (None, "quotes.status.any"),
    (Some(QuoteStatus::Unknown), "quotes.status.unknown"),
    (Some(QuoteStatus::Received), "quotes.status.received"),
    (Some(QuoteStatus::Corrected), "quotes.status.corrected"),
    (Some(QuoteStatus::Accepted), "quotes.status.accepted"),
    (Some(QuoteStatus::Rejected), "quotes.status.rejected"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        if self.item.is_some() {
            view_form::item(ui, self, texts, &mut intents);
        } else if self.edit.open.is_some() {
            view_form::show(ui, self, texts, &mut intents);
        } else if self.shown.is_some() {
            view_record::show(ui, self, texts, &mut intents);
        } else {
            list(ui, self, texts, &mut intents);
        }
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
        if self.item.is_some() || self.edit.open.is_some() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        Model::is_dirty(self)
    }

    fn is_saving(&self) -> bool {
        self.edit.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        self.act(Intent::Editor(EditIntent::Save), cx);
    }

    fn discard(&mut self) {
        self.item = None;
        self.edit.discard();
    }

    fn close_editor(&mut self) {
        self.item = None;
        self.edit.close();
    }
}

fn title(pick: Pick, texts: &'static Catalog) -> &'static str {
    texts.tr(match pick {
        Pick::Filter | Pick::Client => "field.quote.client",
        Pick::Contact => "field.quote.contact",
    })
}

/// The C43 words of a quote status; an unknown one needs review.
pub fn status_text(status: &Coded<QuoteStatus>, texts: &'static Catalog) -> (Tone, String) {
    let known = status.value.filter(|_| !status.needs_review);
    let found = STATUSES.iter().find(|(value, _)| *value == known);
    match found.filter(|_| known.is_some()) {
        Some((_, name)) => (Tone::Neutral, texts.tr(name).to_owned()),
        None => {
            let args = [("code", status.code.as_str())];
            let text = texts.tr_args("quotes.status.needs_review", &args);
            (Tone::Warning, text)
        }
    }
}

/// An amount of the backend; an unknown currency has none to show.
pub fn amount(amount: &str, currency: &str, language: Language, texts: &'static Catalog) -> String {
    if amount.is_empty() {
        return texts.tr("shell.value.unavailable").to_owned();
    }
    format!("{} {currency}", localized(language, amount))
}

fn list(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    actions(ui, model, texts, intents);
    filters(ui, model, texts, intents);
    if let Some(panel) = model.list.panel() {
        let create = Some(texts.tr("quotes.new"));
        match state::show(ui, panel, create, texts) {
            Some(PanelAction::Create) => intents.push(Intent::New),
            Some(PanelAction::Retry) => intents.push(Intent::Retry),
            None => {}
        }
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
    table(ui, model, texts, intents);
}

fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let selected = model
        .selected
        .and_then(|index| model.list.rows().get(index));
    ui.horizontal_wrapped(|ui| {
        if crate::widgets::button::primary(ui, texts.tr("quotes.new")).clicked() {
            intents.push(Intent::New);
        }
        if let Some(listed) = selected
            && ui.button(texts.tr("quotes.open")).clicked()
        {
            intents.push(Intent::Open(listed.row.id));
        }
    });
}

fn filters(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        for (status, name) in STATUSES {
            let chosen = model.filter.status == status;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let client = model.filter.client.as_ref();
        let all = texts.tr("quotes.filter.all_clients");
        if ui.radio(client.is_none(), all).clicked() {
            intents.push(Intent::AllClients);
        }
        let label = match client {
            Some((_, name)) => texts.tr_args("quotes.filter.of_client", &[("client", name)]),
            None => texts.tr("quotes.filter.client").to_owned(),
        };
        if ui.radio(client.is_some(), label).clicked() {
            intents.push(Intent::Choose(Pick::Filter));
        }
    });
}

fn table(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = [
        Column::text(texts.tr("quotes.column.code"), 120.0),
        Column::text(texts.tr("field.quote.title"), 220.0),
        Column::text(texts.tr("field.quote.client"), 200.0),
        Column::number(texts.tr("quotes.total"), 120.0),
        Column::text(texts.tr("field.quote.status"), 160.0),
    ];
    let rows = model.list.rows();
    let row = |index: usize| quote_row(&rows[index], model.language(), texts);
    let event = grid::show(
        ui,
        "quotes",
        &columns,
        rows.len(),
        model.selected,
        model.list.has_more(),
        row,
        texts,
    );
    intents.extend(event.map(|event| match event {
        GridEvent::Select(index) => Intent::Select(index),
        GridEvent::Open(index) => Intent::Open(rows[index].row.id),
        GridEvent::More => Intent::More,
    }));
}

fn quote_row(listed: &Listed, language: Language, texts: &'static Catalog) -> Row {
    let quote = &listed.row;
    let (tone, status) = status_text(&quote.status, texts);
    Row::new([
        quote.code.clone(),
        quote.title.clone(),
        listed.client.clone(),
        amount(&quote.total.amount, &quote.total.currency, language, texts),
    ])
    .status(tone, status)
}
