//! The query-free grid state (C38 to C42, AM-05). Nothing here names a query,
//! a sort key or a backend operation (FR-03).

use wl_backend_api::{ColumnId, ColumnState};

use super::core::{FooterCount, GridCore, SelectRefusal, SelectionMode};
use super::layout::{ColumnDef, ColumnIntent, LayoutRefusal};
use super::selection::{MAX_SELECTED, Selection};

fn id(text: &str) -> ColumnId {
    ColumnId::new(text).expect("a column identifier")
}

fn columns(specs: &[(&str, u16, u16)]) -> Vec<ColumnDef> {
    let def = |&(name, min_width, default_width): &(&str, u16, u16)| ColumnDef {
        id: id(name),
        min_width,
        default_width,
    };
    specs.iter().map(def).collect()
}

fn core(mode: SelectionMode) -> GridCore<u64> {
    let specs = columns(&[("code", 72, 96), ("name", 96, 150)]);
    GridCore::new(specs, mode).expect("a catalogue")
}

fn selected(core: &GridCore<u64>) -> Vec<u64> {
    core.selection().ids().copied().collect()
}

#[test]
fn fr_grid_core_accepts_750pt_and_refuses_751pt() {
    let fits = columns(&[("a", 72, 400), ("b", 72, 350)]);
    assert!(GridCore::<u64>::new(fits, SelectionMode::Multi).is_ok());

    let too_wide = columns(&[("a", 72, 400), ("b", 72, 351)]);
    assert_eq!(
        GridCore::<u64>::new(too_wide, SelectionMode::Multi).err(),
        Some(LayoutRefusal::InvalidCatalogue)
    );
    // The width drawn is never below the minimum, so the minimum counts.
    let wide_minimum = columns(&[("a", 400, 1), ("b", 351, 1)]);
    assert!(GridCore::<u64>::new(wide_minimum, SelectionMode::None).is_err());
    assert!(GridCore::<u64>::new(Vec::new(), SelectionMode::Single).is_err());
}

#[test]
fn fr_grid_core_single_replaces_the_selection() {
    let mut core = core(SelectionMode::Single);
    assert_eq!(core.mode(), SelectionMode::Single);
    core.select(1).expect("selects");
    core.select(2).expect("selects");
    assert_eq!(selected(&core), [2]);
    core.clear_selection();
    assert!(core.selection().is_empty());
}

#[test]
fn fr_grid_core_multi_stops_at_the_cap() {
    let mut core = core(SelectionMode::Multi);
    let cap = u64::try_from(MAX_SELECTED).expect("fits");
    for row in 0..cap {
        core.select(row).expect("under the cap");
    }
    assert_eq!(
        core.select(cap),
        Err(SelectRefusal::CapReached { cap: 500 })
    );
    assert_eq!(core.selection().len(), 500);
    assert!(!core.selection().contains(&cap));
}

#[test]
fn fr_grid_core_none_selects_nothing() {
    let mut core = core(SelectionMode::None);
    assert_eq!(core.select(1), Err(SelectRefusal::NotSelectable));
    assert!(core.selection().is_empty());
}

#[test]
fn fr_grid_core_a_reordered_page_keeps_selection_and_cursor() {
    let mut core = core(SelectionMode::Multi);
    core.loaded(&[1, 2, 3], None);
    core.select(2).expect("selects");
    core.set_cursor(Some(2));

    core.loaded(&[3, 2, 1], None);

    assert_eq!(selected(&core), [2]);
    assert_eq!(core.cursor(), Some(&2));
}

#[test]
fn fr_grid_core_a_vanished_row_selects_no_neighbour() {
    let mut core = core(SelectionMode::Single);
    core.loaded(&[1, 2, 3], None);
    core.select(2).expect("selects");
    core.set_cursor(Some(2));

    core.loaded(&[1, 3], None);
    assert!(core.selection().is_empty());
    assert_eq!(core.cursor(), None);

    core.select(1).expect("selects");
    core.set_cursor(Some(1));
    core.loaded(&[], None);
    assert!(core.selection().is_empty());
    assert_eq!(core.cursor(), None);
}

#[test]
fn fr_grid_core_footer_counts_what_the_backend_said() {
    let mut core = core(SelectionMode::Multi);
    assert_eq!(core.footer(), None, "nothing loaded yet");
    core.loaded(&[1, 2, 3], Some(10));
    assert_eq!(
        core.footer(),
        Some(FooterCount::OfTotal {
            loaded: 3,
            total: 10
        })
    );
    core.loaded(&[1, 2, 3], None);
    assert_eq!(core.footer(), Some(FooterCount::Loaded(3)));
    core.loaded(&[], Some(0));
    assert_eq!(core.footer(), None, "the empty state speaks instead");
}

#[test]
fn fr_grid_core_a_failed_or_pending_page_keeps_what_is_shown() {
    let mut core = core(SelectionMode::Multi);
    core.loaded(&[1, 2], Some(9));
    core.select(2).expect("selects");
    core.set_cursor(Some(1));
    let shown = core.footer();

    core.load_failed();
    assert!(core.has_failed());
    assert_eq!(core.footer(), shown);
    assert_eq!(selected(&core), [2]);
    assert_eq!(core.cursor(), Some(&1));

    core.load_pending();
    assert!(!core.has_failed());
    assert_eq!(core.footer(), shown);
    assert_eq!(selected(&core), [2]);
}

#[test]
fn fr_grid_core_reveal_on_return_is_read_once() {
    let mut core = core(SelectionMode::Single);
    core.loaded(&[1, 2], None);
    core.set_cursor(Some(2));
    assert_eq!(core.take_reveal(), None, "nobody asked");

    core.reveal_cursor_on_return();
    assert_eq!(core.take_reveal(), Some(2));
    assert_eq!(core.take_reveal(), None);
}

#[test]
fn fr_grid_core_reveal_of_a_removed_record_asks_nothing() {
    let mut core = core(SelectionMode::Single);
    core.loaded(&[1, 2], None);
    core.set_cursor(Some(2));
    core.reveal_cursor_on_return();

    core.loaded(&[1], None);

    assert_eq!(core.take_reveal(), None);
}

/// The catalogues of `features/jobs/grid.rs` and `features/invoices/grid.rs`
/// at 22e3d4e: identifier, minimum, default.
const JOBS: [(&str, u16, u16); 6] = [
    ("code", 72, 96),
    ("name", 96, 150),
    ("client", 96, 130),
    ("deadline", 120, 130),
    ("status", 96, 110),
    ("total", 88, 100),
];
const INVOICES: [(&str, u16, u16); 7] = [
    ("number", 72, 96),
    ("client", 72, 128),
    ("issue_on", 72, 92),
    ("due_on", 72, 92),
    ("total", 72, 100),
    ("outstanding", 72, 100),
    ("status", 72, 150),
];

/// What `ColumnLayout::states` wrote at 22e3d4e: one row per column, in
/// display order.
fn stored(rows: &[(&str, u16, bool)]) -> Vec<ColumnState> {
    let state = |(order, &(name, width, visible)): (u16, &(&str, u16, bool))| ColumnState {
        id: id(name),
        width,
        visible,
        order,
    };
    (0u16..).zip(rows).map(state).collect()
}

#[test]
fn nfr_11_a_stored_jobs_layout_applies_unchanged() {
    let states = stored(&[
        ("name", 240, true),
        ("code", 80, true),
        ("client", 130, false),
        ("status", 110, true),
        ("deadline", 144, true),
        ("total", 100, true),
    ]);
    let mut core: GridCore<u64> =
        GridCore::new(columns(&JOBS), SelectionMode::Multi).expect("fits");

    let dropped = core.restore_layout(&states).expect("restores");

    assert!(dropped.is_empty());
    assert_eq!(core.layout().states(), states);
}

#[test]
fn nfr_11_a_stored_invoices_layout_applies_unchanged() {
    let states = stored(&[
        ("status", 160, true),
        ("number", 96, true),
        ("client", 200, true),
        ("issue_on", 92, false),
        ("due_on", 92, true),
        ("total", 108, true),
        ("outstanding", 100, true),
    ]);
    // Invoices defaults sum to 758pt, so the query layer's constructor.
    let mut core: GridCore<u64> =
        GridCore::without_width_limit(columns(&INVOICES), SelectionMode::Multi)
            .expect("a catalogue");

    core.restore_layout(&states).expect("restores");

    assert_eq!(core.layout().states(), states);
}

#[test]
fn nfr_11_an_unknown_column_or_a_narrow_width_loses_nothing_else() {
    let states = stored(&[("name", 1, true), ("gone", 120, true), ("code", 80, true)]);
    let mut core = core(SelectionMode::Multi);

    let dropped = core.restore_layout(&states).expect("restores");

    assert_eq!(dropped, [id("gone")]);
    assert_eq!(core.layout().width(&id("name")), Some(96), "the minimum");
    assert_eq!(core.layout().width(&id("code")), Some(80));
}

#[test]
fn fr_grid_core_column_changes_follow_the_layout_rules() {
    let mut core = core(SelectionMode::Multi);
    assert_eq!(core.resize_column(&id("name"), 10), Ok(96));
    core.apply_column(&id("code"), ColumnIntent::Hide)
        .expect("hides");
    assert_eq!(
        core.apply_column(&id("name"), ColumnIntent::Hide),
        Err(LayoutRefusal::LastVisible)
    );
}

#[test]
fn fr_grid_selection_only_leaves_one_id() {
    let mut selection = Selection::default();
    selection.select_all([1u64, 2, 3]).expect("under the cap");
    selection.only(9);
    assert_eq!(selection.ids().copied().collect::<Vec<_>>(), [9]);
}

#[test]
fn fr_grid_selection_retain_only_removes() {
    let mut selection = Selection::default();
    selection.select_all([1u64, 2, 3]).expect("under the cap");
    selection.retain(|&row| row != 2);
    assert_eq!(selection.ids().copied().collect::<Vec<_>>(), [1, 3]);
    selection.retain(|_| true);
    assert_eq!(selection.len(), 2);
    selection.retain(|_| false);
    assert!(selection.is_empty());
    selection.toggle(1).expect("still usable");
    assert_eq!(selection.len(), 1);
}
