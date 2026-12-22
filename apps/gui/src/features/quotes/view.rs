//! The quotes views: the list (V15) and the picker. The record with its V74
//! review and the forms have their own files. Views draw what the model holds
//! and return what the owner asked for.
// <!-- CANON GAP: V15 sent and deadline columns, date filters, columns and
// export have no M3 data; QuoteRow does not say whether a quote was converted,
// so the list shows its status and the record says so. -->

use eframe::egui;
use wl_backend_api::{Coded, ColumnId, Language, QuoteId, QuoteStatus};

use super::model::{COLUMNS, Intent, Pick};
use super::worker::Listed;
use super::{Model, view_form, view_record};
use crate::features::catalog::editing::EditIntent;
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::state::{self, Panel, PanelAction};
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

    fn can_start_new(&self) -> bool {
        self.is_listing() && !self.is_acting()
    }

    fn receive(&mut self, handoff: Handoff) {
        debug_assert!(matches!(handoff, Handoff::New), "quotes only start a quote");
        if matches!(handoff, Handoff::New) {
            self.start_new();
        }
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

fn list(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    actions(ui, model, texts, intents);
    filters(ui, model, texts, intents);
    if let Some(panel) = model.list.panel() {
        empty(ui, panel, texts, intents);
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
    table(ui, model, texts, intents);
}

/// Loading, empty, no match and error stand in place of the grid.
fn empty(ui: &mut egui::Ui, panel: Panel, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let create = Some(texts.tr("quotes.new"));
    match state::show(ui, panel, create, texts) {
        Some(PanelAction::Create) => intents.push(Intent::New),
        Some(PanelAction::Retry) => intents.push(Intent::Retry),
        None => {}
    }
    if panel == Panel::NoMatches {
        ui.vertical_centered(|ui| {
            if ui.button(texts.tr("invoices.filter.clear")).clicked() {
                intents.push(Intent::ClearFilters);
            }
        });
    }
}

fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let selected = model.selected();
    ui.horizontal_wrapped(|ui| {
        let new = crate::widgets::button::primary(ui, texts.tr("quotes.new"));
        if new
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
        {
            intents.push(Intent::New);
        }
        let open = egui::Button::new(texts.tr("quotes.open"));
        if ui.add_enabled(selected.is_some(), open).clicked()
            && let Some(id) = selected
        {
            intents.push(Intent::Open(id));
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

/// The loaded rows as the grid reads them; only the rows in view are formatted.
struct Rows<'a> {
    rows: &'a [Listed],
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<QuoteId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> QuoteId {
        self.rows[index].row.id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let listed = &self.rows[index];
        let quote = &listed.row;
        match column.as_str() {
            "code" => Cell::text(&quote.code),
            "title" => Cell::text(&quote.title),
            "client" => Cell::text(&listed.client),
            "total" => {
                let total = &quote.total;
                let text = amount(&total.amount, &total.currency, self.language, self.texts);
                Cell::text(text)
            }
            _ => {
                let (tone, status) = status_text(&quote.status, self.texts);
                Cell::status(tone, status)
            }
        }
    }
}

/// The column titles, in the order of [`COLUMNS`].
fn columns(texts: &'static Catalog) -> Vec<ColumnInfo> {
    let titles = [
        "quotes.column.code",
        "field.quote.title",
        "field.quote.client",
        "quotes.total",
        "field.quote.status",
    ];
    let named = COLUMNS.iter().zip(titles);
    named
        .map(|(&(id, _), title)| ColumnInfo {
            id: ColumnId::new(id).expect("a fixed column id"),
            title: texts.tr(title).to_owned(),
            numeric: id == "total",
        })
        .collect()
}

fn table(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let language = model.language();
    let columns = columns(texts);
    let spec = CoreSpec {
        id_salt: "quotes",
        columns: &columns,
        label: texts.tr("quotes.title"),
        has_more: model.list.has_more(),
        loading: model.paging,
        texts,
    };
    let rows = Rows {
        rows: model.list.rows(),
        language,
        texts,
    };
    let actions = core_view::show(ui, &mut model.grid, &rows, &spec);
    intents.extend(actions.into_iter().map(|action| match action {
        CoreAction::Selected(id) => Intent::Select(id),
        CoreAction::Open(id) => Intent::Open(id),
        CoreAction::More => Intent::More,
    }));
}
