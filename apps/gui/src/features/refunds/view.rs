//! The refunds list (V25). Views draw what the model holds and return what was
//! asked for; every figure is the one the backend sent.
// <!-- CANON GAP: V25 lists the method and the allocated amount and filters by
// date and credit; CashRow has neither figure, the UI computes no amount and
// CashQuery filters by client only. It adds the net outflow and a status. -->

use eframe::egui;
use wl_backend_api::{ColumnId, FinanceFlag, Language, RefundId};

use super::model::{COLUMNS, Intent, Model, line_id};
use super::worker::Line;
use super::{view_form, view_record};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::forms::flow::shown_date;
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::amount::{amount, available};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

impl Feature for Model {
    fn receive(&mut self, handoff: Handoff) {
        self.accept(handoff);
    }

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
        self.recording.as_ref().is_some_and(|r| r.flow.is_dirty())
            || self.reversing.as_ref().is_some_and(|r| r.flow.is_dirty())
            || self.allocating.as_ref().is_some_and(|a| a.flow.is_dirty())
            || self.undoing.as_ref().is_some_and(|u| u.flow.is_dirty())
    }

    fn is_saving(&self) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|r| r.flow.is_committing())
            || self
                .reversing
                .as_ref()
                .is_some_and(|r| r.flow.is_committing())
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
        self.grid.reveal_cursor_on_return();
    }

    fn can_start_new(&self) -> bool {
        self.offers_new()
    }
}

pub fn flag_word(flag: FinanceFlag) -> &'static str {
    match flag {
        FinanceFlag::LegacyRecord => "refunds.flag.legacy_record",
        FinanceFlag::MissingRate => "refunds.flag.missing_rate",
        FinanceFlag::IncompleteMovement => "refunds.flag.incomplete_movement",
        FinanceFlag::UnknownCode
        | FinanceFlag::DuplicateBilling
        | FinanceFlag::BilledWhileCancelled
        | FinanceFlag::LegacyPaidStatus => "refunds.flag.needs_review",
    }
}

/// The C43 words of a refund; the warning mark only repeats them.
fn state_text(line: &Line, texts: &'static Catalog) -> (Tone, String) {
    let row = &line.row;
    let status = if row.reversed {
        "refunds.status.reversed"
    } else {
        "refunds.status.recorded"
    };
    let words = std::iter::once(status).chain(row.flags.iter().map(|flag| flag_word(*flag)));
    let text: Vec<&str> = words.map(|word| texts.tr(word)).collect();
    let tone = if row.reversed || !row.flags.is_empty() {
        Tone::Warning
    } else {
        Tone::Neutral
    };
    (tone, text.join(" · "))
}

/// The loaded refunds as cells; every figure is the backend's.
struct RefundRows<'a> {
    lines: &'a [Line],
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<RefundId> for RefundRows<'_> {
    fn len(&self) -> usize {
        self.lines.len()
    }

    fn id(&self, index: usize) -> RefundId {
        line_id(&self.lines[index])
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let line = &self.lines[index];
        let row = &line.row;
        Cell::text(match column.as_str() {
            "refund" => {
                let code = row.id.number.as_ref().or(row.id.code.as_ref());
                code.cloned().unwrap_or_default()
            }
            "client" => line.client.clone(),
            "date" => shown_date(row.date, self.language),
            "gross" => available(&row.gross, self.language),
            "net" => available(&row.net, self.language),
            "unallocated" => amount(&row.unallocated, self.language),
            _ => {
                let (tone, state) = state_text(line, self.texts);
                return Cell {
                    text: state,
                    tone: Some(tone),
                };
            }
        })
    }
}

fn column_titles(texts: &'static Catalog) -> [ColumnInfo; 7] {
    let titles = [
        "refunds.column.refund",
        "refunds.field.client",
        "refunds.field.date",
        "refunds.field.gross",
        "refunds.field.net",
        "refunds.field.unallocated",
        "refunds.field.status",
    ];
    std::array::from_fn(|index| {
        let (id, ..) = COLUMNS[index];
        ColumnInfo {
            id: ColumnId::new(id).expect("a lowercase column id"),
            title: texts.tr(titles[index]).to_owned(),
            numeric: matches!(id, "gross" | "net" | "unallocated"),
        }
    })
}

fn list(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let new = texts.tr("refunds.record");
    let panel = model.list.panel();
    // <!-- CANON GAP: a disabled action states its reason (canon 2.2); no
    // catalog text says why "Open" waits for a selection. -->
    if panel.is_none() {
        let selected = model.selected();
        let open = egui::Button::new(texts.tr("refunds.open"));
        if ui.add_enabled(selected.is_some(), open).clicked() {
            intents.extend(selected.map(Intent::Open));
        }
    }
    // An empty list offers its one create action in the panel (C47).
    if panel != Some(Panel::NoData)
        && crate::widgets::button::primary(ui, new)
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
    {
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
    table(ui, model, texts, intents);
}

fn table(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    const SALT: &str = "refunds";
    let language = model.language();
    let rows = RefundRows {
        lines: model.list.rows(),
        language,
        texts,
    };
    let spec = CoreSpec {
        id_salt: SALT,
        columns: &column_titles(texts),
        label: texts.tr("refunds.title"),
        has_more: model.list.has_more(),
        loading: model.loading_more,
        texts,
    };
    let actions = core_view::show(ui, &mut model.grid, &rows, &spec);
    intents.extend(actions.into_iter().map(|action| match action {
        CoreAction::Selected(id) => Intent::Select(id),
        CoreAction::Open(id) => Intent::Open(id),
        CoreAction::More => Intent::More,
    }));
}
