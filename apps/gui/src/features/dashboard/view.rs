//! The overview (V44) and its arrangement (V131). Views draw what the model holds
//! and return what was asked for; an amount is the backend's text, placed by the
//! shared formatter, and a card of several currencies is one tile per currency.
// <!-- CANON GAP: V44 lists due today, unbilled work, upcoming deadlines and the
// FX widgets, and asks for exact filtered destinations on each KPI. The backend
// answers six cards and no destination filter exists for them, so the tiles do
// not click and show the six. -->
// <!-- CANON GAP: C91 and V131 ask for a visibility toggle per widget. A saved
// dashboard view holds the order only, so a card cannot be hidden. -->
// <!-- CANON GAP: C44 asks for a period under the value; the backend states one
// date for every card, which is not shown per tile. -->
// <!-- CANON GAP: the reminder time is shown as the UTC text the backend keeps,
// as in the proposal inbox; no time zone exists to convert it. -->

use eframe::egui;
use wl_backend_api::{Amount, DashboardView, ReminderView, Widget};

use super::intent::{Intent, Step};
use super::model::{Model, code};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::widgets::amount::amount;
use crate::widgets::metrics::{EMPTY_TEXT_WIDTH, FIELD_GAP, ROW_HEIGHT, SECTION_GAP};
use crate::widgets::state::{self, Panel, PanelAction};

/// The canon dimensions of a KPI metric (C44).
const TILE_MIN_WIDTH: f32 = 180.0;
const TILE_MIN_HEIGHT: f32 = 104.0;
const TILE_PADDING: f32 = 16.0;
const TILE_VALUE_SIZE: f32 = 28.0;

pub fn show(model: &Model, ui: &mut egui::Ui, cx: &Context) -> Vec<Intent> {
    let texts = cx.texts;
    let mut intents = Vec::new();
    ui.heading(texts.tr("dashboard.title"));
    if let Some(failure) = model.notice() {
        let color = ui.visuals().error_fg_color;
        ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    }
    match (model.view(), model.failure()) {
        (Some(view), _) if super::model::is_empty(view) => empty(ui, texts, &mut intents),
        (Some(view), _) => ready(model, view, ui, cx, &mut intents),
        (None, Some(failure)) => {
            if state::error(ui, failure, texts) == Some(PanelAction::Retry) {
                intents.push(Intent::Retry);
            }
        }
        (None, None) => {
            state::show(ui, Panel::Loading, None, texts);
        }
    }
    if !intents.is_empty() {
        ui.ctx().request_repaint();
    }
    intents
}

/// The one empty state (C47): what is missing and the next step.
fn empty(ui: &mut egui::Ui, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.vertical_centered(|ui| {
        ui.set_max_width(EMPTY_TEXT_WIDTH);
        ui.add_space(SECTION_GAP);
        ui.strong(texts.tr("dashboard.empty.title"));
        ui.label(texts.tr("dashboard.empty.body"));
        if ui.button(texts.tr("dashboard.empty.action")).clicked() {
            intents.push(Intent::OpenJobs);
        }
    });
}

fn ready(
    model: &Model,
    view: &DashboardView,
    ui: &mut egui::Ui,
    cx: &Context,
    intents: &mut Vec<Intent>,
) {
    let texts = cx.texts;
    let label = if model.is_arranging() {
        "dashboard.arrange.done"
    } else {
        "dashboard.arrange.open"
    };
    if ui.button(texts.tr(label)).clicked() {
        intents.push(Intent::Arrange(!model.is_arranging()));
    }
    ui.add_space(FIELD_GAP);
    let cards = model.cards();
    if model.is_arranging() {
        arrangement(model, &cards, ui, texts, intents);
    } else {
        tiles(&cards, view, ui, cx);
    }
}

fn tiles(cards: &[&Widget], _: &DashboardView, ui: &mut egui::Ui, cx: &Context) {
    ui.horizontal_wrapped(|ui| {
        for widget in cards {
            card(widget, ui, cx);
        }
    });
}

fn card(widget: &Widget, ui: &mut egui::Ui, cx: &Context) {
    let texts = cx.texts;
    let name = widget_name(widget, texts);
    match widget {
        Widget::OpenJobs { count }
        | Widget::DueThisWeek { count }
        | Widget::OverdueInvoices { count } => tile(ui, name, &count.to_string(), texts),
        Widget::Outstanding { totals } | Widget::RevenueThisYear { totals } => {
            totals_tiles(ui, name, totals, cx);
        }
        Widget::UpcomingReminders { reminders } => reminder_list(ui, name, reminders, texts),
    }
}

/// One tile per currency, and the words for a card that has no amount: never a zero.
fn totals_tiles(ui: &mut egui::Ui, name: &str, totals: &[Amount], cx: &Context) {
    let texts = cx.texts;
    if totals.is_empty() {
        tile(ui, name, texts.tr("dashboard.tile.no_amounts"), texts);
    }
    for total in totals {
        let named = texts.tr_args(
            "dashboard.tile.currency",
            &[("name", name), ("currency", &total.currency)],
        );
        tile(ui, &named, &amount(total, cx.language), texts);
    }
}

/// A KPI metric (C44): label and value, named as one for a screen reader.
fn tile(ui: &mut egui::Ui, name: &str, value: &str, texts: &'static Catalog) {
    let accessible = texts.tr_args("dashboard.tile.named", &[("name", name), ("value", value)]);
    let inner = TILE_PADDING * 2.0;
    let framed = egui::Frame::group(ui.style())
        .inner_margin(TILE_PADDING)
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2(TILE_MIN_WIDTH - inner, TILE_MIN_HEIGHT - inner));
            ui.label(name);
            ui.label(egui::RichText::new(value).size(TILE_VALUE_SIZE).strong());
        });
    framed
        .response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &accessible));
}

fn reminder_list(
    ui: &mut egui::Ui,
    name: &str,
    reminders: &[ReminderView],
    texts: &'static Catalog,
) {
    egui::Frame::group(ui.style())
        .inner_margin(TILE_PADDING)
        .show(ui, |ui| {
            ui.set_min_width(TILE_MIN_WIDTH * 2.0);
            ui.label(name);
            if reminders.is_empty() {
                ui.strong(texts.tr("dashboard.reminders.none"));
            }
            for reminder in reminders {
                ui.label(reminder_line(reminder));
                if let Some(note) = &reminder.note {
                    ui.label(note);
                }
            }
        });
}

fn reminder_line(reminder: &ReminderView) -> String {
    let subject = &reminder.subject;
    let record = subject
        .code
        .clone()
        .unwrap_or_else(|| subject.kind.code().to_owned());
    format!("{} · {record}", reminder.due_at.to_rfc3339())
}

/// The order of the cards (C91): a labelled row each with Up and Down.
fn arrangement(
    model: &Model,
    cards: &[&Widget],
    ui: &mut egui::Ui,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.label(texts.tr("dashboard.arrange.hint"));
    let idle = !model.is_saving();
    for (index, widget) in cards.iter().enumerate() {
        let name = widget_name(widget, texts);
        ui.horizontal(|ui| {
            ui.set_min_height(ROW_HEIGHT);
            ui.label(name);
            let up = step_button(ui, "dashboard.arrange.up", name, idle && index > 0, texts);
            if up {
                intents.push(Intent::Move(index, Step::Earlier));
            }
            let enabled = idle && index + 1 < cards.len();
            if step_button(ui, "dashboard.arrange.down", name, enabled, texts) {
                intents.push(Intent::Move(index, Step::Later));
            }
        });
    }
    let reset = egui::Button::new(texts.tr("dashboard.arrange.reset"));
    if ui
        .add_enabled(idle && model.has_saved_order(), reset)
        .clicked()
    {
        intents.push(Intent::Reset);
    }
}

/// A short visible word with the card in its accessible name.
fn step_button(
    ui: &mut egui::Ui,
    context: &str,
    name: &str,
    enabled: bool,
    texts: &'static Catalog,
) -> bool {
    let word = match context {
        "dashboard.arrange.up" => texts.tr("dashboard.arrange.up_short"),
        _ => texts.tr("dashboard.arrange.down_short"),
    };
    let response = ui.add_enabled(enabled, egui::Button::new(word));
    let accessible = texts.tr_args(context, &[("name", name)]);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &accessible));
    response.clicked()
}

fn widget_name(widget: &Widget, texts: &'static Catalog) -> &'static str {
    texts.tr(match code(widget) {
        "open_jobs" => "dashboard.widget.open_jobs",
        "due_this_week" => "dashboard.widget.due_this_week",
        "overdue_invoices" => "dashboard.widget.overdue_invoices",
        "outstanding" => "dashboard.widget.outstanding",
        "revenue_this_year" => "dashboard.widget.revenue_this_year",
        _ => "dashboard.widget.upcoming_reminders",
    })
}
