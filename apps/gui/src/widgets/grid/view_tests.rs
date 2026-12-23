//! The grid widget (C38 to C42, C71, C73) and its saved-view bar, drawn in a
//! headless egui context with the AccessKit tree switched on.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::{
    BackendError, ColumnId, ColumnState, Direction, JobQuery, JobSortKey, Language, ModuleId,
    RecordId, SavedView, SortSpec, ViewDefinition, ViewId, ViewKind, WorkStatus,
};

use super::layout::{ColumnDef, ColumnIntent, RESIZE_STEP};
use super::model::{ColumnSpec, GridModel};
use super::view::{
    self, BulkAction, Cell, ColumnInfo, DateChip, ExportScope, GridAction, GridRows, GridSpec,
    GroupHeader, PaintCell, RowPaint, SelectionMode,
};
use super::view_bar::{self, ApplyRefusal, EncodedQuery, ViewBarAction, ViewCall, ViewCodec};
use crate::i18n::{Catalog, catalog};
use crate::widgets::palette::{self, ColorRole, Role};
use crate::widgets::status::Tone;

const SALT: &str = "jobs";

fn column(name: &str) -> ColumnId {
    ColumnId::new(name).expect("a column identifier")
}

fn texts() -> &'static Catalog {
    catalog(Language::En)
}

fn infos() -> Vec<ColumnInfo> {
    [
        ("code", "Code", false),
        ("name", "Name", false),
        ("status", "Status", false),
        ("amount", "Amount", true),
        ("memo", "Memo", false),
    ]
    .into_iter()
    .map(|(id, title, numeric)| ColumnInfo {
        id: column(id),
        title: title.to_owned(),
        numeric,
    })
    .collect()
}

type Model = GridModel<JobQuery, u32>;

fn model() -> Model {
    let spec = |id: &str, key| ColumnSpec {
        def: ColumnDef {
            id: column(id),
            min_width: 48,
            default_width: 100,
        },
        sort: key,
    };
    let columns = vec![
        spec("code", Some(JobSortKey::Code)),
        spec("name", Some(JobSortKey::Name)),
        spec("status", Some(JobSortKey::Status)),
        spec("amount", Some(JobSortKey::Amount)),
        spec("memo", None),
    ];
    Model::new(columns, JobQuery::default()).expect("a catalogue")
}

/// Rows the backend already ordered; the widget only reads them.
struct Fake {
    count: u32,
    drawn: RefCell<BTreeSet<usize>>,
}

impl Fake {
    fn new(count: u32) -> Self {
        Self {
            count,
            drawn: RefCell::default(),
        }
    }

    fn status(index: usize) -> &'static str {
        if index < 3 { "Open" } else { "Done" }
    }

    fn drawn(&self) -> usize {
        self.drawn.borrow().len()
    }
}

impl GridRows<u32> for Fake {
    fn len(&self) -> usize {
        self.count as usize
    }

    fn id(&self, index: usize) -> u32 {
        index as u32 + 1
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        self.drawn.borrow_mut().insert(index);
        Cell::text(match column.as_str() {
            "code" => format!("J-{index}"),
            "name" => format!("Job {index}"),
            "status" => Self::status(index).to_owned(),
            "amount" => "10.00".to_owned(),
            _ => String::new(),
        })
    }

    fn group(&self, index: usize) -> Option<GroupHeader> {
        let status = Self::status(index);
        let count = if status == "Open" {
            3
        } else {
            u64::from(self.count) - 3
        };
        Some(GroupHeader {
            key: status.to_owned(),
            label: status.to_owned(),
            count: Some(count),
        })
    }
}

struct Harness {
    ctx: egui::Context,
    model: Model,
    rows: Fake,
    infos: Vec<ColumnInfo>,
    time: f64,
    modifiers: egui::Modifiers,
    with_date: bool,
    /// What the last frame painted.
    shapes: Vec<egui::epaint::ClippedShape>,
    /// The nodes of the last frame, with their ids.
    tree: Vec<(accesskit::NodeId, accesskit::Node)>,
}

type Actions = Vec<GridAction<JobQuery, u32>>;

impl Harness {
    fn new(rows: Fake) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Self {
            ctx,
            model: model(),
            rows,
            infos: infos(),
            time: 0.0,
            modifiers: egui::Modifiers::NONE,
            with_date: false,
            shapes: Vec::new(),
            tree: Vec::new(),
        };
        harness.frame(Vec::new());
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (Actions, Vec<accesskit::Node>) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 600.0),
            )),
            time: Some(self.time),
            modifiers: self.modifiers,
            events,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let (model, rows, infos) = (&mut self.model, &self.rows, &self.infos);
        let with_date = self.with_date;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let spec = GridSpec {
                    id_salt: SALT,
                    columns: infos,
                    has_more: false,
                    loading: false,
                    date: with_date.then_some(DateChip {
                        field: "Deadline",
                        shown: None,
                        error: None,
                    }),
                    bulk: &[
                        BulkAction {
                            id: "archive",
                            label: "Archive",
                            unavailable: None,
                        },
                        BulkAction {
                            id: "issue",
                            label: "Issue",
                            unavailable: Some("Needs a client"),
                        },
                    ],
                    texts: texts(),
                };
                actions.extend(view::show(ui, model, rows, &spec));
            });
        });
        self.shapes = output.shapes;
        let update = output.platform_output.accesskit_update.expect("a tree");
        self.tree = update.nodes.clone();
        let nodes = update.nodes.into_iter().map(|(_, node)| node).collect();
        (actions, nodes)
    }

    /// Gives the row area the keyboard focus, with the cursor on this row: the
    /// grid is one Tab stop, so no row takes the focus itself.
    fn focus_row(&mut self, record: u32) {
        self.model.core_mut().set_cursor(Some(record));
        self.focus(view::body_id(SALT));
    }

    /// The name of the row or group the grid keeps as its active descendant.
    fn cursor_label(&self) -> Option<String> {
        let (_, grid) = self
            .tree
            .iter()
            .find(|(_, node)| node.role() == accesskit::Role::Grid)?;
        let wanted = grid.active_descendant()?;
        let (_, row) = self.tree.iter().find(|(id, _)| *id == wanted)?;
        row.label().map(str::to_owned)
    }

    /// Gives the control the keyboard focus and lets the grid see it.
    fn focus(&mut self, id: egui::Id) {
        self.ctx.memory_mut(|memory| memory.request_focus(id));
        self.frame(Vec::new());
        self.frame(Vec::new());
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> Actions {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event]).0
    }

    /// Clicks the control with this name; returns what the grid asked for.
    fn click(&mut self, label: &str) -> Actions {
        let (_, nodes) = self.frame(Vec::new());
        let sequence = click_events(&nodes, label, self.modifiers);
        let mut asked = Vec::new();
        for events in sequence {
            asked.extend(self.frame(events).0);
        }
        asked
    }
}

/// What the tree names or says: a control has a label, a text a value.
/// The frames of a primary click on the control with this name.
fn click_events(
    nodes: &[accesskit::Node],
    label: &str,
    modifiers: egui::Modifiers,
) -> Vec<Vec<egui::Event>> {
    let node = nodes
        .iter()
        .find(|node| node.label() == Some(label))
        .unwrap_or_else(|| panic!("no control named {label}"));
    let bounds = node.bounds().expect("bounds");
    let at = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    };
    vec![
        vec![egui::Event::PointerMoved(at)],
        vec![button(true)],
        vec![button(false)],
        Vec::new(),
    ]
}

fn labels(nodes: &[accesskit::Node]) -> Vec<String> {
    nodes
        .iter()
        .filter_map(|node| node.label().or_else(|| node.value()))
        .map(str::to_owned)
        .collect()
}

fn queries(actions: &Actions) -> Vec<JobQuery> {
    actions
        .iter()
        .filter_map(|action| match action {
            GridAction::Query(query) => Some(query.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn fr_ux_02_view_every_header_has_a_name_a_role_and_its_sort_state() {
    let mut harness = Harness::new(Fake::new(5));
    harness
        .model
        .toggle_sort(&column("name"))
        .expect("a sortable column");
    let (_, nodes) = harness.frame(Vec::new());
    let named: BTreeMap<_, _> = nodes
        .iter()
        .filter(|node| node.role() == accesskit::Role::ColumnHeader)
        .map(|node| (node.label().unwrap_or_default(), node.sort_direction()))
        .collect();
    let expected = BTreeMap::from([
        ("Code", None),
        ("Name", Some(accesskit::SortDirection::Ascending)),
        ("Status", None),
        ("Amount", None),
        ("Memo", None),
    ]);
    assert_eq!(named, expected);
    harness
        .model
        .toggle_sort(&column("name"))
        .expect("a sortable column");
    let (_, nodes) = harness.frame(Vec::new());
    let name = nodes
        .iter()
        .find(|node| node.label() == Some("Name"))
        .expect("the header");
    assert_eq!(
        name.sort_direction(),
        Some(accesskit::SortDirection::Descending)
    );
}

#[test]
fn fr_ux_02_view_enter_on_a_header_toggles_the_sort_and_emits_one_query() {
    let mut harness = Harness::new(Fake::new(5));
    harness.focus(view::header_id(SALT, &column("name")));
    let actions = harness.key(egui::Key::Enter, egui::Modifiers::NONE);
    let emitted = queries(&actions);
    assert_eq!(emitted.len(), 1);
    assert_eq!(
        emitted[0].sort,
        SortSpec {
            group: None,
            key: JobSortKey::Name,
            direction: Direction::Asc
        }
    );
    assert!(queries(&harness.frame(Vec::new()).0).is_empty(), "once");
}

#[test]
fn fr_ux_02_view_a_column_the_backend_cannot_order_does_not_sort() {
    let mut harness = Harness::new(Fake::new(5));
    harness.focus(view::header_id(SALT, &column("memo")));
    let actions = harness.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(queries(&actions).is_empty());
}

#[test]
fn fr_ux_02_view_alt_right_on_the_resizer_widens_the_column_by_one_step() {
    let mut harness = Harness::new(Fake::new(5));
    let name = column("name");
    let before = harness.model.layout().width(&name).expect("a width");
    harness.focus(view::resizer_id(SALT, &name));
    let actions = harness.key(egui::Key::ArrowRight, egui::Modifiers::ALT);
    assert_eq!(
        harness.model.layout().width(&name),
        Some(before + RESIZE_STEP)
    );
    assert!(queries(&actions).is_empty(), "a width is not a query");
    harness.key(egui::Key::ArrowLeft, egui::Modifiers::NONE);
    assert_eq!(harness.model.layout().width(&name), Some(before));
}

#[test]
fn fr_ux_02_view_alt_arrows_on_a_header_reorder_without_the_pointer() {
    let mut harness = Harness::new(Fake::new(5));
    harness.focus(view::header_id(SALT, &column("name")));
    harness.key(egui::Key::ArrowRight, egui::Modifiers::ALT);
    let order: Vec<_> = harness
        .model
        .layout()
        .visible()
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(order, ["code", "status", "name", "amount", "memo"]);
}

#[test]
fn fr_ux_02_view_hiding_the_last_column_is_refused_and_said() {
    let mut harness = Harness::new(Fake::new(5));
    for id in ["code", "name", "status", "amount"] {
        harness
            .model
            .apply_column(&column(id), ColumnIntent::Hide)
            .expect("others stay");
    }
    harness.click("Choose columns");
    harness.click("Hide Memo");
    assert_eq!(harness.model.layout().visible().count(), 1);
    let (_, nodes) = harness.frame(Vec::new());
    assert!(
        labels(&nodes)
            .iter()
            .any(|text| text.contains("At least one column"))
    );
}

#[test]
fn fr_ux_02_view_the_selection_bar_counts_and_all_matches_lives_in_the_export_menu() {
    let mut harness = Harness::new(Fake::new(5));
    for id in [1, 2] {
        harness
            .model
            .selection_mut()
            .select(id)
            .expect("under the cap");
    }
    let (_, nodes) = harness.frame(Vec::new());
    let shown = labels(&nodes);
    assert!(shown.iter().any(|text| text == "2 selected"), "{shown:?}");
    assert!(
        !shown.iter().any(|text| text.contains("all matches")),
        "{shown:?}"
    );
    harness.click("Export");
    let (_, nodes) = harness.frame(Vec::new());
    assert!(
        labels(&nodes)
            .iter()
            .any(|text| text == "Export all matches")
    );
    let actions = harness.click("Export all matches");
    let token = harness.model.export_all_matches();
    let exported = actions.iter().any(|action| {
        matches!(
            action,
            GridAction::Export(ExportScope::AllMatches(found)) if *found == token
        )
    });
    assert!(exported, "{} actions", actions.len());
}

#[test]
fn fr_ux_02_view_selecting_past_the_cap_says_so_and_changes_nothing() {
    let mut harness = Harness::new(Fake::new(501));
    harness.click("Select all loaded rows");
    let (_, nodes) = harness.frame(Vec::new());
    assert!(
        labels(&nodes)
            .iter()
            .any(|text| text.contains("limited to 500"))
    );
    assert!(harness.model.selection().is_empty());
}

#[test]
fn fr_ux_02_view_a_first_page_of_a_100k_result_draws_the_visible_rows_only() {
    let mut harness = Harness::new(Fake::new(100));
    harness.model.loaded(100, Some(100_000));
    harness.rows.drawn.borrow_mut().clear();
    let (_, nodes) = harness.frame(Vec::new());
    let drawn = harness.rows.drawn();
    assert!((1..100).contains(&drawn), "{drawn} rows drawn");
    let shown = labels(&nodes);
    assert!(
        shown.iter().any(|text| text == "100 of 100000 rows loaded"),
        "the footer states the basis: {shown:?}"
    );
}

#[test]
fn fr_ux_02_view_the_footer_never_presents_the_loaded_count_as_the_total() {
    let mut harness = Harness::new(Fake::new(100));
    harness.model.loaded(100, None);
    let (_, nodes) = harness.frame(Vec::new());
    let shown = labels(&nodes);
    assert!(
        shown.iter().any(|text| text == "100 rows loaded"),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|text| text.contains(" of ")), "{shown:?}");
}

#[test]
fn fr_ux_02_view_group_headers_show_backend_counts_and_collapse_by_keyboard() {
    let mut harness = Harness::new(Fake::new(10));
    let query = harness
        .model
        .set_group(&column("status"))
        .expect("sortable");
    assert_eq!(query.sort.group, Some(JobSortKey::Status));
    let (_, nodes) = harness.frame(Vec::new());
    let shown = labels(&nodes);
    assert!(shown.iter().any(|text| text == "Open, 3 rows"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "Done, 7 rows"), "{shown:?}");
    // The grid is one Tab stop: the cursor reaches the group header by Home.
    harness.focus(view::body_id(SALT));
    harness.key(egui::Key::Home, egui::Modifiers::NONE);
    harness.rows.drawn.borrow_mut().clear();
    harness.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(harness.model.is_group_collapsed("Open"));
    harness.rows.drawn.borrow_mut().clear();
    harness.frame(Vec::new());
    let drawn = harness.rows.drawn.borrow().clone();
    assert!(drawn.iter().all(|index| *index >= 3), "{drawn:?}");
}

/// A stand-in for the module's JSON: the GUI has no JSON dependency.
struct Codec;

impl ViewCodec<JobQuery> for Codec {
    fn encode(&self, query: &JobQuery) -> EncodedQuery {
        let status = query
            .status
            .map(|status| format!("{status:?}"))
            .unwrap_or_default();
        let sort = format!("{:?}:{:?}", query.sort.key, query.sort.direction);
        EncodedQuery {
            filter: status,
            sort: Some(sort),
        }
    }

    fn decode(&self, filter: &str, sort: Option<&str>) -> Option<JobQuery> {
        let mut query = JobQuery::default();
        match filter {
            "" => {}
            "Open" => query.status = Some(WorkStatus::Open),
            _ => return None,
        }
        if let Some(sort) = sort {
            let (key, direction) = sort.split_once(':')?;
            query.sort.key = match key {
                "Name" => JobSortKey::Name,
                "DeadlineAt" => JobSortKey::DeadlineAt,
                _ => return None,
            };
            query.sort.direction = match direction {
                "Asc" => Direction::Asc,
                "Desc" => Direction::Desc,
                _ => return None,
            };
        }
        Some(query)
    }
}

fn late() -> SavedView {
    let state = |id: &str, width, visible, order| ColumnState {
        id: column(id),
        width,
        visible,
        order,
    };
    SavedView {
        id: ViewId(RecordId::from_bytes([1; 16])),
        revision: 3,
        module: ModuleId::new("jobs").expect("a module"),
        kind: ViewKind::View,
        name: "Late".to_owned(),
        definition: ViewDefinition {
            v: ViewDefinition::VERSION,
            filter: "Open".to_owned(),
            sort: Some("Name:Desc".to_owned()),
            columns: vec![
                state("name", 220, true, 0),
                state("code", 100, true, 1),
                state("memo", 100, false, 2),
            ],
            group_by: None,
            widgets: Vec::new(),
        },
        dropped_columns: vec!["old".to_owned()],
    }
}

#[test]
fn fr_ux_02_view_applying_a_saved_view_restores_its_sort_columns_and_filter() {
    let mut model = model();
    let applied = view_bar::apply(&mut model, &late(), &Codec).expect("a valid view");
    let query = applied.query.expect("a view always restarts the list");
    assert_eq!(query.sort.key, JobSortKey::Name);
    assert_eq!(query.sort.direction, Direction::Desc);
    assert_eq!(query.status, Some(WorkStatus::Open));
    assert_eq!(applied.dropped, 1);
    let visible: Vec<_> = model
        .layout()
        .visible()
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(visible, ["name", "code", "status", "amount"]);
    assert_eq!(model.layout().width(&column("name")), Some(220));
    assert_eq!(model.sort_state(&column("name")), Some(Direction::Desc));
}

#[test]
fn fr_ux_02_view_a_view_that_cannot_be_read_changes_nothing() {
    let mut model = model();
    let mut broken = late();
    broken.definition.filter = "nonsense".to_owned();
    let generation = model.generation();
    let refused = view_bar::apply(&mut model, &broken, &Codec);
    assert_eq!(refused.err(), Some(ApplyRefusal::Unreadable));
    assert_eq!(model.generation(), generation);
    assert_eq!(model.layout().visible().count(), 5);
}

#[test]
fn fr_ux_02_view_a_view_of_another_version_changes_nothing() {
    let mut model = model();
    let mut future = late();
    future.definition.v = ViewDefinition::VERSION + 1;
    let generation = model.generation();
    let refused = view_bar::apply(&mut model, &future, &Codec);
    assert_eq!(refused.err(), Some(ApplyRefusal::UnsupportedVersion));
    assert_eq!(model.generation(), generation);
}

#[test]
fn fr_ux_02_view_a_compound_filter_keeps_the_layout_and_the_sort() {
    let mut model = model();
    model.toggle_sort(&column("code")).expect("sortable");
    let mut filter = late();
    filter.kind = ViewKind::Filter;
    filter.definition.columns = Vec::new();
    filter.definition.sort = None;
    let applied = view_bar::apply(&mut model, &filter, &Codec).expect("a valid filter");
    let query = applied.query.expect("the filter changed the query");
    assert_eq!(query.status, Some(WorkStatus::Open));
    assert_eq!(query.sort.key, JobSortKey::Code, "the sort is the grid's");
    assert_eq!(model.layout().visible().count(), 5);
}

#[test]
fn fr_ux_02_view_a_saved_view_stores_the_layout_and_a_filter_only_the_filter() {
    let mut model = model();
    model
        .apply_column(&column("memo"), ColumnIntent::Hide)
        .expect("others stay");
    let module = ModuleId::new("jobs").expect("a module");
    let action = ViewBarAction::Save {
        name: "Mine".to_owned(),
        replace: None,
    };
    let ViewCall::Save(request) =
        view_bar::call(action.clone(), &module, ViewKind::View, &model, &Codec).expect("a call")
    else {
        panic!("a save");
    };
    assert_eq!(request.definition.columns.len(), 5);
    assert!(
        request
            .definition
            .columns
            .iter()
            .any(|c| c.id == column("memo") && !c.visible)
    );
    assert!(request.definition.sort.is_some());
    let ViewCall::Save(filter) =
        view_bar::call(action, &module, ViewKind::Filter, &model, &Codec).expect("a call")
    else {
        panic!("a save");
    };
    assert!(filter.definition.columns.is_empty() && filter.definition.sort.is_none());
}

#[test]
fn fr_ux_02_view_the_bar_changes_views_through_view_admin() {
    let backend = MockBackend::new();
    let module = ModuleId::new("jobs").expect("a module");
    backend.queue("delete_view", Ok(()));
    backend.queue("list_views", Ok(Vec::<SavedView>::new()));
    let call = ViewCall::Delete {
        id: late().id,
        expected_revision: 3,
    };
    let left = view_bar::execute(&backend, &module, ViewKind::View, call).expect("deleted");
    assert!(left.is_empty());
    let methods: Vec<_> = backend.calls().iter().map(|call| call.method).collect();
    assert_eq!(methods, ["delete_view", "list_views"]);
    backend.queue::<()>("delete_view", Err(BackendError::Conflict));
    let stale = ViewCall::Delete {
        id: late().id,
        expected_revision: 1,
    };
    let refused = view_bar::execute(&backend, &module, ViewKind::View, stale);
    assert_eq!(refused.err(), Some(BackendError::Conflict));
}

fn row_name(index: usize) -> String {
    let rows = Fake::new(10);
    let texts: Vec<_> = ["code", "name", "status", "amount"]
        .iter()
        .map(|id| rows.cell(index, &column(id)).text)
        .collect();
    texts.join(", ")
}

#[test]
fn fr_ux_02_view_a_click_selects_one_row_ctrl_toggles_and_shift_extends() {
    let mut harness = Harness::new(Fake::new(10));
    harness.click(&row_name(1));
    assert_eq!(
        harness.model.selection().ids().copied().collect::<Vec<_>>(),
        [2]
    );
    harness.click(&row_name(4));
    assert_eq!(
        harness.model.selection().ids().copied().collect::<Vec<_>>(),
        [5]
    );
    harness.modifiers = egui::Modifiers::COMMAND;
    harness.click(&row_name(2));
    assert_eq!(
        harness.model.selection().ids().copied().collect::<Vec<_>>(),
        [3, 5]
    );
    harness.modifiers = egui::Modifiers::SHIFT;
    harness.click(&row_name(7));
    let range: Vec<_> = harness.model.selection().ids().copied().collect();
    assert_eq!(range, [3, 4, 5, 6, 7, 8], "from the last click to this one");
}

#[test]
fn fr_ux_02_view_the_row_checkbox_selects_and_enter_opens_by_record_id() {
    let mut harness = Harness::new(Fake::new(10));
    harness.click(&format!("Select {}", row_name(3)));
    assert!(harness.model.selection().contains(&4));
    // The grid is one Tab stop: the cursor reaches row 6 by Home and Down.
    harness.focus(view::body_id(SALT));
    harness.key(egui::Key::Home, egui::Modifiers::NONE);
    for _ in 0..5 {
        harness.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
    }
    let actions = harness.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(
        actions.contains(&GridAction::Open(6)),
        "{} actions",
        actions.len()
    );
}

fn none() -> egui::Modifiers {
    egui::Modifiers::NONE
}

/// Frames for the scroll that a move asks for to settle.
fn settle(harness: &mut Harness) {
    for _ in 0..12 {
        harness.frame(Vec::new());
    }
}

#[test]
fn nfr_07_view_the_rows_are_not_tab_stops_and_the_body_is_the_one() {
    let mut harness = Harness::new(Fake::new(200));
    let (_, nodes) = harness.frame(Vec::new());
    let stops = |role| {
        nodes
            .iter()
            .filter(|node| node.role() == role && node.supports_action(accesskit::Action::Focus))
            .count()
    };
    assert_eq!(stops(accesskit::Role::Row), 0, "a row is not a Tab stop");
    assert_eq!(stops(accesskit::Role::Grid), 1, "the row area is the stop");
    let grid = nodes
        .iter()
        .find(|node| node.role() == accesskit::Role::Grid)
        .expect("a grid node");
    assert_eq!(grid.label(), Some("Jobs"), "named after its module");
}

#[test]
fn nfr_07_view_down_home_end_and_pages_reach_every_row_not_only_the_first_screen() {
    let mut harness = Harness::new(Fake::new(500));
    harness.focus(view::body_id(SALT));
    harness.key(egui::Key::ArrowDown, none());
    assert_eq!(harness.model.core().cursor(), Some(&1), "the first row");
    harness.key(egui::Key::ArrowDown, none());
    assert_eq!(harness.model.core().cursor(), Some(&2));
    harness.key(egui::Key::ArrowUp, none());
    assert_eq!(harness.model.core().cursor(), Some(&1));
    harness.key(egui::Key::End, none());
    assert_eq!(harness.model.core().cursor(), Some(&500), "the last row");
    harness.rows.drawn.borrow_mut().clear();
    settle(&mut harness);
    assert!(harness.rows.drawn.borrow().contains(&499), "scrolled to it");
    assert_eq!(harness.cursor_label(), Some(row_name(499)));
    harness.key(egui::Key::Home, none());
    assert_eq!(harness.model.core().cursor(), Some(&1));
    harness.key(egui::Key::PageDown, none());
    let paged = *harness.model.core().cursor().expect("a cursor");
    assert!(
        (3..=60).contains(&paged),
        "a page, not a row or the end: {paged}"
    );
    harness.key(egui::Key::PageUp, none());
    assert_eq!(harness.model.core().cursor(), Some(&1));
    harness.key(egui::Key::ArrowUp, none());
    assert_eq!(harness.model.core().cursor(), Some(&1), "no wrapping");
}

#[test]
fn nfr_07_view_space_toggles_and_enter_opens_the_cursor_row() {
    let mut harness = Harness::new(Fake::new(20));
    harness.focus(view::body_id(SALT));
    harness.key(egui::Key::ArrowDown, none());
    harness.key(egui::Key::Space, none());
    assert!(harness.model.selection().contains(&1));
    harness.key(egui::Key::ArrowDown, none());
    harness.key(egui::Key::Space, none());
    let both: Vec<_> = harness.model.selection().ids().copied().collect();
    assert_eq!(both, [1, 2], "Space toggles and keeps the others");
    harness.key(egui::Key::Space, none());
    assert!(!harness.model.selection().contains(&2));
    let actions = harness.key(egui::Key::Enter, none());
    assert!(
        actions.contains(&GridAction::Open(2)),
        "{} actions",
        actions.len()
    );
}

#[test]
fn nfr_07_view_a_row_name_carries_the_selected_state() {
    let mut harness = Harness::new(Fake::new(20));
    harness.focus(view::body_id(SALT));
    harness.key(egui::Key::ArrowDown, none());
    harness.key(egui::Key::Space, none());
    let (_, nodes) = harness.frame(Vec::new());
    let state = |index: usize| {
        let name = row_name(index);
        let node = nodes
            .iter()
            .find(|node| node.label() == Some(name.as_str()));
        node.map(|node| (node.role(), node.is_selected()))
    };
    assert_eq!(state(0), Some((accesskit::Role::Row, Some(true))));
    assert_eq!(state(1), Some((accesskit::Role::Row, Some(false))));
}

#[test]
fn nfr_07_view_group_headers_are_on_the_walk_not_tab_stops() {
    let mut harness = Harness::new(Fake::new(10));
    harness
        .model
        .set_group(&column("status"))
        .expect("sortable");
    let (_, nodes) = harness.frame(Vec::new());
    let focusable = nodes
        .iter()
        .filter(|node| node.label().is_some_and(|name| name.starts_with("Open, 3")))
        .any(|node| node.supports_action(accesskit::Action::Focus));
    assert!(!focusable, "a group header is not a Tab stop");
    harness.focus(view::body_id(SALT));
    harness.key(egui::Key::Home, none());
    assert_eq!(harness.cursor_label().as_deref(), Some("Open, 3 rows"));
    harness.key(egui::Key::ArrowDown, none());
    assert_eq!(harness.cursor_label(), Some(row_name(0)));
    harness.key(egui::Key::End, none());
    assert_eq!(harness.cursor_label(), Some(row_name(9)));
    harness.key(egui::Key::PageUp, none());
    harness.key(egui::Key::Home, none());
    harness.key(egui::Key::Space, none());
    assert!(harness.model.is_group_collapsed("Open"), "Space folds it");
    harness.key(egui::Key::ArrowDown, none());
    assert_eq!(harness.cursor_label().as_deref(), Some("Done, 7 rows"));
}

#[test]
fn nfr_07_view_a_double_click_opens_the_row() {
    let mut harness = Harness::new(Fake::new(10));
    let at = harness.row_rect(3).center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut asked = harness.frame(vec![egui::Event::PointerMoved(at)]).0;
    for pressed in [true, false, true, false] {
        asked.extend(harness.frame(vec![button(pressed)]).0);
    }
    assert!(
        asked.contains(&GridAction::Open(3)),
        "{} actions",
        asked.len()
    );
    assert_eq!(
        harness.model.core().cursor(),
        Some(&3),
        "the cursor follows"
    );
}

#[test]
fn fr_ux_02_view_a_selection_offers_bulk_actions_with_the_reason_when_one_is_not() {
    let mut harness = Harness::new(Fake::new(10));
    harness
        .model
        .selection_mut()
        .select(1)
        .expect("under the cap");
    let (_, nodes) = harness.frame(Vec::new());
    assert!(labels(&nodes).iter().any(|text| text == "Needs a client"));
    let asked = harness.click("Archive");
    assert!(asked.contains(&GridAction::Bulk("archive")));
    let refused = harness.click("Issue");
    assert!(
        !refused
            .iter()
            .any(|action| matches!(action, GridAction::Bulk(_)))
    );
}

#[test]
fn fr_ux_02_view_the_date_chip_names_its_field_and_clears_the_range() {
    let mut harness = Harness::new(Fake::new(3));
    harness.with_date = true;
    let (_, nodes) = harness.frame(Vec::new());
    assert!(
        labels(&nodes)
            .iter()
            .any(|text| text == "Deadline: All time")
    );
    harness.click("Deadline: All time");
    let asked = harness.click("Clear");
    assert!(asked.contains(&GridAction::DateRange(None)));
}

/// The saved-view bar in a window of its own.
struct BarHarness {
    ctx: egui::Context,
    views: Vec<SavedView>,
    time: f64,
}

impl BarHarness {
    fn new(views: Vec<SavedView>) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut bar = Self {
            ctx,
            views,
            time: 0.0,
        };
        bar.frame(Vec::new());
        bar
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (Option<ViewBarAction>, Vec<accesskit::Node>) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 600.0),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut action = None;
        let views = &self.views;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let spec = view_bar::ViewBarSpec {
                    id_salt: SALT,
                    kind: ViewKind::View,
                    views,
                    dropped: 0,
                    texts: texts(),
                };
                action = view_bar::show(ui, &spec).or(action.take());
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        (
            action,
            update.nodes.into_iter().map(|(_, node)| node).collect(),
        )
    }

    fn click(&mut self, label: &str) -> Option<ViewBarAction> {
        let (_, nodes) = self.frame(Vec::new());
        let mut asked = None;
        for events in click_events(&nodes, label, egui::Modifiers::NONE) {
            asked = self.frame(events).0.or(asked);
        }
        asked
    }
}

#[test]
fn fr_ux_02_view_the_bar_saves_a_named_view_and_refuses_an_empty_name() {
    let mut bar = BarHarness::new(Vec::new());
    bar.click("Save the current view…");
    let (_, nodes) = bar.frame(Vec::new());
    let shown = labels(&nodes);
    assert!(
        shown.iter().any(|text| text.contains("1 to 80")),
        "{shown:?}"
    );
    bar.frame(vec![egui::Event::Text("Mine".to_owned())]);
    let saved = bar.click("Save");
    assert_eq!(
        saved,
        Some(ViewBarAction::Save {
            name: "Mine".to_owned(),
            replace: None
        })
    );
}

#[test]
fn fr_ux_02_view_the_bar_applies_updates_and_deletes_only_after_the_confirmation() {
    let mut bar = BarHarness::new(vec![late()]);
    bar.click("Views");
    bar.click("Late ⏵");
    let applied = bar.click("Apply Late");
    assert_eq!(applied, Some(ViewBarAction::Apply(late().id)));
    bar.click("Views");
    bar.click("Late ⏵");
    bar.click("Delete Late");
    let (asked, nodes) = bar.frame(Vec::new());
    assert!(asked.is_none(), "nothing is deleted before the answer");
    assert!(labels(&nodes).iter().any(|text| text == "Delete Late?"));
    let deleted = bar.click("Delete");
    assert_eq!(
        deleted,
        Some(ViewBarAction::Delete {
            id: late().id,
            expected_revision: 3
        })
    );
}

/// A painted shape of one row, as the tests read it.
struct Painted {
    rect: egui::Rect,
    fill: egui::Color32,
    stroke: egui::Stroke,
    /// The words and their colour, for a text.
    text: Option<(String, egui::Color32)>,
    /// An open line, as the check mark of a checked box is.
    line: bool,
}

impl Painted {
    fn of(shape: &egui::Shape) -> Option<Self> {
        let mut painted = Self {
            rect: shape.visual_bounding_rect(),
            fill: egui::Color32::TRANSPARENT,
            stroke: egui::Stroke::NONE,
            text: None,
            line: false,
        };
        match shape {
            egui::Shape::Rect(rect) => {
                painted.rect = rect.rect;
                painted.fill = rect.fill;
                painted.stroke = rect.stroke;
            }
            egui::Shape::Text(text) => {
                let format = text.galley.job.sections.first().map(|s| s.format.color);
                let colour =
                    text.override_text_color
                        .or(format)
                        .map_or(text.fallback_color, |colour| {
                            if colour == egui::Color32::PLACEHOLDER {
                                text.fallback_color
                            } else {
                                colour
                            }
                        });
                painted.text = Some((text.galley.text().to_owned(), colour));
            }
            egui::Shape::Path(path) => painted.line = !path.closed,
            egui::Shape::LineSegment { .. } => {}
            _ => return None,
        }
        Some(painted)
    }
}

fn flatten(shape: &egui::Shape, found: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| flatten(shape, found)),
        other => found.extend(Painted::of(other)),
    }
}

/// The shapes drawn inside `row`, in paint order.
fn inside(shapes: &[egui::epaint::ClippedShape], row: egui::Rect) -> Vec<Painted> {
    let mut found = Vec::new();
    for clipped in shapes {
        flatten(&clipped.shape, &mut found);
    }
    found.retain(|painted| {
        row.contains(painted.rect.center()) && painted.rect.height() <= row.height()
    });
    found
}

fn role(role: ColorRole, dark: bool) -> egui::Color32 {
    Role::of_role(role).of(dark)
}

fn is_fill(painted: &Painted, dark: bool) -> bool {
    painted.fill == role(ColorRole::Selection, dark)
}

fn is_marker(painted: &Painted, row: egui::Rect, dark: bool) -> bool {
    painted.fill == role(ColorRole::Accent, dark)
        && painted.rect.width() == 3.0
        && painted.rect.left() == row.left()
        && painted.rect.height() == row.height()
}

/// The mark of a checked box or the check glyph, in the lead column.
fn is_check(painted: &Painted, row: egui::Rect, dark: bool) -> bool {
    let accent = role(ColorRole::Accent, dark);
    let leading = painted.rect.center().x < row.left() + 36.0;
    let glyph = painted
        .text
        .as_ref()
        .is_some_and(|(text, colour)| text == "\u{2713}" && *colour == accent);
    leading && (glyph || painted.line)
}

/// WCAG 2.1 relative luminance.
fn luminance(colour: egui::Color32) -> f64 {
    let channel = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(colour.r()) + 0.7152 * channel(colour.g()) + 0.0722 * channel(colour.b())
}

fn contrast(first: egui::Color32, second: egui::Color32) -> f64 {
    let (first, second) = (luminance(first), luminance(second));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

/// The colour as a greyscale display shows it (Rec. 601 luma).
fn grey(colour: egui::Color32) -> egui::Color32 {
    let luma = 0.299 * f32::from(colour.r())
        + 0.587 * f32::from(colour.g())
        + 0.114 * f32::from(colour.b());
    egui::Color32::from_gray(luma.round() as u8)
}

impl Harness {
    fn themed(rows: Fake, dark: bool) -> Self {
        let mut harness = Self::new(rows);
        palette::install(&harness.ctx);
        harness.ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        harness.frame(Vec::new());
        harness.frame(Vec::new());
        harness
    }

    fn row_rect(&self, record: u32) -> egui::Rect {
        self.ctx
            .read_response(view::row_id(SALT, &record))
            .unwrap_or_else(|| panic!("row {record} is not drawn"))
            .rect
    }

    fn painted(&mut self, record: u32) -> Vec<Painted> {
        self.frame(Vec::new());
        inside(&self.shapes, self.row_rect(record))
    }

    fn select(&mut self, records: impl IntoIterator<Item = u32>) {
        self.model
            .selection_mut()
            .select_all(records)
            .expect("under the cap");
        // The selection bar moves the rows down.
        self.frame(Vec::new());
        self.frame(Vec::new());
    }

    fn hover(&mut self, record: u32) {
        let at = self.row_rect(record).center();
        self.frame(vec![egui::Event::PointerMoved(at)]);
    }
}

#[test]
fn fr_01_a_selected_row_has_the_full_fill_the_marker_and_the_check() {
    for dark in [false, true] {
        let mut harness = Harness::themed(Fake::new(3), dark);
        harness.select([2]);
        for record in 1..=3 {
            let row = harness.row_rect(record);
            let shapes = harness.painted(record);
            let found = [
                shapes.iter().any(|shape| is_fill(shape, dark)),
                shapes.iter().any(|shape| is_marker(shape, row, dark)),
                shapes.iter().any(|shape| is_check(shape, row, dark)),
            ];
            assert_eq!(found, [record == 2; 3], "row {record}, dark {dark}");
        }
        harness.model.selection_mut().clear();
        let row = harness.row_rect(2);
        let cleared = harness.painted(2);
        assert!(!cleared.iter().any(|shape| is_fill(shape, dark)
            || is_marker(shape, row, dark)
            || is_check(shape, row, dark)));
    }
}

#[test]
fn fr_02_the_focus_outline_stays_on_top_of_selection_and_hover() {
    for dark in [false, true] {
        let mut harness = Harness::themed(Fake::new(3), dark);
        harness.select([2]);
        harness.focus_row(2);
        harness.hover(2);
        let row = harness.row_rect(2);
        let shapes = harness.painted(2);
        let tint = harness
            .ctx
            .style_of(harness.ctx.theme())
            .visuals
            .widgets
            .hovered
            .weak_bg_fill
            .gamma_multiply(0.5);
        let at = |wanted: &dyn Fn(&Painted) -> bool| shapes.iter().position(wanted);
        let fill = at(&|shape| is_fill(shape, dark)).expect("the fill");
        let hover = at(&|shape| shape.fill == tint).expect("the hover tint");
        let marker = at(&|shape| is_marker(shape, row, dark)).expect("the marker");
        assert!(
            at(&|shape| is_check(shape, row, dark)).is_some(),
            "the check"
        );
        assert!(fill < hover && hover < marker, "{fill} {hover} {marker}");
        let last = shapes.last().expect("shapes");
        let outline = egui::Stroke::new(2.0_f32, role(ColorRole::Focus, dark));
        assert_eq!(last.stroke, outline, "dark {dark}");
        assert_eq!(last.rect, row.shrink(1.0));
    }
}

#[test]
fn fr_02_a_focused_row_that_is_not_selected_has_the_outline_only() {
    let mut harness = Harness::themed(Fake::new(3), false);
    harness.focus_row(2);
    let row = harness.row_rect(2);
    let shapes = harness.painted(2);
    assert!(!shapes.iter().any(|shape| is_fill(shape, false)
        || is_marker(shape, row, false)
        || is_check(shape, row, false)));
    let outline = egui::Stroke::new(2.0_f32, role(ColorRole::Focus, false));
    assert_eq!(shapes.last().expect("shapes").stroke, outline);
}

#[test]
fn nfr_01_the_selected_row_meets_contrast_in_both_themes_and_in_grey() {
    for dark in [false, true] {
        let mut harness = Harness::themed(Fake::new(3), dark);
        harness.select([2]);
        let row = harness.row_rect(2);
        let shapes = harness.painted(2);
        let fill = shapes
            .iter()
            .find(|shape| is_fill(shape, dark))
            .expect("the fill")
            .fill;
        let marker = shapes
            .iter()
            .find(|shape| is_marker(shape, row, dark))
            .expect("the marker")
            .fill;
        let text = shapes
            .iter()
            .filter_map(|shape| shape.text.as_ref())
            .find(|(text, _)| text == "Job 1")
            .expect("the name cell")
            .1;
        let hovered = role(ColorRole::Subtle, dark).gamma_multiply(0.5);
        let under_pointer = fill.blend(hovered);
        for background in [fill, under_pointer] {
            // The check and the focus outline share the marker's colour or are
            // the same role value; each is measured.
            for mark in [marker, role(ColorRole::Focus, dark)] {
                assert!(contrast(mark, background) >= 3.0, "dark {dark}");
                assert!(contrast(grey(mark), grey(background)) >= 3.0, "dark {dark}");
            }
            assert!(contrast(text, background) >= 4.5, "dark {dark}");
        }
    }
}

#[test]
fn fr_01_every_selected_row_is_marked_at_the_selection_cap() {
    let mut harness = Harness::themed(Fake::new(500), false);
    harness.select(1..=500);
    harness.frame(Vec::new());
    let drawn: Vec<u32> = (1..=500)
        .filter(|record| {
            harness
                .ctx
                .read_response(view::row_id(SALT, record))
                .is_some()
        })
        .collect();
    assert!(drawn.len() >= 5, "{drawn:?}");
    // The last drawn row may be cut by the viewport.
    for record in &drawn[..drawn.len() - 1] {
        let row = harness.row_rect(*record);
        let shapes = harness.painted(*record);
        assert!(shapes.iter().any(|shape| is_marker(shape, row, false)));
        assert!(shapes.iter().any(|shape| is_check(shape, row, false)));
    }
}

/// Paints one row of the shared painter and returns its shapes and the values
/// the accessibility tree reads.
fn paint_one(row: &RowPaint) -> (Vec<Painted>, Vec<String>) {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    palette::install(&ctx);
    ctx.set_theme(egui::Theme::Light);
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 36.0));
    let mut output = egui::FullOutput::default();
    for _ in 0..2 {
        output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| view::paint_row(ui, rect, row));
        });
    }
    let update = output.platform_output.accesskit_update.expect("a tree");
    let nodes: Vec<_> = update.nodes.into_iter().map(|(_, node)| node).collect();
    (inside(&output.shapes, rect), labels(&nodes))
}

fn plain_row(mode: SelectionMode, selected: bool, cells: &[PaintCell]) -> RowPaint<'_> {
    RowPaint {
        selected,
        hovered: false,
        focused: false,
        check_focused: false,
        mode,
        cells,
    }
}

#[test]
fn fr_01_a_single_selection_marks_the_row_with_a_check_glyph() {
    let row = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 36.0));
    for selected in [true, false] {
        let (shapes, _) = paint_one(&plain_row(SelectionMode::Single, selected, &[]));
        let glyph = shapes.iter().any(|shape| is_check(shape, row, false));
        assert_eq!(glyph, selected);
        assert!(!shapes.iter().any(|shape| shape.line), "no check box");
    }
}

#[test]
fn fr_10_each_status_tone_draws_its_own_mark_and_the_words() {
    let tones = [Tone::Neutral, Tone::Success, Tone::Warning, Tone::Danger];
    let mut marks = BTreeSet::new();
    for tone in tones {
        for words in ["Open", ""] {
            let cells = [PaintCell {
                cell: Cell::status(tone, words),
                width: 200.0,
                numeric: false,
            }];
            let (shapes, spoken) = paint_one(&plain_row(SelectionMode::Single, false, &cells));
            let shown = format!("{} {words}", tone.mark());
            assert!(
                shapes
                    .iter()
                    .filter_map(|shape| shape.text.as_ref())
                    .any(|(text, _)| *text == shown),
                "{shown:?}"
            );
            assert!(spoken.contains(&shown), "{spoken:?}");
        }
        marks.insert(tone.mark());
    }
    assert_eq!(marks.len(), 4);
}

/// The Jobs and Invoices windows over the query layer: the reads they emit are
/// the ones they emitted at 22e3d4e (FR-04), written out here as literals.
mod window_regression {
    use wl_backend_api::mock::MockBackend;
    use wl_backend_api::*;

    use crate::features::catalog::harness::{Frame, Screen};
    use crate::features::{Feature, invoices, jobs};
    use crate::worker::Command;

    fn id(n: u8) -> RecordId {
        RecordId::from_bytes([n; 16])
    }

    /// Page one of three rows holds two and offers the rest; page two ends it.
    fn page<T>(rows: Vec<T>, first: bool) -> Page<T> {
        Page {
            rows,
            next: first.then(|| Cursor("p2".to_owned())),
            total: Some(3),
        }
    }

    fn eur(amount: &str) -> Amount {
        Amount {
            currency: "EUR".to_owned(),
            amount: amount.to_owned(),
        }
    }

    fn job(n: u8) -> jobs::worker::Listed {
        jobs::worker::Listed {
            row: JobRow {
                id: JobId(id(n)),
                code: format!("JB-{n}"),
                name: format!("Job {n}"),
                client: ClientId(id(1)),
                project: None,
                deadline_at: None,
                status: Coded {
                    value: Some(WorkStatus::Open),
                    code: "open".to_owned(),
                    needs_review: false,
                },
                total: eur("85.00"),
                revision: 1,
                billing: JobBilling::Unbilled,
            },
            client: "Aster".to_owned(),
        }
    }

    fn invoice(n: u8) -> InvoiceRow {
        InvoiceRow {
            id: RecordRef {
                kind: RecordKind::Invoice,
                id: id(n),
                code: Some(format!("IV-{n}")),
                number: Some(format!("2026-000{n}")),
            },
            client: ClientId(id(1)),
            client_name: "Aster".to_owned(),
            status: DocumentStatus::Issued,
            settlement: None,
            overdue: false,
            currency: "EUR".to_owned(),
            issue_on: None,
            due_on: None,
            total: Some(eur("85.00")),
            outstanding: None,
            flags: Vec::new(),
            revision: 1,
        }
    }

    type Asked<Q> = Vec<(Q, Option<Cursor>)>;

    fn sync_jobs(
        screen: &mut Screen,
        model: &mut jobs::model::Model,
        asked: &mut Asked<JobQuery>,
    ) -> Frame {
        loop {
            let frame = screen.settle(model);
            let commands = std::mem::take(&mut screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Jobs(tag, jobs::worker::Request::List { query, cursor }) = command
                else {
                    panic!("only job list reads");
                };
                let first = cursor.is_none();
                let rows = if first {
                    vec![job(1), job(2)]
                } else {
                    vec![job(3)]
                };
                asked.push((query, cursor));
                model.apply(tag, Ok(jobs::worker::Reply::Page(page(rows, first))));
            }
        }
    }

    fn sync_invoices(
        screen: &mut Screen,
        model: &mut invoices::model::Model,
        asked: &mut Asked<InvoiceQuery>,
    ) -> Frame {
        let backend = MockBackend::new();
        loop {
            let frame = screen.settle(model);
            let commands = std::mem::take(&mut screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Invoices(tag, request) = command else {
                    panic!("only invoice reads");
                };
                let invoices::worker::Request::List { query, cursor } = &request else {
                    panic!("only invoice list reads: {request:?}");
                };
                let first = cursor.is_none();
                let rows = if first {
                    vec![invoice(1), invoice(2)]
                } else {
                    vec![invoice(3)]
                };
                asked.push((query.clone(), cursor.clone()));
                backend.queue("list_invoices", Ok(page(rows, first)));
                model.apply(tag, invoices::worker::handle(&backend, request));
            }
        }
    }

    fn press(screen: &mut Screen, model: &mut impl Feature, context: &'static str) {
        let name = screen.tr(context);
        screen.press(model, &name);
    }

    #[test]
    fn fr_04_jobs_window_sort_filter_and_load_more_emit_the_base_reads() {
        let mut screen = Screen::new(Language::En);
        let mut model = jobs::model::Model::default();
        let mut asked = Vec::new();
        sync_jobs(&mut screen, &mut model, &mut asked);
        press(&mut screen, &mut model, "field.job.deadline_at");
        sync_jobs(&mut screen, &mut model, &mut asked);
        press(&mut screen, &mut model, "jobs.status.completed");
        let filtered = sync_jobs(&mut screen, &mut model, &mut asked);
        assert!(filtered.shows("2 of 3 rows loaded"), "{:?}", filtered.texts);
        press(&mut screen, &mut model, "grid.footer.more");
        let more = sync_jobs(&mut screen, &mut model, &mut asked);
        assert!(more.shows("3 of 3 rows loaded"), "{:?}", more.texts);

        let sorted = JobQuery {
            sort: SortSpec {
                group: None,
                key: JobSortKey::DeadlineAt,
                direction: Direction::Desc,
            },
            ..JobQuery::default()
        };
        let completed = JobQuery {
            status: Some(WorkStatus::Completed),
            ..sorted.clone()
        };
        let expected = [
            (JobQuery::default(), None),
            (sorted, None),
            (completed.clone(), None),
            (completed, Some(Cursor("p2".to_owned()))),
        ];
        assert_eq!(asked, expected);
    }

    #[test]
    fn fr_04_invoices_window_sort_filter_and_load_more_emit_the_base_reads() {
        let mut screen = Screen::new(Language::En);
        let mut model = invoices::model::Model::default();
        let mut asked = Vec::new();
        sync_invoices(&mut screen, &mut model, &mut asked);
        press(&mut screen, &mut model, "invoices.field.total");
        sync_invoices(&mut screen, &mut model, &mut asked);
        press(&mut screen, &mut model, "invoices.filter.overdue");
        let filtered = sync_invoices(&mut screen, &mut model, &mut asked);
        assert!(filtered.shows("2 of 3 rows loaded"), "{:?}", filtered.texts);
        press(&mut screen, &mut model, "grid.footer.more");
        let more = sync_invoices(&mut screen, &mut model, &mut asked);
        assert!(more.shows("3 of 3 rows loaded"), "{:?}", more.texts);

        let sorted = InvoiceQuery {
            sort: SortSpec {
                group: None,
                key: InvoiceSortKey::Total,
                direction: Direction::Asc,
            },
            ..InvoiceQuery::default()
        };
        let overdue = InvoiceQuery {
            overdue_only: true,
            ..sorted.clone()
        };
        let expected = [
            (InvoiceQuery::default(), None),
            (sorted, None),
            (overdue.clone(), None),
            (overdue, Some(Cursor("p2".to_owned()))),
        ];
        assert_eq!(asked, expected);
    }
}
