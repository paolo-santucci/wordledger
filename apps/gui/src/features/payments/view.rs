//! The payments list (V23). Views draw what the model holds and return what
//! was asked for; every figure is the one the backend sent.
// <!-- CANON GAP: V23 lists the method and the allocated amount; CashRow has
// neither, and the UI computes no amount. It adds the net, the only figure of a
// net-only receipt, and a status column. CashQuery filters by client only, so no
// search or allocation filter is offered; the client filter is left out. -->

use eframe::egui;
use wl_backend_api::{Availability, CashRow, FinanceFlag, Language, RecordKind, UnavailableReason};

use super::form::shown_date;
use super::model::{Intent, Model};
use super::worker::Line;
use super::{view_form, view_record};
use crate::features::{Context, Feature, PageLayout};
use crate::i18n::Catalog;
use crate::widgets::amount::{amount, available};
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        if self.undoing.is_some() {
            view_record::undo(ui, self, texts, &mut intents);
        } else if self.allocating.is_some() {
            view_form::allocate(ui, self, texts, &mut intents);
        } else if self.reversing.is_some() {
            view_record::reversal(ui, self, texts, &mut intents);
        } else if self.recording.is_some() {
            view_form::show(ui, self, texts, &mut intents);
        } else if self.shown.is_some() {
            view_record::show(ui, self, texts, &mut intents);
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

    fn page_layout(&self) -> PageLayout {
        let editing = self.recording.is_some()
            || self.allocating.is_some()
            || self.reversing.is_some()
            || self.undoing.is_some();
        if editing {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        let recording = self.recording.as_ref();
        let reversing = self.reversing.as_ref();
        recording.is_some_and(|recording| recording.flow.is_dirty())
            || reversing.is_some_and(|reversing| reversing.flow.is_dirty())
            || self.allocating.as_ref().is_some_and(|a| a.flow.is_dirty())
            || self.undoing.as_ref().is_some_and(|u| u.flow.is_dirty())
    }

    fn is_saving(&self) -> bool {
        let recording = self.recording.as_ref();
        let reversing = self.reversing.as_ref();
        recording.is_some_and(|recording| recording.flow.is_committing())
            || reversing.is_some_and(|reversing| reversing.flow.is_committing())
            || self
                .allocating
                .as_ref()
                .is_some_and(|a| a.flow.is_committing())
            || self
                .undoing
                .as_ref()
                .is_some_and(|u| u.flow.is_committing())
    }

    // <!-- CANON GAP: V43 offers Save; a financial form cannot be committed
    // without its review, so Save only asks for the plan and stays. -->
    fn save(&mut self, cx: &mut Context) {
        self.send(false, cx);
    }

    fn discard(&mut self) {
        self.close_editor();
    }

    fn close_editor(&mut self) {
        self.recording = None;
        self.reversing = None;
        self.allocating = None;
        self.undoing = None;
    }
}

pub fn flag_word(flag: FinanceFlag) -> &'static str {
    match flag {
        FinanceFlag::LegacyRecord => "payments.flag.legacy_record",
        FinanceFlag::MissingRate => "payments.flag.missing_rate",
        FinanceFlag::IncompleteMovement => "payments.flag.incomplete_movement",
        FinanceFlag::UnknownCode => "payments.flag.unknown_code",
        FinanceFlag::DuplicateBilling
        | FinanceFlag::BilledWhileCancelled
        | FinanceFlag::LegacyPaidStatus => "payments.flag.other",
    }
}

/// The C43 words of a payment; the warning mark only repeats them.
fn state_text(line: &Line, texts: &'static Catalog) -> (Tone, String) {
    let row = &line.row;
    let status = if row.reversed {
        "payments.status.reversed"
    } else {
        "payments.status.recorded"
    };
    let words = std::iter::once(status).chain(row.flags.iter().map(|flag| flag_word(*flag)));
    let text: Vec<&str> = words.map(|word| texts.tr(word)).collect();
    let warned = row.reversed
        || row
            .flags
            .iter()
            .any(|flag| *flag != FinanceFlag::LegacyRecord);
    let tone = if warned { Tone::Warning } else { Tone::Neutral };
    (tone, text.join(" · "))
}

/// A legacy row carries a zero because nothing of it can be allocated, not
/// because its remainder is known (FR-50).
fn unallocated(row: &CashRow, language: Language) -> String {
    if row.id.kind == RecordKind::LegacyPayment {
        let unknown = Availability::Unavailable(UnavailableReason::NotApplicable);
        return available(&unknown, language);
    }
    amount(&row.unallocated, language)
}

fn line_row(line: &Line, language: Language, texts: &'static Catalog) -> Row {
    let row = &line.row;
    let code = row.id.number.as_ref().or(row.id.code.as_ref());
    let gross: &Availability<_> = &row.gross;
    let (tone, state) = state_text(line, texts);
    Row::new([
        code.cloned().unwrap_or_default(),
        line.client.clone(),
        shown_date(row.date, language),
        available(gross, language),
        available(&row.net, language),
        unallocated(row, language),
    ])
    .status(tone, state)
}

fn list(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let selected = model
        .selected
        .filter(|index| *index < model.list.rows().len());
    if let Some(index) = selected
        && ui.button(texts.tr("payments.open")).clicked()
    {
        intents.push(Intent::Open(index));
    }
    let new = texts.tr("payments.record");
    let panel = model.list.panel();
    // An empty list offers its one create action in the panel (C47).
    if panel != Some(Panel::NoData) && crate::widgets::button::primary(ui, new).clicked() {
        intents.push(Intent::New);
    }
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
        Column::text(texts.tr("payments.column.payment"), 120.0),
        Column::text(texts.tr("payments.field.client"), 200.0),
        Column::text(texts.tr("payments.field.date"), 136.0),
        Column::number(texts.tr("payments.field.gross"), 128.0),
        Column::number(texts.tr("payments.field.net"), 128.0),
        Column::number(texts.tr("payments.field.unallocated"), 128.0),
        Column::text(texts.tr("payments.field.status"), 280.0),
    ];
    let rows = model.list.rows();
    let row = |index: usize| line_row(&rows[index], model.language(), texts);
    let event = grid::show(
        ui,
        "payments",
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
