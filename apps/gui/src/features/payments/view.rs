//! The payments list (V23). Views draw what the model holds and return what
//! was asked for; every figure is the one the backend sent.
// <!-- CANON GAP: V23 lists the method and the allocated amount; CashRow has
// neither, and the UI computes no amount. It adds the net, the only figure of a
// net-only receipt, and a status column. CashQuery filters by client only, so no
// search or allocation filter is offered; the client filter is left out. With no
// search or filter there is no V42 state and Ctrl+F has no field to focus. -->

use eframe::egui;
use wl_backend_api::{
    Availability, CashRow, ColumnId, FinanceFlag, Language, RecordKind, UnavailableReason,
};

use super::form::shown_date;
use super::model::{Intent, Model, RowKey};
use super::worker::Line;
use super::{view_form, view_record};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::amount::{amount, available};
use crate::widgets::button::{self, ActionRole};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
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

    fn can_start_new(&self) -> bool {
        self.lists()
    }

    fn receive(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::New => self.new_payment(),
            Handoff::Payment(start) => self.start_for(start),
            _ => debug_assert!(false, "unexpected hand-off for payments"),
        }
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
        self.close_forms();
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

/// The loaded rows as the grid reads them.
struct Lines<'a> {
    rows: &'a [Line],
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<RowKey> for Lines<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> RowKey {
        RowKey::of(&self.rows[index].row.id)
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let line = &self.rows[index];
        let row = &line.row;
        Cell::text(match column.as_str() {
            "payment" => {
                let code = row.id.number.as_ref().or(row.id.code.as_ref());
                code.cloned().unwrap_or_default()
            }
            "client" => line.client.clone(),
            "date" => shown_date(row.date, self.language),
            "gross" => available(&row.gross, self.language),
            "net" => available(&row.net, self.language),
            "unallocated" => unallocated(row, self.language),
            _ => {
                let (tone, state) = state_text(line, self.texts);
                return Cell::status(tone, state);
            }
        })
    }
}

fn columns(texts: &'static Catalog) -> Vec<ColumnInfo> {
    [
        ("payment", "payments.column.payment", false),
        ("client", "payments.field.client", false),
        ("date", "payments.field.date", false),
        ("gross", "payments.field.gross", true),
        ("net", "payments.field.net", true),
        ("unallocated", "payments.field.unallocated", true),
        ("status", "payments.field.status", false),
    ]
    .map(|(name, title, numeric)| ColumnInfo {
        id: ColumnId::new(name).expect("a valid column id"),
        title: texts.tr(title).to_owned(),
        numeric,
    })
    .into()
}

/// The actions of the list: the record of the selected row and a new one.
fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    if !model.list.rows().is_empty() {
        let selected = model.grid.selection().ids().next().copied();
        let open = egui::Button::new(texts.tr("payments.open"));
        if ui.add_enabled(selected.is_some(), open).clicked() {
            intents.extend(selected.map(Intent::Open));
        }
    }
    // An empty list offers its one create action in the panel (C47).
    if model.list.panel() != Some(Panel::NoData) {
        let new = button::add(ui, ActionRole::Primary, true, texts.tr("payments.record"));
        if new
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
        {
            intents.push(Intent::New);
        }
    }
}

fn list(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    actions(ui, model, texts, intents);
    if let Some(panel) = model.list.panel() {
        match state::show(ui, panel, Some(texts.tr("payments.record")), texts) {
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
    rows(ui, model, texts, intents);
}

fn rows(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let lines = Lines {
        rows: model.list.rows(),
        language: model.language(),
        texts,
    };
    let columns = columns(texts);
    let spec = CoreSpec {
        id_salt: "payments",
        columns: &columns,
        label: texts.tr("payments.title"),
        has_more: model.list.has_more(),
        loading: model.loading_more,
        texts,
    };
    let asked = core_view::show(ui, &mut model.grid, &lines, &spec);
    intents.extend(asked.into_iter().filter_map(|action| match action {
        CoreAction::Selected(_) => None,
        CoreAction::Open(key) => Some(Intent::Open(key)),
        CoreAction::More => Some(Intent::More),
    }));
}
