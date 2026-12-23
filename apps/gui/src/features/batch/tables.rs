//! The read-only grids of the batch previews and of the report (C38 to C42).
//! No row of them has a selectable record (FR-12): a key only identifies the
//! drawn row, and nothing selects or acts on it.

use std::hash::Hash;

use eframe::egui;
use wl_backend_api::{ClientId, ColumnId, JobId};

use crate::i18n::Catalog;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::core_view::{self, CoreSpec};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::metrics::{CONTROL_HEIGHT, ROW_HEIGHT};

// <!-- CANON GAP: C38 gives no height for grids stacked in a wizard page. A
// grid is as tall as its rows, up to ten, and scrolls beyond them. -->
const VISIBLE_ROWS: usize = 10;
/// Header, footer and scroll bar, with room to spare.
const AROUND_ROWS: f32 = CONTROL_HEIGHT * 3.0;
const MIN_WIDTH: u16 = 64;

/// One column: its id, the context of its title, its width and whether it is
/// right-aligned.
pub struct Spec {
    id: &'static str,
    title: &'static str,
    width: u16,
    numeric: bool,
}

const fn text(id: &'static str, title: &'static str, width: u16) -> Spec {
    Spec {
        id,
        title,
        width,
        numeric: false,
    }
}

const fn number(id: &'static str, title: &'static str, width: u16) -> Spec {
    Spec {
        numeric: true,
        ..text(id, title, width)
    }
}

// The widths of one grid add up to at most 750 (AM-05).
pub const DRAFTS: &[Spec] = &[
    text("client", "batch.column.client", 176),
    text("currency", "batch.column.currency", 80),
    number("eligible", "batch.column.eligible", 80),
    number("total", "batch.column.total", 128),
    text("jobs", "batch.column.jobs", 280),
];

pub const EXCLUDED: &[Spec] = &[
    text("job", "batch.column.job", 320),
    text("reason", "batch.column.reason", 320),
];

pub const PAYMENTS: &[Spec] = &[
    text("client", "batch.column.client", 136),
    text("invoice", "batch.column.invoice", 112),
    number("received", "batch.column.received", 112),
    number("allocation", "batch.column.allocation", 112),
    number("remaining", "batch.column.remaining", 112),
    text("eligibility", "batch.column.eligibility", 160),
];

pub const REPORT: &[Spec] = &[
    text("item", "batch.column.item", 240),
    text("result", "batch.column.result", 144),
    text("reason", "batch.column.reason", 232),
    text("status", "batch.column.status", 128),
];

fn column(spec: &Spec) -> ColumnId {
    ColumnId::new(spec.id).expect("a column id")
}

fn read_only<I: Ord + Clone>(specs: &[Spec]) -> GridCore<I> {
    let defs = specs.iter().map(|spec| ColumnDef {
        id: column(spec),
        min_width: MIN_WIDTH,
        default_width: spec.width,
    });
    GridCore::new(defs.collect(), SelectionMode::None).expect("a valid catalogue")
}

/// The layout and cursor of each grid.
pub struct Tables {
    /// Keyed by the client and currency a draft is made for.
    pub drafts: GridCore<(ClientId, String)>,
    pub excluded: GridCore<JobId>,
    /// Keyed by the item position the backend replies with.
    pub payments: GridCore<u32>,
    pub report: GridCore<u32>,
}

impl Default for Tables {
    fn default() -> Self {
        Self {
            drafts: read_only(DRAFTS),
            excluded: read_only(EXCLUDED),
            payments: read_only(PAYMENTS),
            report: read_only(REPORT),
        }
    }
}

/// Rows read from what the model holds, only for those drawn.
pub struct Rows<K, C> {
    pub len: usize,
    pub key: K,
    /// The cell of a row in the column with this id.
    pub cell: C,
}

impl<I, K, C> GridRows<I> for Rows<K, C>
where
    K: Fn(usize) -> I,
    C: Fn(usize, &str) -> Cell,
{
    fn len(&self) -> usize {
        self.len
    }

    fn id(&self, index: usize) -> I {
        (self.key)(index)
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        (self.cell)(index, column.as_str())
    }
}

/// Draws header, rows and footer. All rows are loaded at once, so there is
/// nothing to ask for.
pub fn show<I: Ord + Clone + Hash>(
    ui: &mut egui::Ui,
    id_salt: &str,
    core: &mut GridCore<I>,
    specs: &[Spec],
    rows: &dyn GridRows<I>,
    texts: &'static Catalog,
) {
    let ids: Vec<I> = (0..rows.len()).map(|index| rows.id(index)).collect();
    core.loaded(&ids, None);
    let columns: Vec<ColumnInfo> = specs
        .iter()
        .map(|spec| ColumnInfo {
            id: column(spec),
            title: texts.tr(spec.title).to_owned(),
            numeric: spec.numeric,
        })
        .collect();
    let spec = CoreSpec {
        id_salt,
        columns: &columns,
        label: texts.tr("batch.title"),
        has_more: false,
        loading: false,
        texts,
    };
    let height = rows.len().min(VISIBLE_ROWS) as f32 * ROW_HEIGHT + AROUND_ROWS;
    ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
        core_view::show(ui, core, rows, &spec);
    });
}
