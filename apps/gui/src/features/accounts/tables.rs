//! The three tables of the accounts module on the shared grid core (C38 to
//! C40, C42). The backend gives their lines no key and none opens a record, so
//! they are read-only: no lead column, no selection, no intent about a line.
// <!-- CANON GAP: a read-only list without a stable key still has a keyboard
// cursor. Its identity here is the position among the loaded lines, which holds
// while pages are only appended; a list read again starts without a cursor. -->

use eframe::egui;
use wl_backend_api::ColumnId;

use crate::i18n::Catalog;
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::grid::{GridCore, SelectionMode};

/// The narrowest a column can be made.
const MIN_WIDTH: u16 = 64;

/// One column: its id, the context of its title and its default width.
pub struct Column {
    id: &'static str,
    title: &'static str,
    width: u16,
    numeric: bool,
}

const fn text(id: &'static str, title: &'static str, width: u16) -> Column {
    Column {
        id,
        title,
        width,
        numeric: false,
    }
}

/// Right-aligned, as amounts are.
const fn number(id: &'static str, title: &'static str, width: u16) -> Column {
    Column {
        numeric: true,
        ..text(id, title, width)
    }
}

/// The default widths of each table add up to 750pt at most (AM-05).
const ACTIVITY: [Column; 7] = [
    text("record", "accounts.column.record", 104),
    text("type", "accounts.column.type", 96),
    text("date", "accounts.column.date", 88),
    number("amount", "accounts.column.amount", 112),
    number("base", "accounts.column.base", 112),
    number("open", "accounts.column.open", 112),
    text("notes", "accounts.column.notes", 120),
];

const POSITIONS: [Column; 7] = [
    text("record", "accounts.column.record", 96),
    text("type", "accounts.column.type", 96),
    number("exposure", "accounts.column.exposure", 104),
    number("historical", "accounts.column.historical", 104),
    text("rate", "accounts.field.rate", 144),
    number("current", "accounts.column.current", 96),
    number("potential", "accounts.figure.potential", 110),
];

const REALIZED: [Column; 7] = [
    text("record", "accounts.column.record", 96),
    text("movement", "accounts.column.movement", 96),
    text("date", "accounts.column.date", 88),
    number("difference", "accounts.column.difference", 150),
    text("cause", "accounts.column.cause", 80),
    text("document_rate", "accounts.column.document_rate", 120),
    text("movement_rate", "accounts.column.movement_rate", 120),
];

/// What one table keeps between frames.
pub struct Table {
    columns: &'static [Column],
    salt: &'static str,
    /// The catalog context of the name the table is announced under.
    label: &'static str,
    core: GridCore<usize>,
    /// A following page is on its way.
    pub loading: bool,
}

impl Table {
    fn new(salt: &'static str, label: &'static str, columns: &'static [Column]) -> Self {
        let defs = columns.iter().map(|column| ColumnDef {
            id: ColumnId::new(column.id).expect("a column id of this module"),
            min_width: MIN_WIDTH,
            default_width: column.width,
        });
        let core = GridCore::new(defs.collect(), SelectionMode::None)
            .expect("the columns of this module fit");
        Self {
            columns,
            salt,
            label,
            core,
            loading: false,
        }
    }

    /// The lines are read again: the cursor was on a line of the old ones.
    pub fn reset(&mut self) {
        self.core.set_cursor(None);
        self.loading = false;
    }

    /// A page arrived: this many lines are loaded.
    pub fn loaded(&mut self, count: usize, total: Option<u64>) {
        let lines: Vec<usize> = (0..count).collect();
        self.core.loaded(&lines, total);
        self.loading = false;
    }

    #[cfg(test)]
    pub fn cursor(&self) -> Option<usize> {
        self.core.cursor().copied()
    }

    /// Draws the loaded lines; `true` when the next page is asked for. `cell`
    /// gives the text of a line under a column id.
    pub fn show<T>(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[T],
        has_more: bool,
        cell: impl Fn(&T, &str) -> Cell,
        texts: &'static Catalog,
    ) -> bool {
        let columns: Vec<ColumnInfo> = self
            .columns
            .iter()
            .map(|column| ColumnInfo {
                id: ColumnId::new(column.id).expect("a column id of this module"),
                title: texts.tr(column.title).to_owned(),
                numeric: column.numeric,
            })
            .collect();
        let spec = CoreSpec {
            id_salt: self.salt,
            columns: &columns,
            label: texts.tr(self.label),
            has_more,
            loading: self.loading,
            texts,
        };
        let lines = Lines { rows, cell };
        let actions = core_view::show(ui, &mut self.core, &lines, &spec);
        actions.contains(&CoreAction::More)
    }
}

struct Lines<'a, T, F> {
    rows: &'a [T],
    cell: F,
}

impl<T, F: Fn(&T, &str) -> Cell> GridRows<usize> for Lines<'_, T, F> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> usize {
        index
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        (self.cell)(&self.rows[index], column.as_str())
    }
}

/// The statement lines, the valuation positions and the realized differences.
pub struct Tables {
    pub activity: Table,
    pub positions: Table,
    pub realized: Table,
}

impl Default for Tables {
    fn default() -> Self {
        Self {
            activity: Table::new("account-activity", "accounts.title", &ACTIVITY),
            positions: Table::new("valuation-positions", "accounts.tab.valuation", &POSITIONS),
            realized: Table::new("realized-fx", "accounts.tab.realized", &REALIZED),
        }
    }
}
