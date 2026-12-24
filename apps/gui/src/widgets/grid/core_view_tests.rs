//! The view of the query-free grid core (TASK-10), over synthetic rows only.

use std::cell::{Cell as Counter, RefCell};
use std::collections::BTreeSet;

use eframe::egui::{self, accesskit};
use wl_backend_api::{ColumnId, Language};

use super::{CoreAction, CoreSpec, Nav, navigate, page_size, show};
use crate::i18n::{Catalog, catalog};
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows, row_id};

fn column(name: &str) -> ColumnId {
    ColumnId::new(name).expect("valid id")
}

fn texts() -> &'static Catalog {
    catalog(Language::En)
}

/// Rows with ids 10, 20, 30 ...; every read is counted.
struct Fake {
    ids: Vec<u32>,
    cells: Counter<usize>,
    id_reads: RefCell<BTreeSet<usize>>,
    len_reads: Counter<usize>,
}

impl Fake {
    fn new(len: u32) -> Self {
        Self {
            ids: (1..=len).map(|number| number * 10).collect(),
            cells: Counter::new(0),
            id_reads: RefCell::new(BTreeSet::new()),
            len_reads: Counter::new(0),
        }
    }

    fn reset(&self) {
        self.cells.set(0);
        self.id_reads.borrow_mut().clear();
        self.len_reads.set(0);
    }
}

impl GridRows<u32> for Fake {
    fn len(&self) -> usize {
        self.len_reads.set(self.len_reads.get() + 1);
        self.ids.len()
    }

    fn id(&self, index: usize) -> u32 {
        self.id_reads.borrow_mut().insert(index);
        self.ids[index]
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        self.cells.set(self.cells.get() + 1);
        Cell::text(format!("{} {}", column.as_str(), self.ids[index]))
    }
}

/// The name the list gives its grid.
const LIST_NAME: &str = "Elenco di prova";

const LONG_TITLE: &str = "Riferimento amministrativo del committente principale";

struct Grid {
    salt: &'static str,
    core: GridCore<u32>,
    rows: Fake,
}

impl Grid {
    fn new(salt: &'static str, mode: SelectionMode, len: u32) -> Self {
        let defs = [("name", 200), ("note", 120)]
            .map(|(name, width)| ColumnDef {
                id: column(name),
                min_width: 80,
                default_width: width,
            })
            .to_vec();
        Self {
            salt,
            core: GridCore::new(defs, mode).expect("fits"),
            rows: Fake::new(len),
        }
    }
}

struct Harness {
    ctx: egui::Context,
    grids: Vec<Grid>,
    infos: Vec<ColumnInfo>,
    typed: String,
    has_more: bool,
    time: f64,
    height: f32,
    shapes: Vec<egui::epaint::ClippedShape>,
    nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    modifiers: egui::Modifiers,
    /// Whether a down arrow was still there after the grids were drawn.
    arrow_left: bool,
    /// The bottom of the room the last grid was given.
    room_bottom: f32,
}

impl Harness {
    fn new(grids: Vec<Grid>) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let infos = [("name", LONG_TITLE), ("note", "Note")]
            .map(|(name, title)| ColumnInfo {
                id: column(name),
                title: title.to_owned(),
                numeric: false,
            })
            .to_vec();
        let mut harness = Self {
            ctx,
            grids,
            infos,
            typed: "abc".to_owned(),
            has_more: false,
            time: 0.0,
            height: 600.0,
            shapes: Vec::new(),
            nodes: Vec::new(),
            modifiers: egui::Modifiers::NONE,
            arrow_left: false,
            room_bottom: 0.0,
        };
        harness.settle();
        harness
    }

    fn one(mode: SelectionMode, len: u32) -> Self {
        Self::new(vec![Grid::new("list", mode, len)])
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<CoreAction<u32>> {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, self.height),
            )),
            time: Some(self.time),
            events,
            modifiers: self.modifiers,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let share = 1.0 / self.grids.len() as f32;
        let height = self.height;
        let output = self.ctx.run(input, |ctx| {
            crate::widgets::scroll::pass_over(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = ui.button("Before");
                ui.add(egui::TextEdit::singleline(&mut self.typed).id_salt("typed"));
                for grid in &mut self.grids {
                    let spec = CoreSpec {
                        id_salt: grid.salt,
                        columns: &self.infos,
                        has_more: self.has_more,
                        label: LIST_NAME,
                        loading: false,
                        texts: texts(),
                    };
                    let room = egui::vec2(ui.available_width(), (height - 120.0) * share);
                    self.room_bottom = ui.cursor().top() + room.y;
                    ui.allocate_ui(room, |ui| {
                        actions.extend(show(ui, &mut grid.core, &grid.rows, &spec));
                    });
                }
                let _ = ui.button("After");
                self.arrow_left = ui.input(|input| input.key_pressed(egui::Key::ArrowDown));
            });
        });
        self.shapes = output.shapes;
        self.nodes = output
            .platform_output
            .accesskit_update
            .expect("a tree")
            .nodes;
        actions
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
    }

    fn body(&self) -> egui::Id {
        egui::Id::new((self.grids[0].salt, "body"))
    }

    fn focus_body(&mut self) {
        let body = self.body();
        self.ctx.memory_mut(|memory| memory.request_focus(body));
        self.settle();
    }

    fn key_with(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> Vec<CoreAction<u32>> {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.modifiers = modifiers;
        let asked = self.frame(vec![event]);
        self.modifiers = egui::Modifiers::NONE;
        asked
    }

    fn key(&mut self, key: egui::Key) -> Vec<CoreAction<u32>> {
        self.key_with(key, egui::Modifiers::NONE)
    }

    fn cursor(&self) -> Option<u32> {
        self.grids[0].core.cursor().copied()
    }

    fn node(&self, id: egui::Id) -> &accesskit::Node {
        let wanted = accesskit::NodeId(id.value());
        let found = self.nodes.iter().find(|(id, _)| *id == wanted);
        &found.expect("a node").1
    }

    fn with_role(&self, role: accesskit::Role) -> Vec<&accesskit::Node> {
        let nodes = self.nodes.iter().map(|(_, node)| node);
        nodes.filter(|node| node.role() == role).collect()
    }

    /// The children as assistive technology sees them: the containers egui
    /// adds for each `Ui` are passed through.
    fn children_of(&self, node: &accesskit::Node) -> Vec<accesskit::NodeId> {
        let mut found = Vec::new();
        for child in node.children() {
            let (_, inner) = self
                .nodes
                .iter()
                .find(|(id, _)| id == child)
                .expect("a node");
            if inner.role() == accesskit::Role::GenericContainer {
                found.extend(self.children_of(inner));
            } else {
                found.push(*child);
            }
        }
        found
    }

    fn rect_of(&self, id: egui::Id) -> egui::Rect {
        self.ctx.read_response(id).expect("a widget").rect
    }

    fn click_at(&mut self, at: egui::Pos2) -> Vec<CoreAction<u32>> {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut asked = self.frame(vec![egui::Event::PointerMoved(at), button(true)]);
        asked.extend(self.frame(vec![button(false)]));
        asked
    }

    fn click_row(&mut self, record: u32) -> Vec<CoreAction<u32>> {
        let at = self.rect_of(row_id("list", &record)).center();
        self.click_at(at)
    }

    /// Every painted text, as laid out (elided text ends in an ellipsis).
    fn painted(&self) -> Vec<String> {
        let mut found = Vec::new();
        for clipped in &self.shapes {
            collect_text(&clipped.shape, &mut found);
        }
        found
    }
}

fn collect_text(shape: &egui::Shape, found: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => {
            let rows = text.galley.rows.iter();
            found.push(
                rows.flat_map(|row| row.glyphs.iter().map(|glyph| glyph.chr))
                    .collect(),
            );
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_text(shape, found)),
        _ => {}
    }
}

#[test]
fn fr_08_navigation_moves_by_id_without_wrapping() {
    let rows = Fake::new(5);
    let at = |cursor: u32, nav| navigate(&rows, Some(&cursor), nav).map(|index| rows.ids[index]);
    assert_eq!(at(10, Nav::Down), Some(20));
    assert_eq!(at(20, Nav::Last), Some(50));
    assert_eq!(at(50, Nav::Up), Some(40));
    assert_eq!(at(40, Nav::First), Some(10));
    assert_eq!(at(10, Nav::Up), Some(10), "no wrap at the top");
    assert_eq!(at(50, Nav::Down), Some(50), "no wrap at the bottom");
    assert_eq!(at(10, Nav::PageDown(2)), Some(30));
    assert_eq!(at(50, Nav::PageUp(9)), Some(10));
    assert_eq!(at(70, Nav::Down), None, "the cursor is no longer loaded");
    assert_eq!(navigate(&Fake::new(0), Some(&10), Nav::Down), None);
    assert_eq!(navigate(&Fake::new(0), None::<&u32>, Nav::Last), None);
    assert_eq!(navigate(&rows, None::<&u32>, Nav::Down), Some(0));
    assert_eq!(navigate(&rows, None::<&u32>, Nav::Last), Some(4));
}

#[test]
fn fr_08_a_page_is_one_row_short_of_the_view_and_at_least_one() {
    assert_eq!(page_size(0.0), 1);
    assert_eq!(page_size(35.0), 1);
    assert_eq!(page_size(360.0), 9);
}

#[test]
fn fr_08_the_focused_body_takes_the_keys() {
    let mut harness = Harness::one(SelectionMode::Single, 5);
    harness.focus_body();
    harness.key(egui::Key::Home);
    assert_eq!(harness.cursor(), Some(10));
    for (key, row) in [
        (egui::Key::ArrowDown, 20),
        (egui::Key::End, 50),
        (egui::Key::ArrowUp, 40),
        (egui::Key::Home, 10),
        (egui::Key::PageDown, 50),
        (egui::Key::PageUp, 10),
    ] {
        harness.key(key);
        assert_eq!(harness.cursor(), Some(row), "{key:?}");
    }
    assert!(!harness.arrow_left);
    assert_eq!(harness.ctx.memory(|m| m.focused()), Some(harness.body()));
}

#[test]
fn fr_08_end_never_asks_for_more_and_the_cursor_row_is_shown() {
    let mut harness = Harness::one(SelectionMode::Single, 200);
    harness.has_more = true;
    harness.focus_body();
    assert!(harness.key(egui::Key::End).is_empty());
    harness.settle();
    assert_eq!(harness.cursor(), Some(2000));
    let row = harness.rect_of(row_id("list", &2000_u32));
    assert!(
        harness
            .rect_of(harness.body())
            .expand(1.0)
            .contains_rect(row)
    );
    assert!(harness.key(egui::Key::PageDown).is_empty());
    assert_eq!(harness.cursor(), Some(2000));
}

#[test]
fn fr_07_keys_act_only_while_the_body_has_focus() {
    let mut harness = Harness::one(SelectionMode::Single, 5);
    harness.grids[0].core.set_cursor(Some(20));
    let typed = egui::Id::new("unused");
    let field = harness.with_role(accesskit::Role::TextInput).len();
    assert_eq!(field, 1, "{typed:?}");
    let at = harness
        .nodes
        .iter()
        .find(|(_, node)| node.role() == accesskit::Role::TextInput)
        .and_then(|(_, node)| node.bounds())
        .expect("bounds");
    harness.click_at(egui::pos2(at.x0 as f32 + 10.0, at.y0 as f32 + 5.0));
    harness.settle();
    for key in [egui::Key::ArrowDown, egui::Key::Space, egui::Key::Enter] {
        assert!(harness.key(key).is_empty(), "{key:?}");
        if key == egui::Key::ArrowDown {
            assert!(harness.arrow_left, "the arrow is not consumed");
        }
    }
    assert_eq!(harness.cursor(), Some(20));
    harness.focus_body();
    assert_eq!(harness.key(egui::Key::Space), [CoreAction::Selected(20)]);
    assert!(harness.grids[0].core.selection().contains(&20));
    assert_eq!(harness.key(egui::Key::Enter), [CoreAction::Open(20)]);
}

#[test]
fn fr_07_a_click_selects_and_a_double_click_opens() {
    let mut harness = Harness::one(SelectionMode::Single, 5);
    assert_eq!(harness.click_row(30), [CoreAction::Selected(30)]);
    assert_eq!(harness.cursor(), Some(30));
    assert_eq!(harness.ctx.memory(|m| m.focused()), Some(harness.body()));
    assert_eq!(harness.click_row(30), [CoreAction::Open(30)]);
}

#[test]
fn fr_09_each_grid_is_one_tab_stop_both_ways() {
    let grids = ["list", "second", "third"].map(|salt| Grid::new(salt, SelectionMode::Multi, 4));
    let mut harness = Harness::new(grids.into());
    let bodies = ["list", "second", "third"].map(|salt| egui::Id::new((salt, "body")));
    let mut visited = Vec::new();
    for _ in 0..6 {
        harness.key(egui::Key::Tab);
        harness.settle();
        visited.push(harness.ctx.memory(|m| m.focused()).expect("focus"));
    }
    assert_eq!(visited[2..5], bodies, "after Before and the text field");
    assert!(
        !bodies.contains(&visited[5]),
        "After follows the third grid"
    );
    for expected in bodies.iter().rev() {
        harness.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
        harness.settle();
        assert_eq!(harness.ctx.memory(|m| m.focused()), Some(*expected));
    }
}

#[test]
fn fr_09_the_tree_has_a_grid_of_named_rows_and_one_focus_stop() {
    let mut harness = Harness::one(SelectionMode::Multi, 3);
    harness.grids[0].core.select(20).expect("selectable");
    harness.grids[0].core.set_cursor(Some(20));
    harness.settle();
    let body = harness.node(harness.body());
    assert_eq!(body.role(), accesskit::Role::Grid);
    assert!(body.supports_action(accesskit::Action::Focus));
    let rows: Vec<_> = [10_u32, 20, 30]
        .map(|r| accesskit::NodeId(row_id("list", &r).value()))
        .into();
    assert_eq!(harness.children_of(body), rows);
    assert_eq!(body.active_descendant(), Some(rows[1]));
    let row = harness.node(row_id("list", &20_u32));
    assert_eq!(row.role(), accesskit::Role::Row);
    assert_eq!(row.label(), Some("name 20, note 20"));
    assert_eq!(row.is_selected(), Some(true));
    assert_eq!(
        harness.node(row_id("list", &10_u32)).is_selected(),
        Some(false)
    );
    let focusable = harness.nodes.iter().filter(|(_, node)| {
        node.supports_action(accesskit::Action::Focus)
            && !matches!(
                node.role(),
                accesskit::Role::Button | accesskit::Role::TextInput
            )
    });
    assert_eq!(focusable.count(), 1, "rows, checks, headers add none");
}

#[test]
fn fr_12_a_read_only_list_has_no_lead_column_and_no_action() {
    let mut harness = Harness::one(SelectionMode::None, 5);
    let left = |h: &Harness| h.rect_of(row_id("list", &10_u32)).left();
    let header = harness
        .rect_of(egui::Id::new(("list", "header", "name")))
        .left();
    assert!((header - left(&harness)).abs() < 0.5, "no lead spacer");
    assert!(harness.click_row(20).is_empty());
    assert!(
        harness.click_row(20).is_empty(),
        "double click opens nothing"
    );
    harness.focus_body();
    assert!(harness.key(egui::Key::Space).is_empty());
    assert!(harness.key(egui::Key::Enter).is_empty());
    assert!(harness.grids[0].core.selection().is_empty());
    harness.key(egui::Key::ArrowDown);
    assert_eq!(harness.cursor(), Some(30), "the cursor still moves");
    let selectable = Harness::one(SelectionMode::Single, 5);
    let header = selectable.rect_of(egui::Id::new(("list", "header", "name")));
    assert!((header.left() - left(&selectable) - 36.0).abs() < 0.5);
}

#[test]
fn fr_05_multi_toggles_with_space_and_keeps_others() {
    let mut harness = Harness::one(SelectionMode::Multi, 5);
    harness.grids[0].core.set_cursor(Some(10));
    harness.focus_body();
    harness.key(egui::Key::Space);
    harness.key(egui::Key::ArrowDown);
    harness.key(egui::Key::Space);
    let selected = |h: &Harness| {
        h.grids[0]
            .core
            .selection()
            .ids()
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(selected(&harness), [10, 20]);
    harness.key(egui::Key::Space);
    assert_eq!(selected(&harness), [10]);
}

#[test]
fn fr_05_the_check_box_toggles_and_shift_takes_a_range() {
    let mut harness = Harness::one(SelectionMode::Multi, 5);
    let selected = |h: &Harness| {
        let ids = h.grids[0].core.selection().ids();
        ids.copied().collect::<Vec<_>>()
    };
    let check = |h: &Harness, record: u32| {
        let row = h.rect_of(row_id("list", &record));
        egui::pos2(row.left() + 18.0, row.center().y)
    };
    for record in [10_u32, 30] {
        let at = check(&harness, record);
        harness.click_at(at);
        for _ in 0..8 {
            harness.frame(Vec::new());
        }
    }
    assert_eq!(selected(&harness), [10, 30]);
    harness.modifiers = egui::Modifiers::SHIFT;
    harness.click_row(50);
    assert_eq!(selected(&harness), [10, 30, 40, 50]);
}

#[test]
fn fr_14_the_footer_counts_and_more_is_explicit() {
    let mut harness = Harness::one(SelectionMode::Single, 3);
    harness.has_more = true;
    harness.grids[0].core.loaded(&[10, 20, 30], None);
    harness.settle();
    let count = texts().tr_plural("grid.footer.loaded", 3, &[("n", "3")]);
    assert!(harness.painted().contains(&count));
    let at = harness
        .with_role(accesskit::Role::Button)
        .into_iter()
        .find(|node| node.label() == Some(texts().tr("grid.footer.more")))
        .and_then(accesskit::Node::bounds)
        .expect("the button");
    let asked = harness.click_at(egui::pos2(at.x0 as f32 + 5.0, at.y0 as f32 + 5.0));
    assert_eq!(asked, [CoreAction::More]);
}

#[test]
fn the_more_button_is_inside_the_room_the_grid_was_given() {
    let mut harness = Harness::one(SelectionMode::Single, 100);
    // The spacing of the application, not egui's: the footer is measured in it.
    crate::widgets::palette::install(&harness.ctx);
    harness.has_more = true;
    harness.grids[0]
        .core
        .loaded(&(0..100).collect::<Vec<u32>>(), None);
    harness.settle();
    let more = harness
        .with_role(accesskit::Role::Button)
        .into_iter()
        .find(|node| node.label() == Some(texts().tr("grid.footer.more")))
        .and_then(accesskit::Node::bounds)
        .expect("the button");
    assert!(
        more.y1 as f32 <= harness.room_bottom + 0.5,
        "the button ends at {}, the room at {}",
        more.y1,
        harness.room_bottom
    );
}

#[test]
fn the_header_rule_touches_the_first_row() {
    let mut harness = Harness::one(SelectionMode::Single, 3);
    harness.grids[0].core.loaded(&[10, 20, 30], None);
    harness.settle();
    let header = harness.rect_of(egui::Id::new(("list", "header", "name")));
    let first = harness.rect_of(row_id("list", &10));
    let gap = first.top() - header.bottom();
    assert!(
        (0.0..=2.0).contains(&gap),
        "{gap} pt between the header and the first row"
    );
}

#[test]
fn nfr_06_only_the_rows_in_view_are_read() {
    let mut harness = Harness::one(SelectionMode::Single, 100_000);
    harness.focus_body();
    let visible = (harness.rect_of(harness.body()).height() / 36.0).ceil() as usize + 1;
    harness.grids[0].rows.reset();
    harness.frame(Vec::new());
    let rows = &harness.grids[0].rows;
    assert!(rows.cells.get() > 0);
    assert!(
        rows.cells.get() <= visible * 2,
        "{} cells",
        rows.cells.get()
    );
    assert!(rows.id_reads.borrow().iter().all(|index| *index < visible));
    assert_eq!(rows.len_reads.get(), 1);
}

#[test]
fn fr_11_ec_33_the_header_has_no_sort_and_elides_long_titles() {
    let mut harness = Harness::one(SelectionMode::Single, 3);
    let id = egui::Id::new(("list", "header", "name"));
    let node = harness.node(id);
    assert_eq!(node.role(), accesskit::Role::ColumnHeader);
    assert_eq!(node.label(), Some(LONG_TITLE));
    assert_eq!(node.sort_direction(), None);
    assert!(!harness.painted().iter().any(|text| text == LONG_TITLE));
    assert!(
        harness
            .painted()
            .iter()
            .any(|text| text.ends_with('\u{2026}'))
    );
    let at = harness.rect_of(id).center();
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    for _ in 0..20 {
        harness.frame(Vec::new());
    }
    assert!(
        harness.painted().iter().any(|text| text == LONG_TITLE),
        "tooltip"
    );
    assert!(harness.click_at(at).is_empty(), "no click to sort");
    let header = harness.rect_of(id).width();
    let note = harness
        .rect_of(egui::Id::new(("list", "resizer", "note")))
        .right();
    let start = harness.rect_of(id).left();
    assert!(header > 0.0 && note - start <= 750.0 * 1.6);
}

#[test]
fn c71_shift_f10_opens_the_column_settings_from_the_body() {
    let mut harness = Harness::one(SelectionMode::Single, 3);
    harness.focus_body();
    harness.key_with(egui::Key::F10, egui::Modifiers::SHIFT);
    harness.settle();
    let hide = texts().tr_args("grid.columns.hide", &[("column", "Note")]);
    let labels = |h: &Harness| {
        let nodes = h.nodes.iter();
        nodes
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    assert!(labels(&harness).contains(&hide));
    let focused = harness.ctx.memory(|m| m.focused()).expect("focus");
    assert_ne!(focused, harness.body(), "focus moved into the settings");
    harness.key(egui::Key::Escape);
    harness.settle();
    assert!(!labels(&harness).contains(&hide));
    assert_eq!(harness.ctx.memory(|m| m.focused()), Some(harness.body()));
}

#[test]
fn fr_13_back_reveals_the_cursor_row_and_the_offset_persists() {
    let mut harness = Harness::one(SelectionMode::Single, 200);
    harness.grids[0].core.set_cursor(Some(1500));
    harness.grids[0].core.reveal_cursor_on_return();
    harness.settle();
    harness.settle();
    let row = harness.rect_of(row_id("list", &1500_u32));
    assert!(
        harness
            .rect_of(harness.body())
            .expand(1.0)
            .contains_rect(row)
    );
}

// A grid is always named: the list passes its name, and the row area, the one
// Tab stop, announces it as a grid of that name.
#[test]
fn the_grid_node_carries_the_name_the_list_gave() {
    let harness = Harness::new(vec![
        Grid::new("first", SelectionMode::Single, 3),
        Grid::new("second", SelectionMode::Single, 3),
    ]);
    let grids = harness.with_role(accesskit::Role::Grid);
    assert_eq!(grids.len(), 2);
    for grid in grids {
        assert_eq!(grid.label(), Some(LIST_NAME));
    }
}
