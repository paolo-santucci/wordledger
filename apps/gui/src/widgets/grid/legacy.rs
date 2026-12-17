//! The paged data grid (C38 to C40, C42). Only the visible rows are laid out.
//! The backend fixes the order, so the headers do not sort.
// UI-CANON-0.7 amendment AM-05 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the legacy grid has no column sorting, filtering or resizing; the
// shared grid is the rule.

use eframe::egui;

use crate::i18n::Catalog;
use crate::widgets::metrics::{CONTROL_HEIGHT, FIELD_GAP, ROW_HEIGHT};
use crate::widgets::scroll;
use crate::widgets::status::{self, Tone};

pub struct Column<'a> {
    title: &'a str,
    width: f32,
    numeric: bool,
}

impl<'a> Column<'a> {
    pub fn text(title: &'a str, width: f32) -> Self {
        Self {
            title,
            width,
            numeric: false,
        }
    }

    /// Right-aligned, as amounts are.
    pub fn number(title: &'a str, width: f32) -> Self {
        Self {
            numeric: true,
            ..Self::text(title, width)
        }
    }
}

/// The cells of one row, in column order. The first one names the row.
pub struct Row {
    cells: Vec<(Option<Tone>, String)>,
}

impl Row {
    pub fn new<S: Into<String>>(cells: impl IntoIterator<Item = S>) -> Self {
        let cells = cells.into_iter().map(|cell| (None, cell.into()));
        Self {
            cells: cells.collect(),
        }
    }

    pub fn status(mut self, tone: Tone, text: impl Into<String>) -> Self {
        self.cells.push((Some(tone), text.into()));
        self
    }

    fn name(&self) -> String {
        let cells: Vec<&str> = self.cells.iter().map(|(_, text)| text.as_str()).collect();
        cells.join(", ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridEvent {
    Select(usize),
    /// Enter or a double click.
    Open(usize),
    More,
}

#[allow(clippy::too_many_arguments, reason = "one call per list view")]
pub fn show(
    ui: &mut egui::Ui,
    id_salt: &str,
    columns: &[Column],
    count: usize,
    selected: Option<usize>,
    has_more: bool,
    row: impl Fn(usize) -> Row,
    texts: &'static Catalog,
) -> Option<GridEvent> {
    let mut event = None;
    let columns_area = egui::ScrollArea::horizontal()
        .scroll_source(scroll::SOURCE)
        .id_salt((id_salt, "columns"))
        .show(ui, |ui| {
            header(ui, columns);
            let footer = CONTROL_HEIGHT + FIELD_GAP;
            let rows_area = egui::ScrollArea::vertical()
                .scroll_source(scroll::SOURCE)
                .id_salt((id_salt, "rows"))
                .max_height((ui.available_height() - footer).max(ROW_HEIGHT * 3.0))
                .show_rows(ui, ROW_HEIGHT, count, |ui, visible| {
                    for index in visible {
                        let chosen = selected == Some(index);
                        let shown = show_row(ui, columns, &row(index), chosen);
                        event = row_event(ui, &shown, index).or(event);
                    }
                });
            scroll::unfocusable(ui, rows_area.id);
        });
    scroll::unfocusable(ui, columns_area.id);
    footer(ui, count, has_more, texts).or(event)
}

fn header(ui: &mut egui::Ui, columns: &[Column]) {
    ui.horizontal(|ui| {
        for column in columns {
            cell(ui, column, |ui| {
                ui.weak(column.title);
            });
        }
    });
    ui.separator();
}

fn cell<R>(ui: &mut egui::Ui, column: &Column, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let layout = if column.numeric {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    };
    let size = egui::vec2(column.width, ROW_HEIGHT);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(column.width);
        add(ui)
    })
    .inner
}

/// The first cell is the one control of the row and is read with all of it.
fn show_row(ui: &mut egui::Ui, columns: &[Column], row: &Row, selected: bool) -> egui::Response {
    let shown = ui.horizontal(|ui| {
        let mut cells = columns.iter().zip(&row.cells);
        let first = cells.next().map(|(column, (_, text))| {
            let size = egui::vec2(column.width, ROW_HEIGHT);
            ui.add_sized(size, egui::Button::selectable(selected, text).truncate())
        });
        for (column, (tone, text)) in cells {
            cell(ui, column, |ui| match tone {
                Some(tone) => status::label(ui, *tone, text),
                None => ui.add(egui::Label::new(text).truncate()),
            });
        }
        first.unwrap_or_else(|| ui.label(""))
    });
    let response = shown.inner;
    let name = row.name();
    response.widget_info(|| {
        let kind = egui::WidgetType::SelectableLabel;
        egui::WidgetInfo::selected(kind, true, selected, &name)
    });
    response.on_hover_text(name)
}

fn row_event(ui: &egui::Ui, row: &egui::Response, index: usize) -> Option<GridEvent> {
    if row.gained_focus() {
        row.scroll_to_me(None);
    }
    // egui reports Enter on a focused control as a click.
    let by_enter = row.clicked() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if by_enter || row.double_clicked() {
        Some(GridEvent::Open(index))
    } else {
        row.clicked().then_some(GridEvent::Select(index))
    }
}

/// The count of loaded rows, never presented as the total.
fn footer(
    ui: &mut egui::Ui,
    count: usize,
    has_more: bool,
    texts: &'static Catalog,
) -> Option<GridEvent> {
    ui.separator();
    ui.horizontal(|ui| {
        let n = count.to_string();
        let loaded = texts.tr_plural("shell.grid.loaded", count as u64, &[("n", &n)]);
        ui.weak(loaded);
        let more = has_more && ui.button(texts.tr("shell.grid.more")).clicked();
        more.then_some(GridEvent::More)
    })
    .inner
}
