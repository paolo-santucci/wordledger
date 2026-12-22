//! The invoices list (V18). Views draw what the model holds and return what was
//! asked for; every figure is the one the backend sent.
// <!-- CANON GAP: V18 asks for a client filter and for saved views on this list.
// The saved-view bar needs a ViewCodec and a worker command for ViewAdmin that no
// task of this module supplies yet, so the bar is not drawn. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    Amount, CivilDate, DocumentStatus, FinanceFlag, InvoiceDateField, InvoiceQuery, Language,
    RecordId, SettlementState,
};

use super::grid::{self, Rows, SETTLE};
use super::model::Intent;
use super::{Model, view_draft, view_record, view_review};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::amount::amount;
use crate::widgets::grid::view::{self, BulkAction, DateChip, GridAction, GridSpec};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

const DATE_FIELDS: [(InvoiceDateField, &str); 2] = [
    (InvoiceDateField::IssueOn, "invoices.filter.on_issue"),
    (InvoiceDateField::DueOn, "invoices.filter.on_due"),
];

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
        let mut actions = Vec::new();
        if self.editor.is_some() {
            view_draft::show(ui, self, texts, &mut intents);
        } else if view_review::is_review(self) {
            view_review::show(ui, self, texts, &mut intents);
        } else if self.shown.is_some() {
            view_record::show(ui, self, texts, &mut intents);
            view_review::dialogs(ui.ctx(), self, texts, &mut intents);
        } else {
            list(ui, self, texts, &mut intents, &mut actions);
        }
        if !intents.is_empty() || !actions.is_empty() {
            ui.ctx().request_repaint();
        }
        for intent in intents {
            self.act(intent, cx);
        }
        for action in actions {
            self.grid_act(action, cx);
        }
    }

    fn invalidate(&mut self) {
        self.drop_reads();
    }

    fn page_layout(&self) -> PageLayout {
        if self.editor.is_some() || view_review::is_review(self) {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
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

    /// The list and the draft editor, which makes way through the guard; an
    /// invoice read and the issue review offer no New.
    fn can_start_new(&self) -> bool {
        let reading = self.shown.is_some() || view_review::is_review(self);
        !self.is_saving() && (self.editor.is_some() || !reading)
    }

    fn local_search(&self) -> Option<egui::Id> {
        shows_list(self).then(search_id)
    }

    fn escape(&mut self) -> bool {
        shows_list(self) && clear_local_search(self)
    }

    fn receive(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::New => self.new_draft(),
            _ => debug_assert!(false, "unexpected hand-off for invoices"),
        }
    }
}

fn search_id() -> egui::Id {
    egui::Id::new("invoices-local-search")
}

fn shows_list(model: &Model) -> bool {
    model.editor.is_none() && model.shown.is_none() && !view_review::is_review(model)
}

/// Esc on the list: empties the search and, if one was applied, asks for the
/// list without it; the other filters stay. Says whether it did anything.
fn clear_local_search(model: &mut Model) -> bool {
    let typed = !model.search_text.is_empty();
    model.search_text.clear();
    if model.refused == Some("invoices.search.invalid") {
        model.refused = None;
    }
    let applied = model
        .grid
        .edit_filters(|query| query.search = None)
        .is_some();
    if applied {
        model.list.invalidate();
    }
    typed || applied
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
    let tone = if warned {
        Tone::Warning
    } else if settlement == Some("invoices.settlement.settled") {
        Tone::Success
    } else {
        Tone::Neutral
    };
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

fn list(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
    actions: &mut Vec<GridAction<InvoiceQuery, RecordId>>,
) {
    if let Some(index) = model.single_selected()
        && ui.button(texts.tr("invoices.open")).clicked()
    {
        intents.push(Intent::Open(index));
    }
    let new = texts.tr("invoices.new");
    let panel = model.list.panel();
    // An empty list offers its one create action in the panel (C47).
    if panel != Some(Panel::NoData) {
        let button = crate::widgets::button::primary(ui, new);
        if button
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
        {
            intents.push(Intent::New);
        }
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
    table(ui, model, texts, actions);
}

fn filters(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal_wrapped(|ui| {
        let query = model.grid.query();
        for (status, name) in STATUSES {
            if ui.radio(query.status == status, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
        let mut overdue = query.overdue_only;
        let label = texts.tr("invoices.filter.overdue");
        if ui.checkbox(&mut overdue, label).changed() {
            intents.push(Intent::Overdue(overdue));
        }
        for (field, name) in DATE_FIELDS {
            if ui
                .radio(model.date_field == field, texts.tr(name))
                .clicked()
            {
                intents.push(Intent::DateField(field));
            }
        }
    });
    search(ui, model, texts, intents);
}

fn search(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(texts.tr("invoices.search.label"));
        let entry = crate::widgets::form::line(&mut model.search_text).id(search_id());
        let hint = keys::hint(Shortcut::LocalSearch, texts);
        let field = ui.add(entry).labelled_by(label.id).on_hover_text(hint);
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if entered || ui.button(texts.tr("invoices.search.apply")).clicked() {
            intents.push(Intent::Search);
        }
        if model.is_filtered() && ui.button(texts.tr("invoices.filter.clear")).clicked() {
            intents.push(Intent::ClearFilters);
        }
        if let Some(refused) = model.refused {
            let text = format!("⚠ {}", texts.tr(refused));
            ui.colored_label(ui.visuals().error_fg_color, text);
        }
    });
}

/// Why the selection cannot be settled in a batch, in words; none when it can.
fn settle_unavailable(model: &Model) -> Option<&'static str> {
    model
        .settleable()
        .is_empty()
        .then_some("invoices.bulk.settle_unavailable")
}

fn table(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    actions: &mut Vec<GridAction<InvoiceQuery, RecordId>>,
) {
    let infos = grid::infos(texts);
    let range = model
        .grid
        .query()
        .date
        .map(|range| grid::range_text(&range, model.language(), texts));
    let field = match model.date_field {
        InvoiceDateField::IssueOn => texts.tr("invoices.field.issue_on"),
        InvoiceDateField::DueOn => texts.tr("invoices.field.due_on"),
    };
    let reason = settle_unavailable(model).map(|context| texts.tr(context));
    let bulk = [BulkAction {
        id: SETTLE,
        label: texts.tr("invoices.bulk.settle"),
        unavailable: reason,
    }];
    let spec = GridSpec {
        id_salt: "invoices",
        columns: &infos,
        has_more: model.list.has_more(),
        loading: false,
        date: Some(DateChip {
            field,
            shown: range.as_deref(),
            error: model
                .refused
                .filter(|context| context.starts_with("invoices.date."))
                .map(|context| texts.tr(context)),
        }),
        bulk: &bulk,
        texts,
    };
    let language = model.language();
    let group = model.grid.group().cloned();
    let rows = Rows {
        rows: model.list.rows(),
        language,
        texts,
        group: group.as_ref(),
    };
    // The grid is its own model's reader: the rows are borrowed from the list.
    actions.extend(view::show(ui, &mut model.grid, &rows, &spec));
}

#[cfg(test)]
#[path = "finance_layout_tests.rs"]
mod finance_layout_tests;
