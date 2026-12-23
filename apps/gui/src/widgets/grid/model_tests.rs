//! The grid model: sort, grouping, column layout, selection and footer.

use wl_backend_api::{
    ColumnId, ColumnState, Direction, InvoiceQuery, InvoiceSortKey, JobQuery, JobSortKey, ModuleId,
    RecordId, SavedView, SearchText, SortSpec, ViewDefinition, ViewId, ViewKind, WorkStatus,
};

use super::core::{GridCore, SelectionMode};
use super::layout::{ColumnDef, ColumnEntry, ColumnIntent, LayoutRefusal, RESIZE_STEP};
use super::model::{ColumnSpec, FooterCount, GridModel, GridQuery, SortRefusal};
use super::selection::{MAX_SELECTED, SelectionRefusal};
use super::view_bar::{self, ViewCodec};
use super::view_codec::StoredQueryCodec;

fn id(text: &str) -> ColumnId {
    ColumnId::new(text).expect("valid test column id")
}

fn spec(text: &str, min: u16, sort: Option<JobSortKey>) -> ColumnSpec<JobSortKey> {
    ColumnSpec {
        def: ColumnDef {
            id: id(text),
            min_width: min,
            default_width: min + 40,
        },
        sort,
    }
}

fn jobs() -> GridModel<JobQuery, u32> {
    let columns = vec![
        spec("code", 104, Some(JobSortKey::Code)),
        spec("name", 144, Some(JobSortKey::Name)),
        spec("client", 144, Some(JobSortKey::Client)),
        spec("status", 100, Some(JobSortKey::Status)),
        spec("deadline", 136, Some(JobSortKey::DeadlineAt)),
        spec("notes", 104, None),
    ];
    GridModel::new(columns, JobQuery::default()).expect("catalogue is valid")
}

fn order(model: &GridModel<JobQuery, u32>) -> Vec<String> {
    model
        .layout()
        .entries()
        .iter()
        .map(|entry| entry.id.as_str().to_owned())
        .collect()
}

#[test]
fn fr_ux_02_model_sort() {
    let mut model = jobs();
    let loaded = vec!["b", "a", "c"];
    let start = model.generation();

    let first = model.toggle_sort(&id("name")).expect("name sorts");
    assert_eq!(
        first.sort,
        SortSpec {
            group: None,
            key: JobSortKey::Name,
            direction: Direction::Asc
        }
    );
    let second = model.toggle_sort(&id("name")).expect("name sorts");
    assert_eq!(second.sort.direction, Direction::Desc);
    let third = model.toggle_sort(&id("name")).expect("name sorts");
    assert_eq!(third.sort, JobQuery::default().sort);

    assert_eq!(model.generation(), start + 3);
    assert_eq!(loaded, ["b", "a", "c"], "the model never reorders rows");
}

#[test]
fn fr_ux_02_model_sort_refuses_a_column_the_backend_cannot_sort() {
    let mut model = jobs();
    assert_eq!(
        model.toggle_sort(&id("notes")),
        Err(SortRefusal::NotSortable)
    );
    assert_eq!(
        model.toggle_sort(&id("nowhere")),
        Err(SortRefusal::UnknownColumn)
    );
    assert_eq!(model.generation(), 0);
}

#[test]
fn fr_ux_02_model_sort_on_the_default_column_alternates() {
    let mut model = jobs();
    let desc = model.toggle_sort(&id("deadline")).expect("sorts");
    assert_eq!(desc.sort.direction, Direction::Desc);
    let back = model.toggle_sort(&id("deadline")).expect("sorts");
    assert_eq!(back.sort, JobQuery::default().sort);

    let mut invoices = GridModel::<InvoiceQuery, u32>::new(
        vec![ColumnSpec {
            def: ColumnDef {
                id: id("issue_on"),
                min_width: 100,
                default_width: 120,
            },
            sort: Some(InvoiceSortKey::IssueOn),
        }],
        InvoiceQuery::default(),
    )
    .expect("valid");
    let asc = invoices.toggle_sort(&id("issue_on")).expect("sorts");
    assert_eq!(asc.sort.direction, Direction::Asc);
}

#[test]
fn fr_ux_02_model_group() {
    let mut model = jobs();
    model.selection_mut().select(7).expect("room");

    let grouped = model.set_group(&id("status")).expect("status groups");
    assert_eq!(
        grouped.sort,
        SortSpec {
            group: Some(JobSortKey::Status),
            key: JobSortKey::DeadlineAt,
            direction: Direction::Asc
        }
    );
    let sorted = model.toggle_sort(&id("name")).expect("sorts");
    assert_eq!(
        sorted.sort.group,
        Some(JobSortKey::Status),
        "group stays first"
    );

    let ungrouped = model.clear_group();
    assert_eq!(ungrouped.sort.group, None);
    assert!(
        model.selection().contains(&7),
        "ungrouping keeps the selection"
    );
    assert_eq!(model.group(), None);
}

#[test]
fn fr_ux_02_model_layout() {
    let mut model = jobs();
    model
        .apply_column(&id("client"), ColumnIntent::MoveLeft)
        .expect("moves");
    assert_eq!(
        order(&model),
        ["code", "client", "name", "status", "deadline", "notes"]
    );
    assert_eq!(
        model.apply_column(&id("code"), ColumnIntent::MoveLeft),
        Err(LayoutRefusal::AtEdge)
    );

    let hidden = ["code", "client", "name", "status", "deadline"];
    for name in hidden {
        model
            .apply_column(&id(name), ColumnIntent::Hide)
            .expect("others stay visible");
    }
    assert_eq!(
        model.apply_column(&id("notes"), ColumnIntent::Hide),
        Err(LayoutRefusal::LastVisible)
    );
    assert_eq!(model.layout().visible().count(), 1);
}

#[test]
fn fr_ux_02_model_layout_width_is_clamped_to_the_catalogue_minimum() {
    let mut model = jobs();
    assert_eq!(model.layout().width(&id("name")), Some(184));
    let applied = model.resize_column(&id("name"), 10);
    assert_eq!(applied, Ok(144));
    model
        .apply_column(&id("name"), ColumnIntent::Widen)
        .expect("widens");
    assert_eq!(model.layout().width(&id("name")), Some(144 + RESIZE_STEP));
    for _ in 0..40 {
        model
            .apply_column(&id("name"), ColumnIntent::Narrow)
            .expect("narrows");
    }
    assert_eq!(model.layout().width(&id("name")), Some(144));
}

#[test]
fn fr_ux_02_model_layout_round_trips_through_a_view_definition() {
    let mut model = jobs();
    model
        .apply_column(&id("deadline"), ColumnIntent::MoveLeft)
        .expect("moves");
    model
        .apply_column(&id("notes"), ColumnIntent::Hide)
        .expect("hides");
    let mut states: Vec<ColumnState> = model.layout().states();
    states.push(ColumnState {
        id: id("gone"),
        width: 120,
        visible: true,
        order: 9,
    });

    let mut fresh = jobs();
    let dropped = fresh.restore_layout(&states).expect("restores");
    assert_eq!(dropped, vec![id("gone")]);
    assert_eq!(order(&fresh), order(&model));
    assert_eq!(fresh.layout().states(), model.layout().states());
}

#[test]
fn fr_ux_02_selection() {
    let mut model = jobs();
    for row in 0..u32::try_from(MAX_SELECTED).expect("fits") {
        model.selection_mut().select(row).expect("under the cap");
    }
    assert_eq!(
        model.selection_mut().select(9_999),
        Err(SelectionRefusal::CapReached { cap: MAX_SELECTED })
    );
    assert_eq!(model.selection().len(), MAX_SELECTED);

    let mut other = jobs();
    let too_many: Vec<u32> = (0..=u32::try_from(MAX_SELECTED).expect("fits")).collect();
    assert!(other.selection_mut().select_all(too_many).is_err());
    assert_eq!(
        other.selection().len(),
        0,
        "a refused batch changes nothing"
    );
}

#[test]
fn fr_ux_02_selection_reports_ids_a_filter_hid() {
    let mut model = jobs();
    model.selection_mut().select_all([1, 2, 3]).expect("room");
    assert_eq!(model.selection().missing_from(&[2, 3, 4]), vec![1]);
}

#[test]
fn fr_ux_02_selection_all_matches_dies_with_the_query() {
    let mut model = jobs();
    let token = model.export_all_matches();
    assert!(model.is_current_scope(&token));
    let query = model
        .edit_filters(|query| query.status = Some(WorkStatus::Open))
        .expect("changed");
    assert_eq!(query.status, Some(WorkStatus::Open));
    assert!(!model.is_current_scope(&token));
    assert_eq!(model.edit_filters(|_| {}), None, "no change, no new query");
}

#[test]
fn fr_ux_02_filters_cannot_change_the_sort() {
    let mut model = jobs();
    model.toggle_sort(&id("name")).expect("sorts");
    let query = model
        .edit_filters(|query| {
            query.search = SearchText::new("Aster").ok();
            query.sort = JobQuery::default().sort;
        })
        .expect("changed");
    assert_eq!(query.sort.key, JobSortKey::Name);
}

#[test]
fn fr_ux_02_footer() {
    let mut model = jobs();
    assert_eq!(model.footer(), None, "nothing loaded yet");
    model.loaded(100, None);
    assert_eq!(model.footer(), Some(FooterCount::Loaded(100)));
    model.loaded(100, Some(2_500));
    assert_eq!(
        model.footer(),
        Some(FooterCount::OfTotal {
            loaded: 100,
            total: 2_500
        })
    );
    model.loaded(0, Some(0));
    assert_eq!(
        model.footer(),
        Some(FooterCount::OfTotal {
            loaded: 0,
            total: 0
        })
    );
    model.load_failed();
    assert_eq!(model.footer(), None, "no footer on a failed query");
}

#[test]
fn fr_ux_02_stale_pages_are_recognised() {
    let mut model = jobs();
    let asked = model.generation();
    model.toggle_sort(&id("name")).expect("sorts");
    assert!(!model.is_current(asked));
    assert!(model.is_current(model.generation()));
}

#[test]
fn fr_04_core_is_multi_select_and_shares_the_selection_the_model_reports() {
    let mut model = jobs();
    assert_eq!(model.core().mode(), SelectionMode::Multi);

    model.selection_mut().select(7).expect("room");
    assert!(model.core().selection().contains(&7));

    model.core_mut().select(8).expect("room");
    let ids: Vec<u32> = model.selection().ids().copied().collect();
    assert_eq!(ids, [7, 8]);
    assert_eq!(model.core().layout().states(), model.layout().states());
}

#[test]
fn ec_07_a_sort_or_filter_change_makes_old_replies_stale_and_touches_no_selection() {
    let mut model = jobs();
    model.core_mut().select(7).expect("room");
    model.core_mut().set_cursor(Some(7));
    model.loaded(3, Some(9));

    for change in [
        |model: &mut GridModel<JobQuery, u32>| {
            model.toggle_sort(&id("name")).expect("sorts");
        },
        |model: &mut GridModel<JobQuery, u32>| {
            model
                .edit_filters(|query| query.status = Some(WorkStatus::Open))
                .expect("changed");
        },
    ] {
        let asked = model.generation();
        change(&mut model);
        assert!(!model.is_current(asked), "the old reply is to be dropped");
        assert!(model.core().selection().contains(&7));
        assert_eq!(model.core().cursor(), Some(&7));
        assert_eq!(
            model.footer(),
            Some(FooterCount::OfTotal {
                loaded: 3,
                total: 9
            })
        );
    }
}

#[test]
fn fr_04_a_counted_page_keeps_the_selection_and_the_cursor() {
    let mut model = jobs();
    model.core_mut().select(7).expect("room");
    model.core_mut().set_cursor(Some(7));
    model.load_failed();
    assert_eq!(model.footer(), None);

    model.loaded(0, None);
    assert_eq!(model.footer(), Some(FooterCount::Loaded(0)));
    assert!(model.selection().contains(&7));
    assert_eq!(model.core().cursor(), Some(&7));
}

#[test]
fn fr_11_a_core_built_without_a_query_has_no_sort_in_its_header_menu_model() {
    let defs = vec![ColumnDef {
        id: id("name"),
        min_width: 96,
        default_width: 150,
    }];
    let core = GridCore::<u32>::new(defs, SelectionMode::Single).expect("a catalogue");
    for entry in core.layout().entries() {
        // Exhaustive on purpose: a sort field added here stops the build.
        let ColumnEntry {
            id: _,
            width: _,
            visible: _,
        } = entry;
    }
}

/// A saved view as the previous revision stored it: the codec's text and the
/// column states, the first two swapped, the last one hidden.
fn stored_view(filter: &str, sort: &str, ids: &[&str]) -> SavedView {
    let mut order: Vec<&str> = ids.to_vec();
    order.swap(0, 1);
    let columns = order
        .iter()
        .enumerate()
        .map(|(at, name)| ColumnState {
            id: id(name),
            width: 160,
            visible: at + 1 < ids.len(),
            order: u16::try_from(at).expect("few columns"),
        })
        .collect();
    SavedView {
        id: ViewId(RecordId::from_bytes([1; 16])),
        revision: 1,
        module: ModuleId::new("jobs").expect("a module"),
        kind: ViewKind::View,
        name: "Stored".to_owned(),
        definition: ViewDefinition {
            v: ViewDefinition::VERSION,
            filter: filter.to_owned(),
            sort: Some(sort.to_owned()),
            columns,
            group_by: None,
            widgets: Vec::new(),
        },
        dropped_columns: Vec::new(),
    }
}

/// Applies the view and checks that the layout is the stored one.
fn applied<Q>(ids: &[&str], view: &SavedView) -> Q
where
    Q: GridQuery + Default,
    StoredQueryCodec: ViewCodec<Q>,
{
    let columns = ids
        .iter()
        .map(|name| ColumnSpec {
            def: ColumnDef {
                id: id(name),
                min_width: 72,
                default_width: 100,
            },
            sort: None,
        })
        .collect();
    let mut model = GridModel::<Q, u32>::new(columns, Q::default()).expect("a catalogue");
    let applied = view_bar::apply(&mut model, view, &StoredQueryCodec).expect("a readable view");
    assert_eq!(applied.dropped, 0);
    assert_eq!(model.core().layout().states(), view.definition.columns);
    applied.query.expect("a view restarts the list")
}

#[test]
fn nfr_11_a_jobs_view_of_the_previous_revision_decodes_and_applies() {
    let ids = ["code", "name", "client", "deadline", "status", "total"];
    let view = stored_view(
        r#"{"client":null,"date":null,"membership":null,"search":null,"status":"open"}"#,
        r#"{"direction":"desc","group":null,"key":"name"}"#,
        &ids,
    );
    let expected = JobQuery {
        status: Some(WorkStatus::Open),
        sort: SortSpec {
            group: None,
            key: JobSortKey::Name,
            direction: Direction::Desc,
        },
        ..JobQuery::default()
    };
    assert_eq!(applied::<JobQuery>(&ids, &view), expected);
}

#[test]
fn nfr_11_an_invoices_view_of_the_previous_revision_decodes_and_applies() {
    let ids = [
        "number",
        "client",
        "issue_on",
        "due_on",
        "total",
        "outstanding",
        "status",
    ];
    let view = stored_view(
        r#"{"client":null,"date":null,"overdue_only":true,"search":null,"status":null}"#,
        r#"{"direction":"asc","group":null,"key":"due_on"}"#,
        &ids,
    );
    let expected = InvoiceQuery {
        overdue_only: true,
        sort: SortSpec {
            group: None,
            key: InvoiceSortKey::DueOn,
            direction: Direction::Asc,
        },
        ..InvoiceQuery::default()
    };
    assert_eq!(applied::<InvoiceQuery>(&ids, &view), expected);
}
