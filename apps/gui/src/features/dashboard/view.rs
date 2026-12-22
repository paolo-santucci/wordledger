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
use wl_backend_api::{Amount, ReminderView, Widget};
use wl_design_system::SPACE;

use super::intent::{Intent, Step};
use super::model::{Model, code};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::widgets::amount::amount;
use crate::widgets::metrics::{EMPTY_TEXT_WIDTH, FIELD_GAP, ROW_HEIGHT, SECTION_GAP};
use crate::widgets::palette;
use crate::widgets::state::{self, Panel, PanelAction};

/// The canon dimensions of a KPI metric (C44); the padding is on the spacing
/// scale.
const TILE_MIN_WIDTH: f32 = 180.0;
const TILE_MIN_HEIGHT: f32 = 104.0;
const TILE_PADDING: f32 = SPACE[5];

pub fn show(model: &Model, ui: &mut egui::Ui, cx: &Context) -> Vec<Intent> {
    let texts = cx.texts;
    let mut intents = Vec::new();
    if let Some(failure) = model.notice() {
        let color = ui.visuals().error_fg_color;
        ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    }
    match (model.view(), model.failure()) {
        (Some(view), _) if super::model::is_empty(view) => empty(ui, texts, &mut intents),
        (Some(_), _) => ready(model, ui, cx, &mut intents),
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

fn ready(model: &Model, ui: &mut egui::Ui, cx: &Context, intents: &mut Vec<Intent>) {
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
        tiles(&cards, ui, cx);
    }
}

/// What one card of the grid draws: a figure, or the list of reminders.
enum Tile<'a> {
    Metric {
        name: String,
        value: String,
    },
    Reminders {
        name: &'a str,
        reminders: &'a [ReminderView],
    },
}

fn contents<'a>(cards: &[&'a Widget], cx: &Context) -> Vec<Tile<'a>> {
    let texts = cx.texts;
    let mut tiles = Vec::new();
    for widget in cards {
        let name = widget_name(widget, texts);
        let metric = |value: String| Tile::Metric {
            name: name.to_owned(),
            value,
        };
        match widget {
            Widget::OpenJobs { count }
            | Widget::DueThisWeek { count }
            | Widget::OverdueInvoices { count } => tiles.push(metric(count.to_string())),
            Widget::Outstanding { totals } | Widget::RevenueThisYear { totals } => {
                currency_tiles(&mut tiles, name, totals, cx);
            }
            Widget::UpcomingReminders { reminders } => {
                tiles.push(Tile::Reminders { name, reminders });
            }
        }
    }
    tiles
}

/// One tile per currency, and the words for a card that has no amount: never a zero.
fn currency_tiles(tiles: &mut Vec<Tile>, name: &str, totals: &[Amount], cx: &Context) {
    let texts = cx.texts;
    if totals.is_empty() {
        tiles.push(Tile::Metric {
            name: name.to_owned(),
            value: texts.tr("dashboard.tile.no_amounts").to_owned(),
        });
    }
    for total in totals {
        let args = [("name", name), ("currency", &total.currency)];
        tiles.push(Tile::Metric {
            name: texts.tr_args("dashboard.tile.currency", &args),
            value: amount(total, cx.language),
        });
    }
}

/// The columns of equal tiles that fill the width.
#[derive(Clone, Copy)]
struct Columns {
    count: usize,
    width: f32,
}

/// As many columns as hold the C44 minimum and the longest figure on one line.
fn columns(tiles: &[Tile], ui: &egui::Ui) -> Columns {
    let margin = frame(ui).total_margin().sum().x;
    let minimum = tiles
        .iter()
        .filter_map(|tile| match tile {
            Tile::Metric { value, .. } => {
                let value = galley(ui, figure(ui, value), egui::TextWrapMode::Extend, f32::MAX);
                Some(value.x + margin)
            }
            Tile::Reminders { .. } => None,
        })
        .fold(TILE_MIN_WIDTH, f32::max);
    let available = ui.available_width();
    let count = (((available + FIELD_GAP) / (minimum + FIELD_GAP)).floor() as usize).max(1);
    let width = (available - FIELD_GAP * (count - 1) as f32) / count as f32;
    Columns {
        count,
        width: width.floor(),
    }
}

/// The metrics in rows of equal tiles, in the order of the cards; the list of
/// reminders takes a whole row of its own.
// <!-- CANON GAP: C44 describes a metric; no component covers the reminder list
// card, which takes the full width. -->
fn tiles(cards: &[&Widget], ui: &mut egui::Ui, cx: &Context) {
    let tiles = contents(cards, cx);
    let columns = columns(&tiles, ui);
    let spacing = ui.spacing().item_spacing;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(FIELD_GAP);
        let is_list = |tile: &Tile| matches!(tile, Tile::Reminders { .. });
        for run in tiles.chunk_by(|a, b| !is_list(a) && !is_list(b)) {
            if let [Tile::Reminders { name, reminders }] = run {
                reminder_list(ui, name, reminders, spacing, cx.texts);
                continue;
            }
            for row in run.chunks(columns.count) {
                metric_row(ui, row, columns.width, spacing, cx.texts);
            }
        }
    });
}

fn metric_row(
    ui: &mut egui::Ui,
    row: &[Tile],
    width: f32,
    spacing: egui::Vec2,
    texts: &'static Catalog,
) {
    let margin = frame(ui).total_margin().sum();
    let inner_width = width - margin.x;
    let wrapped = |ui: &egui::Ui, text: egui::WidgetText| {
        galley(ui, text, egui::TextWrapMode::Wrap, inner_width).y
    };
    let inner_height = row
        .iter()
        .filter_map(|tile| match tile {
            Tile::Metric { name, value } => {
                Some(wrapped(ui, name.into()) + spacing.y + wrapped(ui, figure(ui, value)))
            }
            Tile::Reminders { .. } => None,
        })
        .fold(TILE_MIN_HEIGHT - margin.y, f32::max);
    let inner = egui::vec2(inner_width, inner_height);
    ui.horizontal_top(|ui| {
        for tile in row {
            if let Tile::Metric { name, value } = tile {
                metric(ui, name, value, inner, spacing, texts);
            }
        }
    });
}

/// A KPI metric (C44): label and value, named as one for a screen reader.
fn metric(
    ui: &mut egui::Ui,
    name: &str,
    value: &str,
    inner: egui::Vec2,
    spacing: egui::Vec2,
    texts: &'static Catalog,
) {
    let accessible = texts.tr_args("dashboard.tile.named", &[("name", name), ("value", value)]);
    let framed = frame(ui).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = spacing;
            ui.set_width(inner.x);
            ui.set_min_height(inner.y);
            ui.label(name);
            ui.label(figure(ui, value));
        });
    });
    framed
        .response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &accessible));
}

fn frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style()).inner_margin(TILE_PADDING)
}

/// The value of a metric in the display type of the canon.
fn figure(ui: &egui::Ui, value: &str) -> egui::WidgetText {
    palette::styled(ui, value, palette::DISPLAY).strong().into()
}

/// The size the text takes when laid out, before it is drawn.
fn galley(
    ui: &egui::Ui,
    text: egui::WidgetText,
    wrap: egui::TextWrapMode,
    width: f32,
) -> egui::Vec2 {
    text.into_galley(ui, Some(wrap), width, egui::TextStyle::Body)
        .size()
}

fn reminder_list(
    ui: &mut egui::Ui,
    name: &str,
    reminders: &[ReminderView],
    spacing: egui::Vec2,
    texts: &'static Catalog,
) {
    let width = ui.available_width() - frame(ui).total_margin().sum().x;
    frame(ui).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = spacing;
            ui.set_width(width);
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
