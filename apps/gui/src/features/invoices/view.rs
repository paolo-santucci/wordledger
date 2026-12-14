//! The invoices list (V18). Views draw what the model holds and return what was
//! asked for; every figure is the one the backend sent.
// <!-- CANON GAP: V18 asks for a settled filter, date filters, column choice and
// export; InvoiceQuery has only status, overdue and client. The status column is
// last because the shared grid appends the status cell. No client filter yet. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    Amount, CivilDate, DocumentStatus, FinanceFlag, InvoiceRow, Language, SettlementState,
};

use super::model::Intent;
use super::{Model, view_draft, view_record, view_review};
use crate::features::{Context, Feature};
use crate::i18n::Catalog;
use crate::widgets::amount::amount;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

const STATUSES: [(Option<DocumentStatus>, &str); 4] = [
    (None, "invoices.status.any"),
    (Some(DocumentStatus::Draft), "invoices.status.draft"),
    (Some(DocumentStatus::Issued), "invoices.status.issued"),
    (Some(DocumentStatus::Void), "invoices.status.void"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        ui.heading(texts.tr("invoices.title"));
        if self.editor.is_some() {
            view_draft::show(ui, self, texts, &mut intents);
        } else if view_review::is_review(self) {
            view_review::show(ui, self, texts, &mut intents);
        } else if self.shown.is_some() {
            view_record::show(ui, self, texts, &mut intents);
            view_review::dialogs(ui.ctx(), self, texts, &mut intents);
        } else {
            list(ui, self, texts, &mut intents);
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

    fn is_dirty(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| editor.draft.is_dirty())
    }

    fn is_saving(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| editor.pending.is_some())
    }

    fn save(&mut self, cx: &mut Context) {
        self.save_draft(cx);
    }

    fn discard(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.draft.discard();
            editor.failure = None;
        }
    }

    fn close_editor(&mut self) {
        self.editor = None;
    }
}

pub fn status_word(status: DocumentStatus) -> &'static str {
    match status {
        DocumentStatus::Draft => "invoices.status.draft",
        DocumentStatus::Issued => "invoices.status.issued",
        DocumentStatus::Void => "invoices.status.void",
    }
}

pub fn flag_word(flag: FinanceFlag) -> &'static str {
    match flag {
        FinanceFlag::LegacyRecord => "invoices.flag.legacy_record",
        FinanceFlag::MissingRate => "invoices.flag.missing_rate",
        FinanceFlag::DuplicateBilling => "invoices.flag.duplicate_billing",
        FinanceFlag::BilledWhileCancelled => "invoices.flag.billed_while_cancelled",
        FinanceFlag::LegacyPaidStatus => "invoices.flag.legacy_paid_status",
        FinanceFlag::IncompleteMovement => "invoices.flag.incomplete_movement",
        FinanceFlag::UnknownCode => "invoices.flag.unknown_code",
    }
}

/// The C43 words of an invoice: stored status, derived settlement and overdue.
/// Words carry the meaning; the warning mark only repeats it.
pub fn state_text(
    status: DocumentStatus,
    settlement: Option<SettlementState>,
    overdue: bool,
    flags: &[FinanceFlag],
    texts: &'static Catalog,
) -> (Tone, String) {
    let settlement = settlement.map(|state| match state {
        SettlementState::Open => "invoices.settlement.open",
        SettlementState::PartiallySettled => "invoices.settlement.partial",
        SettlementState::Settled => "invoices.settlement.settled",
    });
    let words = [Some(status_word(status)), settlement];
    let words = words.into_iter().flatten();
    let words = words.chain(overdue.then_some("invoices.overdue"));
    let words = words.chain(flags.iter().map(|flag| flag_word(*flag)));
    let text: Vec<&str> = words.map(|word| texts.tr(word)).collect();
    let warned = overdue || flags.iter().any(|flag| *flag != FinanceFlag::LegacyRecord);
    let tone = if warned { Tone::Warning } else { Tone::Neutral };
    (tone, text.join(" · "))
}

/// An absent figure is words, never zero.
pub fn money(figure: Option<&Amount>, language: Language, texts: &'static Catalog) -> String {
    match figure {
        Some(figure) => amount(figure, language),
        None => texts.tr("shell.value.unavailable").to_owned(),
    }
}

pub fn date(on: Option<CivilDate>, language: Language, texts: &'static Catalog) -> String {
    match on {
        Some(on) => format_date(RegionalFormat::for_language(language), on),
        None => texts.tr("invoices.value.none").to_owned(),
    }
}

fn list(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let selected = model
        .selected
        .filter(|index| *index < model.list.rows().len());
    if let Some(index) = selected
        && ui.button(texts.tr("invoices.open")).clicked()
    {
        intents.push(Intent::Open(index));
    }
    let new = texts.tr("invoices.new");
    let panel = model.list.panel();
    // An empty list offers its one create action in the panel (C47).
    if panel != Some(Panel::NoData) && ui.button(new).clicked() {
        intents.push(Intent::New);
    }
    filters(ui, model, texts, intents);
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
    table(ui, model, texts, intents);
}

fn filters(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        for (status, name) in STATUSES {
            let chosen = model.filter.status == status;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
        let mut overdue = model.filter.overdue_only;
        if ui
            .checkbox(&mut overdue, texts.tr("invoices.filter.overdue"))
            .changed()
        {
            intents.push(Intent::Overdue(overdue));
        }
    });
}

fn table(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = [
        Column::text(texts.tr("invoices.column.invoice"), 120.0),
        Column::text(texts.tr("invoices.field.client"), 200.0),
        Column::text(texts.tr("invoices.field.issue_on"), 136.0),
        Column::text(texts.tr("invoices.field.due_on"), 136.0),
        Column::number(texts.tr("invoices.field.total"), 128.0),
        Column::number(texts.tr("invoices.field.outstanding"), 128.0),
        Column::text(texts.tr("invoices.field.status"), 320.0),
    ];
    let rows = model.list.rows();
    let row = |index: usize| invoice_row(&rows[index], model.language(), texts);
    let event = grid::show(
        ui,
        "invoices",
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

fn invoice_row(row: &InvoiceRow, language: Language, texts: &'static Catalog) -> Row {
    let name = row.id.number.as_ref().or(row.id.code.as_ref());
    let (tone, state) = state_text(row.status, row.settlement, row.overdue, &row.flags, texts);
    Row::new([
        name.cloned().unwrap_or_default(),
        row.client_name.clone(),
        date(row.issue_on, language, texts),
        date(row.due_on, language, texts),
        money(row.total.as_ref(), language, texts),
        money(row.outstanding.as_ref(), language, texts),
    ])
    .status(tone, state)
}
