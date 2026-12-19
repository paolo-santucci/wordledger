//! The grid widget (C38 to C42, C73): draws a [`GridModel`] over rows the
//! caller loaded, and reports what the user asked for.
//!
//! The widget reads rows through [`GridRows`] and never owns or reorders
//! them. A header, a group or a filter produces a typed backend query
//! ([`GridAction::Query`]); the owner restarts the paged list with it, and
//! the rows that come back are already in the backend's order. Only the rows
//! in view are laid out.
// UI-CANON-0.7 amendment AM-05 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the table is a ScrollArea with a fixed row height, not egui_extras
// TableBuilder.
// UI-CANON-0.7 amendment AM-05 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): sorting is single-key; there is no Shift multi-sort.
// UI-CANON-0.7 amendment AM-05 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the footer states the row count; no scoped amount total.

use std::hash::Hash;

use eframe::egui;
use wl_backend_api::ColumnId;

use super::header::{self, HeaderAction, HeaderColumn};
use super::layout::{ColumnEntry, LayoutRefusal};
use super::model::{FooterCount, GridModel, GridQuery};
use super::selection::{AllMatches, SelectionRefusal};
use crate::i18n::Catalog;
use crate::widgets::metrics::{CONTROL_HEIGHT, FIELD_GAP, ROW_HEIGHT};
use crate::widgets::scroll;
use crate::widgets::status::{self, Tone};

pub(super) const HEADER_HEIGHT: f32 = CONTROL_HEIGHT;
/// The hit area of a resizer (C39).
pub(super) const RESIZER_WIDTH: f32 = 8.0;
/// The inset of a cell (C38).
pub(super) const CELL_INSET: f32 = 10.0;
const CHECK_COLUMN: f32 = 36.0;
const CHECK_SIZE: f32 = 18.0;
const SELECTION_BAR_HEIGHT: f32 = 44.0;

/// A column as the owner shows it; the model holds the order and the width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnInfo {
    pub id: ColumnId,
    pub title: String,
    /// Right-aligned, as amounts are.
    pub numeric: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    /// A status is words with a mark; colour never carries it alone (C43).
    pub tone: Option<Tone>,
}

impl Cell {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: None,
        }
    }

    pub fn status(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: Some(tone),
        }
    }
}

/// The header of a group of contiguous rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupHeader {
    /// Identifies the group among the loaded rows, for collapsing.
    pub key: String,
    pub label: String,
    /// What the backend counted for the group; never the loaded rows.
    pub count: Option<u64>,
}

/// The loaded rows, in the order the backend gave them.
pub trait GridRows<I> {
    fn len(&self) -> usize;
    /// The stable id of a row: the selection and the widget ids follow it.
    fn id(&self, index: usize) -> I;
    fn cell(&self, index: usize, column: &ColumnId) -> Cell;
    /// The group a row belongs to; read only while the model is grouped.
    fn group(&self, _index: usize) -> Option<GroupHeader> {
        None
    }
}

/// A bulk action of the selection bar. The owner checks eligibility and says
/// why an action is not offered.
pub struct BulkAction<'a> {
    pub id: &'static str,
    pub label: &'a str,
    pub unavailable: Option<&'a str>,
}

/// The global date range chip (C73): which declared field it filters.
pub struct DateChip<'a> {
    pub field: &'a str,
    /// The range in force, as text; `None` is all time.
    pub shown: Option<&'a str>,
    /// Why the dates last typed were refused.
    pub error: Option<&'a str>,
}

pub struct GridSpec<'a> {
    pub id_salt: &'a str,
    pub columns: &'a [ColumnInfo],
    pub has_more: bool,
    pub loading: bool,
    pub date: Option<DateChip<'a>>,
    pub bulk: &'a [BulkAction<'a>],
    pub texts: &'static Catalog,
}

/// What an export covers. "All matches" is a token that dies with the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportScope {
    Selected,
    AllMatches(AllMatches),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridAction<Q, I> {
    /// The sort or the group changed: ask for page 1 of this query.
    Query(Q),
    /// Enter or a double click on a row.
    Open(I),
    More,
    Bulk(&'static str),
    Export(ExportScope),
    /// The dates typed in the chip; `None` clears the range. The owner parses
    /// them and edits the filters of the model.
    DateRange(Option<(String, String)>),
}

pub fn header_id(salt: &str, column: &ColumnId) -> egui::Id {
    egui::Id::new((salt, "header", column.as_str()))
}

pub fn resizer_id(salt: &str, column: &ColumnId) -> egui::Id {
    egui::Id::new((salt, "resizer", column.as_str()))
}

pub fn group_id(salt: &str, key: &str) -> egui::Id {
    egui::Id::new((salt, "group", key))
}

/// A row keeps its widget id across refreshes and recycled positions.
pub fn row_id(salt: &str, record: &impl Hash) -> egui::Id {
    egui::Id::new((salt, "row", record))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notice {
    SelectionCap,
    LastColumn,
}

#[derive(Clone, Default)]
struct Memory {
    /// The loaded row a Shift selection starts from.
    anchor: Option<usize>,
    notice: Option<Notice>,
    from: String,
    to: String,
}

struct Pass<'a, Q, I> {
    spec: &'a GridSpec<'a>,
    rows: &'a dyn GridRows<I>,
    memory: Memory,
    actions: Vec<GridAction<Q, I>>,
    /// How much wider than their stored widths the columns are drawn, so that
    /// a wide window is filled (1 on a narrow one; stored widths never grow).
    fill: f32,
}

/// The widest a column is drawn, relative to its stored width.
const MAX_FILL: f32 = 1.6;

/// Draws the grid and returns what the user asked for, in order.
pub fn show<Q, I>(
    ui: &mut egui::Ui,
    model: &mut GridModel<Q, I>,
    rows: &dyn GridRows<I>,
    spec: &GridSpec,
) -> Vec<GridAction<Q, I>>
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let memory_id = egui::Id::new((spec.id_salt, "memory"));
    let memory = ui
        .data(|data| data.get_temp::<Memory>(memory_id))
        .unwrap_or_default();
    let mut pass = Pass {
        spec,
        rows,
        memory,
        actions: Vec::new(),
        fill: 1.0,
    };
    toolbar(ui, model, &mut pass);
    selection_bar(ui, model, &mut pass);
    table(ui, model, &mut pass);
    footer(ui, model, &mut pass);
    ui.data_mut(|data| data.insert_temp(memory_id, pass.memory));
    pass.actions
}

fn toolbar<Q, I>(ui: &mut egui::Ui, model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let texts = pass.spec.texts;
    ui.horizontal_wrapped(|ui| {
        let header_actions =
            header::columns_menu(ui, model.layout().entries(), pass.spec.columns, texts);
        for action in header_actions {
            apply_header(model, pass, action);
        }
        group_menu(ui, model, pass);
        export_menu(ui, model, pass);
        date_chip(ui, pass);
        if pass.spec.loading {
            ui.spinner();
            ui.label(texts.tr("grid.loading"));
        }
        notice(ui, pass);
    });
}

fn group_menu<Q, I>(ui: &mut egui::Ui, model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let texts = pass.spec.texts;
    let mut chosen = None;
    ui.menu_button(texts.tr("grid.group.menu"), |ui| {
        if ui.button(texts.tr("grid.group.none")).clicked() {
            chosen = Some(None);
            ui.close();
        }
        for info in pass
            .spec
            .columns
            .iter()
            .filter(|info| model.is_sortable(&info.id))
        {
            if ui.button(&info.title).clicked() {
                chosen = Some(Some(info.id.clone()));
                ui.close();
            }
        }
    });
    match chosen {
        Some(Some(column)) => apply_header(model, pass, HeaderAction::Group(column)),
        Some(None) if model.group().is_some() => {
            pass.actions.push(GridAction::Query(model.clear_group()))
        }
        _ => {}
    }
}

fn export_menu<Q, I>(ui: &mut egui::Ui, model: &GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let texts = pass.spec.texts;
    let selected = !model.selection().is_empty();
    ui.menu_button(texts.tr("grid.export.menu"), |ui| {
        let by_selection = ui.add_enabled(
            selected,
            egui::Button::new(texts.tr("grid.export.selected")),
        );
        if by_selection.clicked() {
            pass.actions.push(GridAction::Export(ExportScope::Selected));
            ui.close();
        }
        if ui.button(texts.tr("grid.export.all")).clicked() {
            let token = model.export_all_matches();
            pass.actions
                .push(GridAction::Export(ExportScope::AllMatches(token)));
            ui.close();
        }
    });
}

fn date_chip<Q, I>(ui: &mut egui::Ui, pass: &mut Pass<'_, Q, I>) {
    let spec = pass.spec;
    let Some(chip) = &spec.date else {
        return;
    };
    let texts = spec.texts;
    let range = chip
        .shown
        .map_or_else(|| texts.tr("grid.date.all_time").to_owned(), str::to_owned);
    let label = texts.tr_args(
        "grid.date.chip",
        &[("field", chip.field), ("range", &range)],
    );
    ui.menu_button(label, |ui| {
        ui.label(texts.tr("grid.date.open_end"));
        ui.horizontal(|ui| {
            let from = ui.label(texts.tr("grid.date.from"));
            ui.add(crate::widgets::form::line(&mut pass.memory.from))
                .labelled_by(from.id);
            let to = ui.label(texts.tr("grid.date.to"));
            ui.add(crate::widgets::form::line(&mut pass.memory.to))
                .labelled_by(to.id);
        });
        if let Some(error) = chip.error {
            ui.colored_label(ui.visuals().error_fg_color, format!("⚠ {error}"));
        }
        ui.horizontal(|ui| {
            if ui.button(texts.tr("grid.date.apply")).clicked() {
                let typed = (
                    pass.memory.from.trim().to_owned(),
                    pass.memory.to.trim().to_owned(),
                );
                pass.actions.push(GridAction::DateRange(Some(typed)));
            }
            if ui.button(texts.tr("grid.date.clear")).clicked() {
                pass.memory.from.clear();
                pass.memory.to.clear();
                pass.actions.push(GridAction::DateRange(None));
                ui.close();
            }
        });
    });
}

fn notice<Q, I>(ui: &mut egui::Ui, pass: &Pass<'_, Q, I>) {
    let texts = pass.spec.texts;
    let text = match pass.memory.notice {
        Some(Notice::SelectionCap) => {
            let cap = super::selection::MAX_SELECTED.to_string();
            texts.tr_args("grid.selection.cap", &[("cap", &cap)])
        }
        Some(Notice::LastColumn) => texts.tr("grid.columns.last_visible").to_owned(),
        None => return,
    };
    ui.colored_label(ui.visuals().warn_fg_color, format!("⚠ {text}"));
}

fn apply_header<Q, I>(model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>, action: HeaderAction)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    match action {
        HeaderAction::Sort(column) => {
            if let Ok(query) = model.toggle_sort(&column) {
                pass.actions.push(GridAction::Query(query));
            }
        }
        HeaderAction::Group(column) => {
            if let Ok(query) = model.set_group(&column) {
                pass.actions.push(GridAction::Query(query));
            }
        }
        HeaderAction::Intent(column, intent) => match model.apply_column(&column, intent) {
            Err(LayoutRefusal::LastVisible) => pass.memory.notice = Some(Notice::LastColumn),
            Err(_) => {}
            Ok(()) => pass.memory.notice = pass.memory.notice.filter(|n| *n != Notice::LastColumn),
        },
        HeaderAction::Resize(column, width) => {
            // The pointer moves the drawn width; the model keeps the stored one.
            let stored = (f32::from(width) / pass.fill).round() as u16;
            let _ = model.resize_column(&column, stored);
        }
    }
}

fn selection_bar<Q, I>(ui: &mut egui::Ui, model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let count = model.selection().len();
    if count == 0 {
        return;
    }
    let spec = pass.spec;
    let texts = spec.texts;
    ui.horizontal(|ui| {
        ui.set_min_height(SELECTION_BAR_HEIGHT);
        let n = count.to_string();
        ui.strong(texts.tr_plural("grid.selection.count", count as u64, &[("n", &n)]));
        if ui.button(texts.tr("grid.selection.clear")).clicked() {
            model.selection_mut().clear();
        }
        for action in spec.bulk {
            bulk_button(ui, action, pass);
        }
        let loaded: Vec<I> = (0..pass.rows.len())
            .map(|index| pass.rows.id(index))
            .collect();
        let hidden = model.selection().missing_from(&loaded).len();
        if hidden > 0 {
            let n = hidden.to_string();
            let text = texts.tr_plural("grid.selection.hidden", hidden as u64, &[("n", &n)]);
            ui.weak(text);
        }
    });
}

fn bulk_button<Q, I>(ui: &mut egui::Ui, action: &BulkAction, pass: &mut Pass<'_, Q, I>) {
    let button = ui.add_enabled(
        action.unavailable.is_none(),
        egui::Button::new(action.label),
    );
    if let Some(reason) = action.unavailable {
        ui.weak(reason);
    } else if button.clicked() {
        pass.actions.push(GridAction::Bulk(action.id));
    }
}

/// What one line of the table is.
enum Line {
    Group(GroupHeader),
    Row(usize),
}

/// Plain lists are drawn by index; a grouped one needs its group lines.
fn lines<Q: GridQuery, I: Ord + Clone>(
    model: &GridModel<Q, I>,
    rows: &dyn GridRows<I>,
) -> Option<Vec<Line>> {
    model.group()?;
    let mut lines = Vec::new();
    let mut current: Option<String> = None;
    let mut hidden = false;
    for index in 0..rows.len() {
        if let Some(group) = rows.group(index)
            && current.as_deref() != Some(group.key.as_str())
        {
            hidden = model.is_group_collapsed(&group.key);
            current = Some(group.key.clone());
            lines.push(Line::Group(group));
        }
        if !hidden {
            lines.push(Line::Row(index));
        }
    }
    Some(lines)
}

fn table<Q, I>(ui: &mut egui::Ui, model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let salt = pass.spec.id_salt;
    let stored = row_width(model, 1.0) - CHECK_COLUMN;
    let room = ui.available_width() - CHECK_COLUMN - ui.spacing().scroll.bar_width * 2.0;
    pass.fill = if stored > 0.0 {
        (room / stored).clamp(1.0, MAX_FILL)
    } else {
        1.0
    };
    let area = egui::ScrollArea::horizontal()
        .scroll_source(scroll::SOURCE)
        .id_salt((salt, "columns"))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            head(ui, model, pass);
            let footer = CONTROL_HEIGHT + FIELD_GAP;
            let grouped = lines(model, pass.rows);
            let count = grouped.as_ref().map_or(pass.rows.len(), Vec::len);
            let body = egui::ScrollArea::vertical()
                .scroll_source(scroll::SOURCE)
                .id_salt((salt, "rows"))
                .max_height((ui.available_height() - footer).max(ROW_HEIGHT * 3.0))
                .show_rows(ui, ROW_HEIGHT, count, |ui, visible| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for position in visible {
                        match grouped.as_ref().map(|lines| &lines[position]) {
                            Some(Line::Group(group)) => group_line(ui, model, pass, group),
                            Some(Line::Row(index)) => row_line(ui, model, pass, *index),
                            None => row_line(ui, model, pass, position),
                        }
                    }
                });
            scroll::unfocusable(ui, body.id);
        });
    scroll::unfocusable(ui, area.id);
}

fn head<Q, I>(ui: &mut egui::Ui, model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let texts = pass.spec.texts;
    let infos = pass.spec.columns;
    let shown: Vec<HeaderColumn> = model
        .layout()
        .visible()
        .map(|entry| header_column(model, infos, entry, pass.fill))
        .collect();
    ui.horizontal(|ui| {
        select_all(ui, model, pass);
        let found = header::columns(ui, pass.spec.id_salt, &shown, texts);
        for action in found {
            apply_header(model, pass, action);
        }
    });
    ui.separator();
}

fn header_column<Q: GridQuery, I: Ord + Clone>(
    model: &GridModel<Q, I>,
    infos: &[ColumnInfo],
    entry: &ColumnEntry,
    fill: f32,
) -> HeaderColumn {
    let info = infos.iter().find(|info| info.id == entry.id);
    HeaderColumn {
        id: entry.id.clone(),
        title: info.map_or_else(|| entry.id.as_str().to_owned(), |info| info.title.clone()),
        width: (f32::from(entry.width) * fill).round() as u16,
        numeric: info.is_some_and(|info| info.numeric),
        sortable: model.is_sortable(&entry.id),
        sort: model.sort_state(&entry.id),
    }
}

fn select_all<Q, I>(ui: &mut egui::Ui, model: &mut GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let rows = pass.rows;
    let loaded = rows.len();
    let all = loaded > 0
        && model.selection().len() >= loaded
        && (0..loaded).all(|index| model.selection().contains(&rows.id(index)));
    let name = pass.spec.texts.tr("grid.select.all");
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(CHECK_COLUMN, HEADER_HEIGHT),
        egui::Sense::hover(),
    );
    let id = egui::Id::new((pass.spec.id_salt, "select-all"));
    let response = ui.interact(rect, id, egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, all, name));
    paint_check(ui, &response, rect, all);
    if !response.clicked() {
        return;
    }
    let outcome = if all {
        model.selection_mut().clear();
        Ok(())
    } else {
        model
            .selection_mut()
            .select_all((0..loaded).map(|index| rows.id(index)))
    };
    note_selection(pass, outcome);
}

fn paint_check(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect, checked: bool) {
    let visuals = ui.visuals();
    let square = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(CHECK_SIZE));
    let stroke = if response.has_focus() {
        visuals.selection.stroke
    } else {
        visuals.widgets.inactive.fg_stroke
    };
    let painter = ui.painter();
    painter.rect_stroke(square, 3.0, stroke, egui::StrokeKind::Inside);
    if checked {
        painter.rect_filled(square.shrink(4.0), 2.0, visuals.selection.bg_fill);
    }
}

fn note_selection<Q, I>(pass: &mut Pass<'_, Q, I>, outcome: Result<(), SelectionRefusal>) {
    pass.memory.notice = match outcome {
        Ok(()) => pass
            .memory
            .notice
            .filter(|notice| *notice != Notice::SelectionCap),
        Err(SelectionRefusal::CapReached { .. }) => Some(Notice::SelectionCap),
    };
}

fn group_line<Q, I>(
    ui: &mut egui::Ui,
    model: &mut GridModel<Q, I>,
    pass: &mut Pass<'_, Q, I>,
    group: &GroupHeader,
) where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let texts = pass.spec.texts;
    let collapsed = model.is_group_collapsed(&group.key);
    let name = match group.count {
        Some(count) => {
            let n = count.to_string();
            texts.tr_plural(
                "grid.group.named",
                count,
                &[("label", &group.label), ("n", &n)],
            )
        }
        None => group.label.clone(),
    };
    let width = row_width(model, pass.fill);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), egui::Sense::hover());
    let id = group_id(pass.spec.id_salt, &group.key);
    let response = ui.interact(rect, id, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_expanded(!collapsed));
    paint_group(ui, &response, rect, &name, collapsed);
    if response.clicked() {
        model.toggle_group_collapsed(&group.key);
    }
}

fn paint_group(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    name: &str,
    collapsed: bool,
) {
    let visuals = ui.visuals();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, visuals.faint_bg_color);
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let centre = egui::pos2(rect.left() + CELL_INSET + 6.0, rect.center().y);
    let points = if collapsed {
        vec![
            egui::pos2(centre.x - 3.0, centre.y - 4.5),
            egui::pos2(centre.x - 3.0, centre.y + 4.5),
            egui::pos2(centre.x + 4.0, centre.y),
        ]
    } else {
        vec![
            egui::pos2(centre.x - 4.5, centre.y - 3.0),
            egui::pos2(centre.x + 4.5, centre.y - 3.0),
            egui::pos2(centre.x, centre.y + 4.0),
        ]
    };
    painter.add(egui::Shape::convex_polygon(
        points,
        visuals.text_color(),
        egui::Stroke::NONE,
    ));
    let font = egui::TextStyle::Body.resolve(ui.style());
    let at = egui::pos2(rect.left() + CELL_INSET + 20.0, rect.center().y);
    painter.text(
        at,
        egui::Align2::LEFT_CENTER,
        name,
        font,
        visuals.strong_text_color(),
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            0.0,
            visuals.selection.stroke,
            egui::StrokeKind::Inside,
        );
    }
}

fn row_width<Q: GridQuery, I: Ord + Clone>(model: &GridModel<Q, I>, fill: f32) -> f32 {
    let widths: f32 = model
        .layout()
        .visible()
        .map(|entry| (f32::from(entry.width) * fill).round())
        .sum();
    CHECK_COLUMN + widths
}

fn row_line<Q, I>(
    ui: &mut egui::Ui,
    model: &mut GridModel<Q, I>,
    pass: &mut Pass<'_, Q, I>,
    index: usize,
) where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let record = pass.rows.id(index);
    let chosen = model.selection().contains(&record);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(row_width(model, pass.fill), ROW_HEIGHT),
        egui::Sense::hover(),
    );
    let id = row_id(pass.spec.id_salt, &record);
    let response = ui.interact(rect, id, egui::Sense::click());
    let box_rect = egui::Rect::from_min_size(rect.min, egui::vec2(CHECK_COLUMN, ROW_HEIGHT));
    let check = ui.interact(box_rect, id.with("check"), egui::Sense::click());
    let cells = paint_row(ui, model, pass, index, rect, &response, chosen);
    let named: Vec<&str> = cells
        .iter()
        .map(String::as_str)
        .filter(|text| !text.is_empty())
        .collect();
    let name = named.join(", ");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, chosen, &name)
    });
    let label = pass
        .spec
        .texts
        .tr_args("grid.select.row", &[("row", &name)]);
    check.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, chosen, &label)
    });
    paint_check(ui, &check, box_rect, chosen);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let modifiers = ui.input(|input| input.modifiers);
    let by_enter = response.clicked() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let outcome = if check.clicked() {
        Some(toggle_row(model, pass, index, &record, modifiers.shift))
    } else if by_enter || response.double_clicked() {
        pass.actions.push(GridAction::Open(record));
        None
    } else if response.clicked() {
        Some(click_row(model, pass, index, record, modifiers))
    } else {
        None
    };
    if let Some(outcome) = outcome {
        note_selection(pass, outcome);
    }
}

type Outcome = Result<(), SelectionRefusal>;

fn toggle_row<Q, I>(
    model: &mut GridModel<Q, I>,
    pass: &mut Pass<'_, Q, I>,
    index: usize,
    record: &I,
    range: bool,
) -> Outcome
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    if range {
        return select_range(model, pass, index);
    }
    pass.memory.anchor = Some(index);
    model.selection_mut().toggle(record.clone())
}

/// A plain click selects this row alone; Ctrl toggles it; Shift extends.
fn click_row<Q, I>(
    model: &mut GridModel<Q, I>,
    pass: &mut Pass<'_, Q, I>,
    index: usize,
    record: I,
    modifiers: egui::Modifiers,
) -> Outcome
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    if modifiers.shift {
        return select_range(model, pass, index);
    }
    pass.memory.anchor = Some(index);
    if modifiers.command {
        return model.selection_mut().toggle(record);
    }
    model.selection_mut().clear();
    model.selection_mut().select(record)
}

fn select_range<Q, I>(
    model: &mut GridModel<Q, I>,
    pass: &mut Pass<'_, Q, I>,
    index: usize,
) -> Outcome
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let anchor = pass
        .memory
        .anchor
        .unwrap_or(index)
        .min(pass.rows.len().saturating_sub(1));
    let (first, last) = (anchor.min(index), anchor.max(index));
    let rows = pass.rows;
    let ids: Vec<I> = (first..=last).map(|position| rows.id(position)).collect();
    pass.memory.anchor = Some(anchor);
    model.selection_mut().select_all(ids)
}

/// Paints a row and returns its cell texts: its accessible name.
fn paint_row<Q, I>(
    ui: &mut egui::Ui,
    model: &GridModel<Q, I>,
    pass: &Pass<'_, Q, I>,
    index: usize,
    rect: egui::Rect,
    response: &egui::Response,
    chosen: bool,
) -> Vec<String>
where
    Q: GridQuery,
    I: Ord + Clone,
{
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    if chosen {
        painter.rect_filled(rect, 0.0, visuals.selection.bg_fill.gamma_multiply(0.4));
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    }
    painter.hline(
        rect.x_range(),
        rect.bottom(),
        visuals.widgets.noninteractive.bg_stroke,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            0.0,
            visuals.selection.stroke,
            egui::StrokeKind::Inside,
        );
    }
    let mut x = rect.left() + CHECK_COLUMN;
    let mut texts = Vec::new();
    for entry in model.layout().visible() {
        let cell = pass.rows.cell(index, &entry.id);
        let width = (f32::from(entry.width) * pass.fill).round();
        let area =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, ROW_HEIGHT));
        let numeric = pass
            .spec
            .columns
            .iter()
            .any(|info| info.id == entry.id && info.numeric);
        paint_cell(
            ui,
            area.shrink2(egui::vec2(CELL_INSET, 0.0)),
            &cell,
            numeric,
        );
        texts.push(cell.text);
        x += width;
    }
    texts
}

fn paint_cell(ui: &mut egui::Ui, area: egui::Rect, cell: &Cell, numeric: bool) {
    let layout = if numeric {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    };
    let builder = egui::UiBuilder::new().max_rect(area).layout(layout);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(area.intersect(ui.clip_rect()));
        match cell.tone {
            Some(tone) => {
                status::label(ui, tone, &cell.text);
            }
            None => {
                ui.add(egui::Label::new(&cell.text).truncate().selectable(false));
            }
        }
    });
}

/// The count of loaded rows, never presented as the total (C42).
fn footer<Q, I>(ui: &mut egui::Ui, model: &GridModel<Q, I>, pass: &mut Pass<'_, Q, I>)
where
    Q: GridQuery,
    I: Ord + Clone + Hash,
{
    let texts = pass.spec.texts;
    ui.separator();
    ui.horizontal(|ui| {
        match model.footer() {
            Some(FooterCount::Loaded(loaded)) => {
                let n = loaded.to_string();
                ui.weak(texts.tr_plural("grid.footer.loaded", loaded as u64, &[("n", &n)]));
            }
            Some(FooterCount::OfTotal { loaded, total }) => {
                let (loaded, shown) = (loaded.to_string(), total.to_string());
                let args = [("loaded", loaded.as_str()), ("total", shown.as_str())];
                ui.weak(texts.tr_plural("grid.footer.of_total", total, &args));
            }
            None => {}
        }
        if pass.spec.has_more && ui.button(texts.tr("grid.footer.more")).clicked() {
            pass.actions.push(GridAction::More);
        }
    });
}
