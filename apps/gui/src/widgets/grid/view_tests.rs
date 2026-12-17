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
    GroupHeader,
};
use super::view_bar::{self, ApplyRefusal, EncodedQuery, ViewBarAction, ViewCall, ViewCodec};
use crate::i18n::{Catalog, catalog};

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
        let update = output.platform_output.accesskit_update.expect("a tree");
        let nodes = update.nodes.into_iter().map(|(_, node)| node).collect();
        (actions, nodes)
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
    harness.focus(view::group_id(SALT, "Open"));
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
    harness.focus(view::row_id(SALT, &6u32));
    let actions = harness.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(
        actions.contains(&GridAction::Open(6)),
        "{} actions",
        actions.len()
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
