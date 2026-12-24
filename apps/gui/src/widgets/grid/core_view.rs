//! The view of the query-free grid core (C38 to C40, C42, AM-19): header, rows
//! and footer over `core::GridCore`, with nothing that sorts or groups.
//!
//! The row area is one focusable widget, so a grid is one Tab stop (FR-09).
//! Its rows are accessibility children of it and take the pointer only; the
//! cursor row is its active descendant. Only the rows in view are read.
// <!-- CANON GAP: C71 and bible 4.4 give no key that reaches the column
// settings of a grid that is one Tab stop. Shift+F10, the platform key of a
// context menu, opens them from the focused row area. -->
// <!-- CANON GAP: C41 asks for "select all loaded"; the core has no control
// for it, as one in the header would be a second Tab stop. -->

#![allow(dead_code, reason = "no list draws a core yet")]

use std::hash::Hash;

use eframe::egui::{self, accesskit};
use wl_backend_api::ColumnId;

use super::core::{FooterCount, GridCore, SelectRefusal, SelectionMode};
use super::header::{self, HeaderAction, HeaderColumn};
use super::layout::LayoutRefusal;
use super::view::{self, ColumnInfo, GridRows, PaintCell, RowPaint, row_id};
use crate::i18n::Catalog;
use crate::widgets::metrics::ROW_HEIGHT;
use crate::widgets::scroll;

/// The width of the lead column, as `view::paint_row` draws it.
const LEAD: f32 = 36.0;
/// The widest a column is drawn, relative to its stored width.
const MAX_FILL: f32 = 1.6;

pub struct CoreSpec<'a> {
    /// Stable for each route and list.
    pub id_salt: &'a str,
    pub columns: &'a [ColumnInfo],
    /// The accessible name of the list: the grid is announced under it. A
    /// translated text of the list's own module, never empty.
    pub label: &'a str,
    pub has_more: bool,
    /// More rows are on their way; the rows shown stay.
    pub loading: bool,
    pub texts: &'static Catalog,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreAction<I> {
    /// A click or Space on a row.
    Selected(I),
    /// Enter or a double click on a row.
    Open(I),
    More,
}

/// A keyboard move of the cursor; a page is a number of rows.
#[derive(Debug, Clone, Copy)]
enum Nav {
    Up,
    Down,
    First,
    Last,
    PageUp(usize),
    PageDown(usize),
}

/// The rows of one page: one short of the view, so that a row stays in sight.
fn page_size(visible: f32) -> usize {
    ((visible / ROW_HEIGHT) as usize).saturating_sub(1).max(1)
}

/// The row a move reaches, without wrapping. `None` without rows, or when the
/// cursor is no longer loaded.
fn navigate<I: PartialEq>(rows: &dyn GridRows<I>, cursor: Option<&I>, nav: Nav) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    let Some(cursor) = cursor else {
        return Some(if matches!(nav, Nav::Last) { last } else { 0 });
    };
    let at = position(rows, cursor)?;
    Some(match nav {
        Nav::Up => at.saturating_sub(1),
        Nav::Down => (at + 1).min(last),
        Nav::First => 0,
        Nav::Last => last,
        Nav::PageUp(page) => at.saturating_sub(page),
        Nav::PageDown(page) => (at + page).min(last),
    })
}

/// Reads ids until the one wanted; for events only, never for a plain frame.
fn position<I: PartialEq>(rows: &dyn GridRows<I>, wanted: &I) -> Option<usize> {
    (0..rows.len()).find(|&index| rows.id(index) == *wanted)
}

/// What the grid keeps between frames.
#[derive(Clone, Copy, Default)]
struct Memory {
    notice: Option<Notice>,
    settings_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notice {
    SelectionCap,
    LastColumn,
}

/// A visible column, resolved once a frame.
struct Drawn {
    id: ColumnId,
    width: f32,
    numeric: bool,
}

struct Pass<'a, I> {
    spec: &'a CoreSpec<'a>,
    rows: &'a dyn GridRows<I>,
    len: usize,
    body: egui::Id,
    memory: Memory,
    actions: Vec<CoreAction<I>>,
    /// How much wider than stored the columns are drawn (1 when narrow).
    fill: f32,
}

/// Draws header, rows and footer and returns what the user asked for, in
/// order. Loading, empty, no-match and error states are the caller's (FR-14).
pub fn show<I: Ord + Clone + Hash>(
    ui: &mut egui::Ui,
    core: &mut GridCore<I>,
    rows: &dyn GridRows<I>,
    spec: &CoreSpec,
) -> Vec<CoreAction<I>> {
    let memory_id = egui::Id::new((spec.id_salt, "core-memory"));
    let mut pass = Pass {
        spec,
        rows,
        len: rows.len(),
        body: egui::Id::new((spec.id_salt, "body")),
        memory: ui
            .data(|data| data.get_temp::<Memory>(memory_id))
            .unwrap_or_default(),
        actions: Vec::new(),
        fill: 1.0,
    };
    notice(ui, &pass);
    table(ui, core, &mut pass);
    footer(ui, core, &mut pass);
    ui.data_mut(|data| data.insert_temp(memory_id, pass.memory));
    pass.actions
}

fn notice<I>(ui: &mut egui::Ui, pass: &Pass<'_, I>) {
    let texts = pass.spec.texts;
    let text = match pass.memory.notice {
        Some(Notice::SelectionCap) => {
            let cap = super::selection::MAX_SELECTED.to_string();
            texts.tr_args("grid.selection.cap", &[("cap", &cap)])
        }
        Some(Notice::LastColumn) => texts.tr("grid.columns.last_visible").to_owned(),
        None => return,
    };
    ui.colored_label(ui.visuals().warn_fg_color, format!("\u{26a0} {text}"));
}

fn lead_width<I: Ord + Clone>(core: &GridCore<I>) -> f32 {
    match core.mode() {
        SelectionMode::None => 0.0,
        SelectionMode::Single | SelectionMode::Multi => LEAD,
    }
}

fn table<I: Ord + Clone + Hash>(ui: &mut egui::Ui, core: &mut GridCore<I>, pass: &mut Pass<'_, I>) {
    let salt = pass.spec.id_salt;
    let lead = lead_width(core);
    let stored: f32 = core
        .layout()
        .visible()
        .map(|entry| f32::from(entry.width))
        .sum();
    let room = ui.available_width() - lead - ui.spacing().scroll.bar_width * 2.0;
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
            head(ui, core, pass);
            body(ui, core, pass);
        });
    scroll::unfocusable(ui, area.id);
}

fn head<I: Ord + Clone>(ui: &mut egui::Ui, core: &mut GridCore<I>, pass: &mut Pass<'_, I>) {
    let shown: Vec<HeaderColumn> = core
        .layout()
        .visible()
        .map(|entry| {
            let info = pass.spec.columns.iter().find(|info| info.id == entry.id);
            HeaderColumn {
                id: entry.id.clone(),
                title: info.map_or_else(|| entry.id.as_str().to_owned(), |i| i.title.clone()),
                width: (f32::from(entry.width) * pass.fill).round() as u16,
                numeric: info.is_some_and(|info| info.numeric),
                sortable: false,
                sort: None,
            }
        })
        .collect();
    let lead = lead_width(core);
    header::band(ui, |ui| {
        ui.allocate_exact_size(egui::vec2(lead, view::HEADER_HEIGHT), egui::Sense::hover());
        for action in header::core_columns(ui, pass.spec.id_salt, &shown, pass.spec.texts) {
            apply_header(core, pass, action);
        }
    });
}

fn apply_header<I: Ord + Clone>(
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    action: HeaderAction,
) {
    match action {
        HeaderAction::Intent(column, intent) => match core.apply_column(&column, intent) {
            Err(LayoutRefusal::LastVisible) => pass.memory.notice = Some(Notice::LastColumn),
            Err(_) => {}
            Ok(()) => pass.memory.notice = pass.memory.notice.filter(|n| *n != Notice::LastColumn),
        },
        HeaderAction::Resize(column, width) => {
            // The pointer moves the drawn width; the core keeps the stored one.
            let stored = (f32::from(width) / pass.fill).round() as u16;
            let _ = core.resize_column(&column, stored);
        }
        // The core header offers neither (FR-11).
        HeaderAction::Sort(_) | HeaderAction::Group(_) => {}
    }
}

/// The virtualized rows, bounded to the free height with at least three of
/// them, so that no second vertical scroll is needed around the grid.
fn body<I: Ord + Clone + Hash>(ui: &mut egui::Ui, core: &mut GridCore<I>, pass: &mut Pass<'_, I>) {
    // Read while the spacing is still the page's: the footer lies outside.
    let footer = header::footer_reserve(ui);
    // Before `show_rows`, which reads it to place the rows: they touch.
    ui.spacing_mut().item_spacing.y = 0.0;
    let max_height = (ui.available_height() - footer).max(ROW_HEIGHT * 3.0);
    let columns: Vec<Drawn> = core
        .layout()
        .visible()
        .map(|entry| Drawn {
            id: entry.id.clone(),
            width: (f32::from(entry.width) * pass.fill).round(),
            numeric: pass
                .spec
                .columns
                .iter()
                .any(|info| info.id == entry.id && info.numeric),
        })
        .collect();
    let width = lead_width(core) + columns.iter().map(|column| column.width).sum::<f32>();
    let area = egui::ScrollArea::vertical()
        .scroll_source(scroll::SOURCE)
        .id_salt((pass.spec.id_salt, "rows"))
        .max_height(max_height)
        .show_rows(ui, ROW_HEIGHT, pass.len, |ui, visible| {
            if pass.len == 0 {
                return;
            }
            // Where row 0 is, on screen or not.
            let top = ui.cursor().top() - visible.start as f32 * ROW_HEIGHT;
            let response = body_stop(ui, pass.body, pass.spec.label);
            let height = max_height.min(pass.len as f32 * ROW_HEIGHT);
            let moved = keys(ui, core, pass, &response, page_size(height));
            let revealed = core.take_reveal().and_then(|id| position(pass.rows, &id));
            if let Some(index) = moved.or(revealed) {
                reveal(ui, top + index as f32 * ROW_HEIGHT);
            }
            rows(ui, core, pass, &columns, width, visible);
            settings(ui, core, pass, &response);
        });
    scroll::unfocusable(ui, area.id);
}

/// The one Tab stop of the grid: the row area in view.
fn body_stop(ui: &mut egui::Ui, id: egui::Id, label: &str) -> egui::Response {
    let response = ui.interact(
        header::viewport(ui),
        id,
        egui::Sense::focusable_noninteractive(),
    );
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(accesskit::Role::Grid);
        node.set_label(label);
    });
    if response.has_focus() {
        let filter = egui::EventFilter {
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    }
    response
}

/// Scrolls the rows, not the columns, to the row that starts at `top`.
fn reveal(ui: &egui::Ui, top: f32) {
    let across = ui.clip_rect().x_range();
    let row = egui::Rect::from_x_y_ranges(across, top..=top + ROW_HEIGHT);
    ui.scroll_to_rect(row, None);
    ui.ctx().request_repaint();
}

/// The widget keys of the focused row area (bible 4.4). Returns the row the
/// cursor moved to.
fn keys<I: Ord + Clone>(
    ui: &mut egui::Ui,
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    body: &egui::Response,
    page: usize,
) -> Option<usize> {
    if !body.has_focus() {
        return None;
    }
    let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
    let moves = [
        (egui::Key::ArrowUp, Nav::Up),
        (egui::Key::ArrowDown, Nav::Down),
        (egui::Key::Home, Nav::First),
        (egui::Key::End, Nav::Last),
        (egui::Key::PageUp, Nav::PageUp(page)),
        (egui::Key::PageDown, Nav::PageDown(page)),
    ];
    let mut moved = None;
    for (key, nav) in moves {
        if !pressed(key) {
            continue;
        }
        if let Some(index) = navigate(pass.rows, core.cursor(), nav) {
            core.set_cursor(Some(pass.rows.id(index)));
            moved = Some(index);
        }
    }
    let (space, enter) = (pressed(egui::Key::Space), pressed(egui::Key::Enter));
    let cursor = core.cursor().cloned();
    if let Some(record) = cursor
        && core.mode() != SelectionMode::None
    {
        if space {
            choose(
                core,
                pass,
                record.clone(),
                core.mode() == SelectionMode::Multi,
            );
        }
        if enter {
            pass.actions.push(CoreAction::Open(record));
        }
    }
    moved
}

/// Selects a row, or toggles it, and says so.
fn choose<I: Ord + Clone>(core: &mut GridCore<I>, pass: &mut Pass<'_, I>, record: I, toggle: bool) {
    let outcome = if toggle {
        core.selection_mut()
            .toggle(record.clone())
            .map_err(SelectRefusal::from)
    } else {
        core.select(record.clone())
    };
    note(pass, outcome);
    pass.actions.push(CoreAction::Selected(record));
}

fn note<I>(pass: &mut Pass<'_, I>, outcome: Result<(), SelectRefusal>) {
    pass.memory.notice = match outcome {
        Err(SelectRefusal::CapReached { .. }) => Some(Notice::SelectionCap),
        _ => pass.memory.notice.filter(|n| *n != Notice::SelectionCap),
    };
}

fn rows<I: Ord + Clone + Hash>(
    ui: &mut egui::Ui,
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    columns: &[Drawn],
    width: f32,
    visible: std::ops::Range<usize>,
) {
    // The rows and their texts are children of the row area in the tree.
    let builder = egui::UiBuilder::new().accessibility_parent(pass.body);
    ui.scope_builder(builder, |ui| {
        let mut cells = Vec::with_capacity(columns.len());
        for index in visible {
            let record = pass.rows.id(index);
            cells.clear();
            cells.extend(columns.iter().map(|column| PaintCell {
                cell: pass.rows.cell(index, &column.id),
                width: column.width,
                numeric: column.numeric,
            }));
            row(ui, core, pass, record, &cells, width);
        }
    });
}

fn row<I: Ord + Clone + Hash>(
    ui: &mut egui::Ui,
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    record: I,
    cells: &[PaintCell],
    width: f32,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), egui::Sense::hover());
    let id = row_id(pass.spec.id_salt, &record);
    // The pointer and assistive technology click it; Tab passes it by.
    let response = ui.interact(rect, id, egui::Sense::CLICK);
    if response.clicked() {
        clicked(ui, core, pass, record.clone(), &response);
    }
    let current = core.cursor() == Some(&record);
    let focused = current && ui.memory(|memory| memory.has_focus(pass.body));
    let selected = core.selection().contains(&record);
    ui.ctx().accesskit_node_builder(id, |node| {
        let texts = cells.iter().map(|painted| painted.cell.text.as_str());
        let named: Vec<&str> = texts.filter(|text| !text.is_empty()).collect();
        node.set_role(accesskit::Role::Row);
        node.set_label(named.join(", "));
        if core.mode() != SelectionMode::None {
            node.set_selected(selected);
        }
    });
    if current {
        ui.ctx().accesskit_node_builder(pass.body, |node| {
            node.set_active_descendant(accesskit::NodeId(id.value()));
        });
    }
    let paint = RowPaint {
        selected,
        hovered: response.hovered(),
        focused,
        check_focused: false,
        mode: view::SelectionMode::Single,
        cells,
    };
    let inside = egui::UiBuilder::new()
        .max_rect(rect)
        .accessibility_parent(id);
    paint_row(&mut ui.new_child(inside), rect, core.mode(), paint);
}

/// The paint of TASK-01. It always leaves a lead column, so a read-only list
/// paints the states on the row and the cells shifted left over that column.
fn paint_row(ui: &mut egui::Ui, rect: egui::Rect, mode: SelectionMode, paint: RowPaint) {
    match mode {
        SelectionMode::Single => view::paint_row(ui, rect, &paint),
        SelectionMode::Multi => {
            let mode = view::SelectionMode::Multi;
            view::paint_row(ui, rect, &RowPaint { mode, ..paint });
        }
        SelectionMode::None => {
            let states = RowPaint {
                cells: &[],
                ..paint
            };
            view::paint_row(ui, rect, &states);
            let content = RowPaint {
                hovered: false,
                focused: false,
                ..paint
            };
            let shifted = rect.with_min_x(rect.left() - LEAD);
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            view::paint_row(ui, shifted, &content);
        }
    }
}

/// A click focuses the row area and moves the cursor; on a list that selects,
/// it also selects (Ctrl and the check box toggle) or, twice, opens.
fn clicked<I: Ord + Clone>(
    ui: &egui::Ui,
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    record: I,
    response: &egui::Response,
) {
    ui.memory_mut(|memory| memory.request_focus(pass.body));
    let anchor = core.cursor().cloned();
    core.set_cursor(Some(record.clone()));
    if core.mode() == SelectionMode::None {
        return;
    }
    let multi = core.mode() == SelectionMode::Multi;
    let modifiers = ui.input(|input| input.modifiers);
    let on_check = response
        .interact_pointer_pos()
        .is_some_and(|at| at.x < response.rect.left() + LEAD);
    if response.double_clicked() && !(multi && on_check) {
        pass.actions.push(CoreAction::Open(record));
    } else if multi && modifiers.shift {
        select_range(core, pass, anchor.as_ref(), &record);
        pass.actions.push(CoreAction::Selected(record));
    } else {
        choose(core, pass, record, multi && (modifiers.command || on_check));
    }
}

/// C41: every loaded row from the cursor to the clicked one.
fn select_range<I: Ord + Clone>(
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    anchor: Option<&I>,
    record: &I,
) {
    let Some(to) = position(pass.rows, record) else {
        return;
    };
    let from = anchor.and_then(|id| position(pass.rows, id)).unwrap_or(to);
    let ids = (from.min(to)..=from.max(to)).map(|index| pass.rows.id(index));
    let outcome = core.selection_mut().select_all(ids);
    note(pass, outcome.map_err(SelectRefusal::from));
}

/// The column settings (C71), opened from the row area with Shift+F10.
fn settings<I: Ord + Clone>(
    ui: &mut egui::Ui,
    core: &mut GridCore<I>,
    pass: &mut Pass<'_, I>,
    body: &egui::Response,
) {
    let asked = body.has_focus()
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10));
    let was_open = pass.memory.settings_open;
    let mut open = was_open || asked;
    let mut actions = Vec::new();
    egui::Popup::new(
        pass.body.with("columns"),
        ui.ctx().clone(),
        body,
        body.layer_id,
    )
    .kind(egui::PopupKind::Menu)
    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
    .open_bool(&mut open)
    .show(|ui| {
        let entries = core.layout().entries();
        actions = header::column_settings(ui, entries, pass.spec.columns, pass.spec.texts, asked);
    });
    for action in actions {
        apply_header(core, pass, action);
    }
    if was_open && !open {
        ui.memory_mut(|memory| memory.request_focus(pass.body));
    }
    pass.memory.settings_open = open;
    crate::shell::keys::note_own_popup(ui.ctx(), open);
}

/// The count of loaded rows, never presented as the total (C42).
fn footer<I: Ord + Clone>(ui: &mut egui::Ui, core: &GridCore<I>, pass: &mut Pass<'_, I>) {
    let texts = pass.spec.texts;
    ui.separator();
    ui.horizontal(|ui| {
        match core.footer() {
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
        if pass.spec.loading {
            ui.spinner();
            ui.label(texts.tr("grid.loading"));
        }
        let more = || egui::Button::new(texts.tr("grid.footer.more"));
        if pass.spec.has_more && ui.add_enabled(!pass.spec.loading, more()).clicked() {
            pass.actions.push(CoreAction::More);
        }
    });
}

#[cfg(test)]
#[path = "core_view_tests.rs"]
mod tests;
