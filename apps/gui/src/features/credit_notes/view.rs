//! The credit notes list (V21) and what every view of the module is drawn with.
//! Views draw what the model holds and return what was asked for; every figure
//! is the one the backend sent.
// <!-- CANON GAP: V21 asks for the invoice cell to open the invoice; the shared
// grid opens rows only, so it is text. CreditNoteQuery filters by client and
// status: no search, date filter, column choice or export is offered. The status
// column is last because the shared grid appends the status cell. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{Amount, CivilDate, DocumentStatus, Language};

use super::model::{Intent, Model};
use super::worker::{Line, Why};
use super::{view_form, view_record, view_review};
use crate::features::{Context, Feature, PageLayout};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::amount::amount;
use crate::widgets::form::read_only;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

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

fn line_row(line: &Line, page: Page) -> Row {
    let row = &line.row;
    let number = row.id.number.as_ref().or(row.id.code.as_ref());
    let invoice = row.invoice.number.as_ref().or(row.invoice.code.as_ref());
    let money = |figure: &Option<Amount>| match figure {
        Some(figure) => page.money(figure),
        None => page.texts.tr("credit_notes.value.none").to_owned(),
    };
    let tone = match row.status {
        DocumentStatus::Void => Tone::Warning,
        _ => Tone::Neutral,
    };
    Row::new([
        number.cloned().unwrap_or_default(),
        invoice.cloned().unwrap_or_default(),
        line.client.clone(),
        page.date(row.issue_on),
        money(&row.total),
        money(&row.unrefunded),
    ])
    .status(tone, page.texts.tr(status_word(row.status)).to_owned())
}

fn list(ui: &mut egui::Ui, model: &Model, page: Page, intents: &mut Vec<Intent>) {
    let texts = page.texts;
    let selected = model
        .selected
        .filter(|index| *index < model.list.rows().len());
    if let Some(index) = selected
        && ui.button(texts.tr("credit_notes.open")).clicked()
    {
        intents.push(Intent::Open(index));
    }
    let new = texts.tr("credit_notes.new");
    let panel = model.list.panel();
    // An empty list offers its one create action in the panel (C47).
    if panel != Some(Panel::NoData) && crate::widgets::button::primary(ui, new).clicked() {
        intents.push(Intent::New);
    }
    ui.horizontal_wrapped(|ui| {
        for (status, name) in STATUSES {
            if ui.radio(model.status == status, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
    });
    if let Some(panel) = panel {
        match state::show(ui, panel, Some(new), texts) {
            Some(PanelAction::Retry) => intents.push(Intent::Retry),
            Some(PanelAction::Create) => intents.push(Intent::New),
            None => {}
        }
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
    let columns = [
        Column::text(texts.tr("credit_notes.column.credit_note"), 120.0),
        Column::text(texts.tr("credit_notes.field.invoice"), 120.0),
        Column::text(texts.tr("credit_notes.field.client"), 200.0),
        Column::text(texts.tr("credit_notes.field.date"), 136.0),
        Column::number(texts.tr("credit_notes.field.total"), 128.0),
        Column::number(texts.tr("credit_notes.field.remaining"), 128.0),
        Column::text(texts.tr("credit_notes.field.status"), 136.0),
    ];
    let rows = model.list.rows();
    let row = |index: usize| line_row(&rows[index], page);
    let event = grid::show(
        ui,
        "credit_notes",
        &columns,
        rows.len(),
        model.selected,
        model.list.has_more(),
        row,
        texts,
    );
    intents.extend(event.map(|event| match event {
        GridEvent::Select(index) => Intent::Select(index),
        GridEvent::Open(index) => Intent::Open(index),
        GridEvent::More => Intent::More,
    }));
}
