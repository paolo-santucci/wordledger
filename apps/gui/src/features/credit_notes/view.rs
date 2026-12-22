//! The credit notes list (V21) and what every view of the module is drawn with.
//! Views draw what the model holds and return what was asked for; every figure
//! is the one the backend sent.
// <!-- CANON GAP: V21 asks for the invoice cell to open the invoice; the shared
// grid opens rows only, so it is text. CreditNoteQuery filters by client and
// status: no search, date filter, sort or export is offered. C47 asks for the
// module's own empty text; the catalogs have only the shared one. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    Amount, CivilDate, ColumnId, CreditNoteId, DocumentStatus, Language, RecordRef,
};

use super::model::{COLUMNS, Intent, Model};
use super::worker::{Line, Why};
use super::{view_form, view_record, view_review};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::amount::amount;
use crate::widgets::form::read_only;
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

/// The id salt of the list's grid.
const SALT: &str = "credit_notes";

const STATUSES: [(Option<DocumentStatus>, &str); 4] = [
    (None, "credit_notes.status.any"),
    (Some(DocumentStatus::Draft), "credit_notes.status.draft"),
    (Some(DocumentStatus::Issued), "credit_notes.status.issued"),
    (Some(DocumentStatus::Void), "credit_notes.status.void"),
];

/// What every part of a view is drawn with.
#[derive(Clone, Copy)]
pub(super) struct Page {
    pub language: Language,
    pub texts: &'static Catalog,
}

impl Page {
    pub fn field(self, ui: &mut egui::Ui, label: &'static str, value: &str) {
        read_only(ui, self.texts.tr(label), value);
    }

    pub fn money(self, figure: &Amount) -> String {
        amount(figure, self.language)
    }

    /// C32: a figure of the backend.
    pub fn amount(self, ui: &mut egui::Ui, label: &'static str, figure: &Amount) {
        self.field(ui, label, &self.money(figure));
    }

    /// An absent figure is words, never zero.
    pub fn optional(self, ui: &mut egui::Ui, label: &'static str, figure: Option<&Amount>) {
        let value = match figure {
            Some(figure) => self.money(figure),
            None => self.texts.tr("shell.value.unavailable").to_owned(),
        };
        self.field(ui, label, &value);
    }

    pub fn date(self, on: Option<CivilDate>) -> String {
        match on {
            Some(on) => format_date(RegionalFormat::for_language(self.language), on),
            None => self.texts.tr("credit_notes.value.none").to_owned(),
        }
    }

    pub fn section(self, ui: &mut egui::Ui, title: &'static str) {
        ui.add_space(SECTION_GAP);
        ui.strong(self.texts.tr(title));
    }

    /// The C74 words of a failure, with what explains it: the note to void
    /// first, or both limits of the invoice.
    pub fn failed(self, ui: &mut egui::Ui, failure: Failure, why: Option<&Why>) {
        let color = ui.visuals().error_fg_color;
        let message = failure.message(self.texts);
        ui.colored_label(color, format!("⚠ {message}"));
        if let Some(detail) = failure.detail(self.texts) {
            ui.label(detail);
        }
        match why {
            Some(Why::Later(number)) => {
                let args = [("number", number.as_str())];
                ui.label(self.texts.tr_args("credit_notes.void.later", &args));
            }
            Some(Why::Limits {
                outstanding,
                refundable_capacity,
            }) => {
                self.amount(ui, "credit_notes.field.outstanding", outstanding);
                let label = "credit_notes.field.refundable_capacity";
                self.amount(ui, label, refundable_capacity);
            }
            None => {}
        }
    }
}

pub fn status_word(status: DocumentStatus) -> &'static str {
    match status {
        DocumentStatus::Draft => "credit_notes.status.draft",
        DocumentStatus::Issued => "credit_notes.status.issued",
        DocumentStatus::Void => "credit_notes.status.void",
    }
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let page = Page {
            language: self.language(),
            texts: cx.texts,
        };
        let mut intents = Vec::new();
        if self.operation.as_ref().is_some_and(|o| o.is_issue()) {
            view_review::show(ui, self, page, &mut intents);
        } else if self.editor.is_some() {
            view_form::show(ui, self, page, &mut intents);
        } else if self.shown.is_some() {
            view_record::show(ui, self, page, &mut intents);
        } else {
            list(ui, self, page, &mut intents);
        }
        if !intents.is_empty() {
            ui.ctx().request_repaint();
        }
        for intent in intents {
            self.act(intent, cx);
        }
    }

    fn invalidate(&mut self) {
        self.drop_reads();
    }

    fn can_start_new(&self) -> bool {
        self.editor.is_none() && self.operation.is_none() && self.shown.is_none()
    }

    fn receive(&mut self, handoff: Handoff) {
        self.accept(handoff);
    }

    fn page_layout(&self) -> PageLayout {
        if self.operation.as_ref().is_some_and(|o| o.is_issue()) || self.editor.is_some() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        let operation = self.operation.as_ref();
        operation.is_some_and(|operation| operation.flow.is_dirty())
            || self.editor.as_ref().is_some_and(|editor| editor.is_dirty())
    }

    fn is_saving(&self) -> bool {
        let operation = self.operation.as_ref();
        operation.is_some_and(|operation| operation.flow.is_committing())
            || self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.is_pending())
    }

    // <!-- CANON GAP: V43 offers Save; an issue or a void cannot be committed
    // without its review, so there Save only asks for the plan and stays. -->
    fn save(&mut self, cx: &mut Context) {
        if self.operation.is_some() {
            self.send(false, cx);
        } else {
            self.save_draft(false, cx);
        }
    }

    fn discard(&mut self) {
        self.close_editor();
    }

    fn close_editor(&mut self) {
        if self.operation.take().is_some() {
            self.record.invalidate();
        } else if self.editor.take().is_some() {
            self.close_record();
        }
    }
}

/// The loaded rows as the grid reads them: the backend's own values.
struct Lines<'a> {
    lines: &'a [Line],
    page: Page,
}

impl GridRows<CreditNoteId> for Lines<'_> {
    fn len(&self) -> usize {
        self.lines.len()
    }

    fn id(&self, index: usize) -> CreditNoteId {
        CreditNoteId(self.lines[index].row.id.id)
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (page, line) = (self.page, &self.lines[index]);
        let row = &line.row;
        let named = |record: &RecordRef| {
            let name = record.number.as_ref().or(record.code.as_ref());
            name.cloned().unwrap_or_default()
        };
        let money = |figure: &Option<Amount>| match figure {
            Some(figure) => page.money(figure),
            None => page.texts.tr("credit_notes.value.none").to_owned(),
        };
        Cell::text(match column.as_str() {
            "number" => named(&row.id),
            "invoice" => named(&row.invoice),
            "client" => line.client.clone(),
            "issue_on" => page.date(row.issue_on),
            "total" => money(&row.total),
            "remaining" => money(&row.unrefunded),
            _ => {
                let tone = match row.status {
                    DocumentStatus::Void => Tone::Warning,
                    _ => Tone::Neutral,
                };
                return Cell::status(tone, page.texts.tr(status_word(row.status)));
            }
        })
    }
}

fn columns(texts: &'static Catalog) -> Vec<ColumnInfo> {
    COLUMNS
        .iter()
        .map(|&(id, ..)| {
            let title = match id {
                "number" => "credit_notes.column.credit_note",
                "invoice" => "credit_notes.field.invoice",
                "client" => "credit_notes.field.client",
                "issue_on" => "credit_notes.field.date",
                "total" => "credit_notes.field.total",
                "remaining" => "credit_notes.field.remaining",
                _ => "credit_notes.field.status",
            };
            ColumnInfo {
                id: ColumnId::new(id).expect("a fixed column id"),
                title: texts.tr(title).to_owned(),
                numeric: matches!(id, "total" | "remaining"),
            }
        })
        .collect()
}

fn list(ui: &mut egui::Ui, model: &mut Model, page: Page, intents: &mut Vec<Intent>) {
    let texts = page.texts;
    actions(ui, model, texts, intents);
    ui.horizontal_wrapped(|ui| {
        for (status, name) in STATUSES {
            if ui.radio(model.status == status, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
    });
    if let Some(panel) = model.list.panel() {
        outside_rows(ui, panel, texts, intents);
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
    rows(ui, model, page, intents);
}

fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let panel = model.list.panel();
    if panel.is_none() {
        let selected = model.selected();
        let open = egui::Button::new(texts.tr("credit_notes.open"));
        if ui.add_enabled(selected.is_some(), open).clicked()
            && let Some(id) = selected
        {
            intents.push(Intent::Open(id));
        }
    }
    // An empty list offers its one create action in the panel (C47).
    if panel != Some(Panel::NoData)
        && crate::widgets::button::primary(ui, texts.tr("credit_notes.new"))
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
    {
        intents.push(Intent::New);
    }
}

/// Loading, empty, no match and error (FR-14).
fn outside_rows(
    ui: &mut egui::Ui,
    panel: Panel,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    match state::show(ui, panel, Some(texts.tr("credit_notes.new")), texts) {
        Some(PanelAction::Retry) => intents.push(Intent::Retry),
        Some(PanelAction::Create) => intents.push(Intent::New),
        None => {}
    }
    if panel == Panel::NoMatches {
        ui.vertical_centered(|ui| {
            if ui.button(texts.tr("invoices.filter.clear")).clicked() {
                intents.push(Intent::Status(None));
            }
        });
    }
}

fn rows(ui: &mut egui::Ui, model: &mut Model, page: Page, intents: &mut Vec<Intent>) {
    let columns = columns(page.texts);
    let spec = CoreSpec {
        id_salt: SALT,
        columns: &columns,
        label: page.texts.tr("credit_notes.title"),
        has_more: model.list.has_more(),
        loading: model.paging,
        texts: page.texts,
    };
    let lines = Lines {
        lines: model.list.rows(),
        page,
    };
    let asked = core_view::show(ui, &mut model.grid, &lines, &spec);
    // The one Tab stop of the grid is named after its list.
    intents.extend(asked.into_iter().map(|action| match action {
        CoreAction::Selected(id) => Intent::Select(id),
        CoreAction::Open(id) => Intent::Open(id),
        CoreAction::More => Intent::More,
    }));
}
