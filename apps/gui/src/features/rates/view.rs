//! The rate views (V95 catalogue, V96 editor). They draw what the model holds
//! and return what the owner asked for.
// <!-- CANON GAP: V95 and V96 name the currencies as finite choices; no read of
// the contract lists the known currencies, so the source one is typed and the
// backend checks it. The target is the base currency and is shown once the
// backend has said it. -->
// <!-- CANON GAP: ExchangeRateView carries no status; "superseded" is read
// from the replacement links of the whole filtered catalogue. -->

use std::cell::RefCell;

use eframe::egui;
use wl_backend_api::{
    ColumnId, ExchangeRateId, ExchangeRateView, FieldId, FinancialPreview, Language, RatePreview,
};

use super::Model;
use super::model::{COLUMNS, Editor, Entries, Intent, Target, shown_rate};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::forms::flow::{Flow, Step, commit_buttons, entry, failed, figure, shown_date};
use crate::i18n::Catalog;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::form;
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let language = cx.language;
        let intent = if let Some(open) = &mut self.editor {
            editor(ui, open, language, texts)
        } else {
            ui.label(texts.tr("rates.direction"));
            catalogue(ui, self, language, texts)
        };
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn page_layout(&self) -> PageLayout {
        if self.editor.is_some() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn invalidate(&mut self) {
        self.reload();
        if let Some(editor) = &mut self.editor {
            editor.flow.invalidate();
        }
    }

    fn is_dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.flow.is_dirty())
    }

    fn is_saving(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.flow.is_committing())
    }

    /// The dry run only: the confirmation is given on the plan.
    fn save(&mut self, cx: &mut Context) {
        self.act(Intent::Send(false), cx);
    }

    fn discard(&mut self) {
        self.close_editor();
    }

    fn close_editor(&mut self) {
        self.editor = None;
        self.grid.reveal_cursor_on_return();
    }

    fn can_start_new(&self) -> bool {
        self.offers_new()
    }

    fn receive(&mut self, handoff: Handoff) {
        self.accept(handoff);
    }
}

fn catalogue(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(texts.tr("rates.filter.currency"));
        let edit = crate::widgets::form::line(&mut model.filter)
            .desired_width(ui.spacing().text_edit_width / 3.0);
        ui.add(edit).labelled_by(label.id);
        if ui.button(texts.tr("rates.filter.apply")).clicked() {
            intent = Some(Intent::Filter);
        }
    });
    ui.horizontal_wrapped(|ui| {
        let new = crate::widgets::button::primary(ui, texts.tr("rates.new"));
        if new
            .on_hover_text(keys::hint(Shortcut::New, texts))
            .clicked()
        {
            intent = Some(Intent::New);
        }
        let replaceable = model.replaceable();
        let button = egui::Button::new(texts.tr("rates.supersede"));
        let button = ui.add_enabled(replaceable.is_some(), button);
        let button = button.on_disabled_hover_text(texts.tr("rates.supersede_reason"));
        if button.clicked() {
            intent = replaceable.map(Intent::Supersede);
        }
    });
    if let Some(panel) = model.list.panel() {
        let action = state::show(ui, panel, Some(texts.tr("rates.new")), texts);
        let chosen = action.map(|action| match action {
            PanelAction::Create => Intent::New,
            PanelAction::Retry => Intent::Retry,
        });
        let clear = panel == Panel::NoMatches
            && ui
                .vertical_centered(|ui| ui.button(texts.tr("invoices.filter.clear")).clicked())
                .inner;
        return chosen.or(clear.then_some(Intent::ClearFilter)).or(intent);
    }
    table(ui, model, language, texts).or(intent)
}

/// The loaded rates as cells; every figure is the backend's.
struct RateRows<'a> {
    rows: &'a [ExchangeRateView],
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<ExchangeRateId> for RateRows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> ExchangeRateId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let rate = &self.rows[index];
        Cell::text(match column.as_str() {
            "source" => rate.currency.clone(),
            "target" => rate.base_currency.clone(),
            "rate" => shown_rate(&rate.rate, self.language),
            "date" => shown_date(rate.rate_on, self.language),
            _ => return self.status(rate.id),
        })
    }
}

impl RateRows<'_> {
    /// Replaced by another listed rate, or in force.
    fn status(&self, id: ExchangeRateId) -> Cell {
        let replaced = self.rows.iter().any(|row| row.superseded == Some(id));
        let (tone, status) = if replaced {
            (Tone::Warning, "rates.status.superseded")
        } else {
            (Tone::Neutral, "rates.status.active")
        };
        Cell {
            text: self.texts.tr(status).to_owned(),
            tone: Some(tone),
        }
    }
}

fn column_titles(texts: &'static Catalog) -> [ColumnInfo; 5] {
    let titles = [
        "rates.column.source",
        "rates.column.target",
        "rates.column.rate",
        "rates.column.date",
        "rates.column.status",
    ];
    std::array::from_fn(|index| {
        let (id, ..) = COLUMNS[index];
        ColumnInfo {
            id: ColumnId::new(id).expect("a lowercase column id"),
            title: texts.tr(titles[index]).to_owned(),
            numeric: id == "rate",
        }
    })
}

fn table(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    const SALT: &str = "exchange-rates";
    let rows = RateRows {
        rows: model.list.rows(),
        language,
        texts,
    };
    let spec = CoreSpec {
        id_salt: SALT,
        columns: &column_titles(texts),
        label: texts.tr("rates.title"),
        // The catalogue is read whole.
        has_more: false,
        loading: false,
        texts,
    };
    let actions = core_view::show(ui, &mut model.grid, &rows, &spec);
    actions.into_iter().find_map(|action| match action {
        CoreAction::Selected(id) | CoreAction::Open(id) => Some(Intent::Select(id)),
        CoreAction::More => None,
    })
}

/// "1 USD = 0.92 EUR": the direction in words, with the backend's figures.
fn direction(preview: &wl_backend_api::ExchangeRateView, language: Language) -> String {
    format!(
        "1 {} = {} {}",
        preview.currency,
        shown_rate(&preview.rate, language),
        preview.base_currency
    )
}

fn planned(ui: &mut egui::Ui, preview: &RatePreview, language: Language, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("rates.preview.title"));
    let rate = &preview.rate;
    figure(
        ui,
        texts.tr("rates.preview.rate"),
        &direction(rate, language),
    );
    let on = shown_date(rate.rate_on, language);
    figure(ui, texts.tr("rates.column.date"), &on);
    if let Some(old) = &preview.superseded {
        let on = shown_date(old.rate_on, language);
        let text = format!("{} ({on})", direction(old, language));
        figure(ui, texts.tr("rates.preview.replaces"), &text);
    }
    ui.label(texts.tr("rates.preview.history"));
}

/// The fields and the failure scroll in the body; the commit bar stays below (C31).
fn editor(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let superseding = matches!(editor.target, Target::Supersede { .. });
    // The body edits the entries, the bar reads the plan: one after the other.
    let flow = RefCell::new(&mut editor.flow);
    let body = |ui: &mut egui::Ui| {
        ui.label(texts.tr("rates.direction"));
        let mut flow = flow.borrow_mut();
        let flow = &mut *flow;
        let title = if superseding {
            "rates.supersede_title"
        } else {
            "rates.new_title"
        };
        ui.strong(texts.tr(title));
        form::error_summary(ui, &flow.errors, texts);
        if superseding {
            let label = texts.tr("field.rate.currency");
            form::read_only(ui, label, &flow.entries.currency);
        } else {
            let label = texts.tr("field.rate.currency");
            let field = entry(flow, FieldId::RateCurrency, label, true);
            form::text(ui, field, &mut flow.entries.currency, texts);
        }
        let label = texts.tr("field.rate.rate");
        let field = entry(flow, FieldId::RateValue, label, true);
        let suffix = texts.tr("rates.suffix");
        form::number(ui, field, &mut flow.entries.rate, suffix, texts);
        let label = texts.tr("field.rate.rate_on");
        let field = entry(flow, FieldId::RateOn, label, true);
        form::date(ui, field, &mut flow.entries.on, texts);
        let label = texts.tr("field.rate.note");
        let field = entry(flow, FieldId::RateNote, label, false);
        form::multiline(ui, field, &mut flow.entries.note, texts);
        let mut intent = None;
        if flow.stale {
            intent = conflict::show(ui, &[], texts).and_then(|resolution| match resolution {
                Resolution::KeepDraft => Some(Intent::Keep),
                Resolution::Reload => Some(Intent::Reload),
                Resolution::TakeCurrent(_) => None,
            });
        }
        if let Some(failure) = flow.failure {
            failed(ui, failure, texts);
        }
        if let Some(plan) = flow.plan()
            && let Some(FinancialPreview::Rate(preview)) = plan.financial.as_deref()
        {
            planned(ui, preview, language, texts);
        }
        intent
    };
    let bar = |ui: &mut egui::Ui| commit_bar(ui, &flow.borrow(), texts);
    let (resolved, commit) = form::editor(ui, egui::Id::new("rate-editor"), body, bar);
    commit.or(resolved)
}

/// The plan or the commit, then Cancel rightmost; Ctrl+S plans, but never from
/// behind a modal dialog (FR-30).
fn commit_bar(ui: &mut egui::Ui, flow: &Flow<Entries>, texts: &'static Catalog) -> Option<Intent> {
    let shortcut = keys::take(ui, Shortcut::Save);
    ui.separator();
    let chosen = ui.horizontal(|ui| {
        // Laid out left to right, so that Tab follows the reading order, and
        // pushed right by the width the actions took in the previous frame.
        let width_id = ui.id().with("rate-actions");
        let last = ui
            .data(|data| data.get_temp::<f32>(width_id))
            .unwrap_or(0.0);
        ui.add_space((ui.available_width() - last).max(0.0));
        let actions = ui.horizontal(|ui| {
            let step = commit_buttons(ui, flow, "rates.plan", ("rates.save", None), texts);
            let step = step.map(|step| match step {
                Step::Plan => Intent::Send(false),
                Step::Commit => Intent::Send(true),
            });
            let cancel = ui.button(texts.tr("shell.commit.cancel")).clicked();
            step.or(cancel.then_some(Intent::Cancel))
        });
        let width = actions.response.rect.width();
        if (width - last).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, width));
            ui.ctx().request_repaint();
        }
        actions.inner
    });
    chosen.inner.or(shortcut.then_some(Intent::Send(false)))
}
