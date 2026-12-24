//! The header of the grid (C39) and the column settings (C71).
//!
//! A header names its column, shows the sort the backend applies with a mark
//! that is not colour-only, and has a resizer of its own. Every pointer
//! gesture has a keyboard one: Enter sorts, Alt+Left and Alt+Right move a
//! focused header, and Alt+Right, Alt+Left or the plain arrows on a focused
//! resizer change its width by one step. "Choose columns" holds the same
//! actions as buttons for anyone who uses neither.

use eframe::egui::{self, accesskit};
use wl_backend_api::{ColumnId, Direction};

use super::layout::{ColumnEntry, ColumnIntent};
use super::view::{CELL_INSET, ColumnInfo, HEADER_HEIGHT, RESIZER_WIDTH, header_id, resizer_id};
use crate::i18n::Catalog;
use crate::widgets::metrics::CONTROL_HEIGHT;

/// What a header or the column settings ask of the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HeaderAction {
    Sort(ColumnId),
    Group(ColumnId),
    Intent(ColumnId, ColumnIntent),
    /// A pointer drag: the width the pointer reached.
    Resize(ColumnId, u16),
}

pub(super) struct HeaderColumn {
    pub id: ColumnId,
    pub title: String,
    pub width: u16,
    pub numeric: bool,
    pub sortable: bool,
    /// The direction the backend sorts this column in, if it does.
    pub sort: Option<Direction>,
}

pub(super) fn columns(
    ui: &mut egui::Ui,
    salt: &str,
    columns: &[HeaderColumn],
    texts: &'static Catalog,
) -> Vec<HeaderAction> {
    cells(ui, salt, columns, texts, Kind::Query)
}

/// The header of the query-free grid core (AM-19): the same cells without sort
/// or group. It is no Tab stop (FR-09), so a title that does not fit is elided
/// and said in full by the name and the tooltip (EC-33).
pub(super) fn core_columns(
    ui: &mut egui::Ui,
    salt: &str,
    columns: &[HeaderColumn],
    texts: &'static Catalog,
) -> Vec<HeaderAction> {
    cells(ui, salt, columns, texts, Kind::Core)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Query,
    Core,
}

impl Kind {
    /// A sense of the query grid takes Tab focus, one of the core does not.
    fn sense(self, pointer: egui::Sense) -> egui::Sense {
        match self {
            Self::Query => pointer | egui::Sense::focusable_noninteractive(),
            Self::Core => pointer,
        }
    }
}

/// The header row and the rule under it. They touch the first row, as the
/// rows touch each other: no item or separator spacing around the band, so
/// the titles sit in the 36 pt cell and no empty strip opens above the rows.
pub(super) fn band(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    // Not a scope: the spacing egui adds after a widget is the parent's, and
    // it must be none after the rule too.
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.horizontal(contents);
    ui.add(egui::Separator::default().spacing(0.0));
    ui.spacing_mut().item_spacing.y = spacing;
}

/// The height the footer takes under the rows: the item spacing before and
/// after its rule, the rule with the spacing egui gives it, and one control
/// row. The rows are bounded to what is left, so that a `Load more` button is
/// never cut off.
pub(super) fn footer_reserve(ui: &egui::Ui) -> f32 {
    let rule = 2.0 * SEPARATOR_SPACING + 1.0;
    2.0 * ui.spacing().item_spacing.y + rule + CONTROL_HEIGHT
}

/// The rows in view: the clip rect of the scroll area without the margin egui
/// adds above it, which would reach into the header. The bottom needs no
/// trim: the parent's clip cuts it, and the footer lies further down.
pub(super) fn viewport(ui: &egui::Ui) -> egui::Rect {
    let clip = ui.clip_rect();
    let top = clip.top() + ui.visuals().clip_rect_margin;
    if top < clip.bottom() {
        egui::Rect::from_x_y_ranges(clip.x_range(), top..=clip.bottom())
    } else {
        clip
    }
}

/// What egui puts above and below a separator that is not told otherwise.
const SEPARATOR_SPACING: f32 = 6.0;

fn cells(
    ui: &mut egui::Ui,
    salt: &str,
    columns: &[HeaderColumn],
    texts: &'static Catalog,
    kind: Kind,
) -> Vec<HeaderAction> {
    let mut actions = Vec::new();
    for column in columns {
        let size = egui::vec2(f32::from(column.width), HEADER_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let split = rect.max.x - RESIZER_WIDTH;
        let title = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.max.y));
        let edge = egui::Rect::from_min_max(egui::pos2(split, rect.min.y), rect.max);
        actions.extend(title_cell(ui, salt, column, title, texts, kind));
        actions.extend(resizer(ui, salt, column, rect, edge, texts, kind));
    }
    actions
}

fn title_cell(
    ui: &mut egui::Ui,
    salt: &str,
    column: &HeaderColumn,
    rect: egui::Rect,
    texts: &'static Catalog,
    kind: Kind,
) -> Vec<HeaderAction> {
    let id = header_id(salt, &column.id);
    let response = ui.interact(rect, id, kind.sense(egui::Sense::CLICK));
    let name = column.title.as_str();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(accesskit::Role::ColumnHeader);
        match column.sort {
            Some(Direction::Asc) => node.set_sort_direction(accesskit::SortDirection::Ascending),
            Some(Direction::Desc) => node.set_sort_direction(accesskit::SortDirection::Descending),
            None => {}
        }
    });
    let elided = paint_title(ui, &response, column, rect, kind);
    let response = if elided {
        response.on_hover_text(name)
    } else {
        response
    };
    let mut actions = Vec::new();
    if response.has_focus() {
        keep_arrows(ui, id);
        let alt = egui::Modifiers::ALT;
        let moves = [
            (egui::Key::ArrowLeft, ColumnIntent::MoveLeft),
            (egui::Key::ArrowRight, ColumnIntent::MoveRight),
        ];
        for (key, intent) in moves {
            if ui.input_mut(|input| input.consume_key(alt, key)) {
                actions.push(HeaderAction::Intent(column.id.clone(), intent));
            }
        }
    }
    if response.clicked() && column.sortable {
        actions.push(HeaderAction::Sort(column.id.clone()));
    }
    response.context_menu(|ui| menu(ui, column, texts, &mut actions));
    actions
}

/// Arrow keys on a focused header or resizer are its own, not focus movement.
fn keep_arrows(ui: &egui::Ui, id: egui::Id) {
    let filter = egui::EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
}

/// Returns whether the title of a core header was cut short.
fn paint_title(
    ui: &egui::Ui,
    response: &egui::Response,
    column: &HeaderColumn,
    rect: egui::Rect,
    kind: Kind,
) -> bool {
    let visuals = ui.visuals();
    let painter = ui.painter_at(rect);
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let color = if column.sort.is_some() {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mark_room = if column.sort.is_some() { 16.0 } else { 0.0 };
    let (anchor, align) = if column.numeric {
        (
            egui::pos2(rect.right() - CELL_INSET, rect.center().y),
            egui::Align2::RIGHT_CENTER,
        )
    } else {
        (
            egui::pos2(rect.left() + CELL_INSET, rect.center().y),
            egui::Align2::LEFT_CENTER,
        )
    };
    let reserved = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.right() - mark_room, rect.bottom()),
    );
    let elided = match kind {
        Kind::Query => {
            let painter = painter.with_clip_rect(reserved);
            painter.text(anchor, align, &column.title, font, color);
            false
        }
        Kind::Core => {
            let galley = egui::WidgetText::from(column.title.as_str()).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                (reserved.width() - 2.0 * CELL_INSET).max(0.0),
                font,
            );
            let elided = galley.elided;
            let at = align.anchor_size(anchor, galley.size());
            painter.galley(at.min, galley, color);
            elided
        }
    };
    if let Some(direction) = column.sort {
        sort_mark(&painter, rect, direction, color);
    }
    if response.has_focus() {
        let stroke = visuals.selection.stroke;
        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
    }
    elided
}

/// A triangle: up for ascending, down for descending.
fn sort_mark(
    painter: &egui::Painter,
    rect: egui::Rect,
    direction: Direction,
    color: egui::Color32,
) {
    let centre = egui::pos2(rect.right() - 10.0, rect.center().y);
    let (tip, base) = match direction {
        Direction::Asc => (-3.5, 3.5),
        Direction::Desc => (3.5, -3.5),
    };
    let points = vec![
        egui::pos2(centre.x, centre.y + tip),
        egui::pos2(centre.x - 4.5, centre.y + base),
        egui::pos2(centre.x + 4.5, centre.y + base),
    ];
    painter.add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
}

fn menu(
    ui: &mut egui::Ui,
    column: &HeaderColumn,
    texts: &'static Catalog,
    actions: &mut Vec<HeaderAction>,
) {
    let id = column.id.clone();
    let mut intent = |ui: &mut egui::Ui, key: &str, intent: ColumnIntent| {
        if ui.button(texts.tr(key)).clicked() {
            actions.push(HeaderAction::Intent(id.clone(), intent));
            ui.close();
        }
    };
    intent(ui, "grid.header.move_left", ColumnIntent::MoveLeft);
    intent(ui, "grid.header.move_right", ColumnIntent::MoveRight);
    intent(ui, "grid.header.wider", ColumnIntent::Widen);
    intent(ui, "grid.header.narrower", ColumnIntent::Narrow);
    intent(ui, "grid.header.reset_width", ColumnIntent::ResetWidth);
    intent(ui, "grid.header.hide", ColumnIntent::Hide);
    if column.sortable && ui.button(texts.tr("grid.header.group")).clicked() {
        actions.push(HeaderAction::Group(column.id.clone()));
        ui.close();
    }
}

fn resizer(
    ui: &mut egui::Ui,
    salt: &str,
    column: &HeaderColumn,
    whole: egui::Rect,
    rect: egui::Rect,
    texts: &'static Catalog,
    kind: Kind,
) -> Vec<HeaderAction> {
    let id = resizer_id(salt, &column.id);
    let pointer = egui::Sense::CLICK | egui::Sense::DRAG;
    let response = ui.interact(rect, id, kind.sense(pointer));
    let name = texts.tr_args("grid.header.resize", &[("column", column.title.as_str())]);
    let width = f64::from(column.width);
    response.widget_info(|| egui::WidgetInfo::slider(true, width, &name));
    let response = response.on_hover_cursor(egui::CursorIcon::ResizeColumn);
    let mut actions = Vec::new();
    if response.has_focus() {
        keep_arrows(ui, id);
        let keys = [
            (egui::Key::ArrowRight, ColumnIntent::Widen),
            (egui::Key::ArrowLeft, ColumnIntent::Narrow),
        ];
        for (key, intent) in keys {
            for modifiers in [egui::Modifiers::ALT, egui::Modifiers::NONE] {
                if ui.input_mut(|input| input.consume_key(modifiers, key)) {
                    actions.push(HeaderAction::Intent(column.id.clone(), intent));
                }
            }
        }
    }
    if response.double_clicked() {
        actions.push(HeaderAction::Intent(
            column.id.clone(),
            ColumnIntent::ResetWidth,
        ));
    } else if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let reached = (pointer.x - whole.left())
            .round()
            .clamp(0.0, f32::from(u16::MAX));
        actions.push(HeaderAction::Resize(column.id.clone(), reached as u16));
    }
    paint_resizer(ui, &response, rect);
    actions
}

fn paint_resizer(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) {
    let visuals = ui.visuals();
    let active = response.hovered() || response.dragged() || response.has_focus();
    let stroke = if response.has_focus() {
        visuals.selection.stroke
    } else if active {
        visuals.widgets.hovered.fg_stroke
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    let x = rect.right() - 1.0;
    let (top, bottom) = (rect.top() + 6.0, rect.bottom() - 6.0);
    ui.painter().vline(x, top..=bottom, stroke);
}

/// "Choose columns": every change of the layout as a button with a name.
pub(super) fn columns_menu(
    ui: &mut egui::Ui,
    entries: &[ColumnEntry],
    infos: &[ColumnInfo],
    texts: &'static Catalog,
) -> Vec<HeaderAction> {
    let mut actions = Vec::new();
    ui.menu_button(texts.tr("grid.columns.menu"), |ui| {
        actions = column_settings(ui, entries, infos, texts, false);
    });
    actions
}

/// The rows of the column settings. `take_focus` moves the keyboard to the
/// first button, on the frame the settings open.
pub(super) fn column_settings(
    ui: &mut egui::Ui,
    entries: &[ColumnEntry],
    infos: &[ColumnInfo],
    texts: &'static Catalog,
    take_focus: bool,
) -> Vec<HeaderAction> {
    let mut actions = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let title = infos
            .iter()
            .find(|info| info.id == entry.id)
            .map_or(entry.id.as_str(), |info| info.title.as_str());
        let focus = take_focus && index == 0;
        ui.horizontal(|ui| settings_row(ui, entry, title, texts, focus, &mut actions));
    }
    actions
}

fn settings_row(
    ui: &mut egui::Ui,
    entry: &ColumnEntry,
    title: &str,
    texts: &'static Catalog,
    take_focus: bool,
    actions: &mut Vec<HeaderAction>,
) {
    let (visibility, key) = if entry.visible {
        (ColumnIntent::Hide, "grid.columns.hide")
    } else {
        (ColumnIntent::Show, "grid.columns.show")
    };
    let name = texts.tr_args(key, &[("column", title)]);
    let mut ask = |ui: &mut egui::Ui, glyph: &str, name: String, intent: ColumnIntent| {
        let response = ui.button(glyph);
        if take_focus && intent == visibility {
            response.request_focus();
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        if response.on_hover_text(&name).clicked() {
            actions.push(HeaderAction::Intent(entry.id.clone(), intent));
        }
    };
    ask(ui, &name.clone(), name, visibility);
    let args = [("column", title)];
    let steps = [
        ("<", "grid.columns.move_left", ColumnIntent::MoveLeft),
        (">", "grid.columns.move_right", ColumnIntent::MoveRight),
        ("-", "grid.columns.narrower", ColumnIntent::Narrow),
        ("+", "grid.columns.wider", ColumnIntent::Widen),
        ("0", "grid.columns.reset", ColumnIntent::ResetWidth),
    ];
    for (glyph, key, intent) in steps {
        ask(ui, glyph, texts.tr_args(key, &args), intent);
    }
    ui.label(entry.width.to_string());
}
