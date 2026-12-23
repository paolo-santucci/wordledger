//! The invoices list on the shared grid (V18, C38 to C42, C71, C73): bulk
//! requests by stable id, the scoped total of the footer and the typed sort.

use eframe::egui;
use wl_backend_api::*;

use super::grid::{BulkAsk, ExportAsk};
use super::invoices_tests::{Desk, day, id, page, reference, row};
use crate::acceptance_tests::{LANGUAGES, Size, Window};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature};
use crate::layout_tests::run_scene;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::grid::model::GridQuery;
use crate::widgets::grid::view::GridAction;
use crate::widgets::grid::view_bar;
use crate::widgets::grid::view_codec::StoredQueryCodec;

fn invoice(n: u8) -> InvoiceRow {
    InvoiceRow {
        id: reference(RecordKind::Invoice, n, &format!("2026-{n:04}")),
        ..row()
    }
}

fn loaded(total: u64, count: u8) -> Desk {
    let desk = Desk::new(Language::En);
    let rows = (1..=count).map(invoice).collect();
    desk.backend.queue(
        "list_invoices",
        Ok(Page {
            rows,
            next: None,
            total: Some(total),
        }),
    );
    desk
}

fn select(desk: &mut Desk, count: u8) {
    for n in 1..=count {
        desk.model
            .grid
            .selection_mut()
            .select(id(n))
            .expect("under the cap");
    }
}

/// FR-04: uses only calls that exist at 22e3d4e, where the expected requests
/// were recorded.
#[test]
fn invoices_query_layer_asks_what_it_asked() {
    let mut desk = Desk::new(Language::En);
    let first = |n: u8, next: Option<&str>| {
        Ok(Page {
            rows: vec![invoice(n)],
            next: next.map(|next| Cursor(next.to_owned())),
            total: Some(2),
        })
    };
    let queue = |desk: &Desk, reply| desk.backend.queue("list_invoices", reply);
    queue(&desk, first(1, Some("p2")));
    desk.sync();

    queue(&desk, first(1, Some("p2")));
    desk.press_named("Total");
    queue(&desk, first(1, Some("p2")));
    desk.press_named("Issued");

    let view = stored_view();
    queue(&desk, first(1, Some("p2")));
    let applied = view_bar::apply(&mut desk.model.grid, &view, &StoredQueryCodec);
    assert_eq!(applied.expect("a readable view").dropped, 0);
    assert_eq!(desk.model.grid.layout().states(), view.definition.columns);
    desk.model.list.invalidate();
    desk.sync();

    queue(&desk, first(2, None));
    let frame = desk.press_named("Load more");

    assert!(frame.shows("2 of 2 rows loaded"), "{:?}", frame.texts);
    let asked: Vec<String> = desk
        .backend
        .calls()
        .into_iter()
        .map(|call| call.arguments)
        .collect();
    assert_eq!(asked, RECORDED);
}

const RECORDED: [&str; 5] = [
    r#"(InvoiceQuery { client: None, status: None, overdue_only: false, sort: SortSpec { group: None, key: IssueOn, direction: Desc }, search: None, date: None }, PageRequest { limit: None, cursor: None })"#,
    r#"(InvoiceQuery { client: None, status: None, overdue_only: false, sort: SortSpec { group: None, key: Total, direction: Asc }, search: None, date: None }, PageRequest { limit: None, cursor: None })"#,
    r#"(InvoiceQuery { client: None, status: Some(Issued), overdue_only: false, sort: SortSpec { group: None, key: Total, direction: Asc }, search: None, date: None }, PageRequest { limit: None, cursor: None })"#,
    r#"(InvoiceQuery { client: None, status: None, overdue_only: true, sort: SortSpec { group: None, key: DueOn, direction: Asc }, search: None, date: None }, PageRequest { limit: None, cursor: None })"#,
    r#"(InvoiceQuery { client: None, status: None, overdue_only: true, sort: SortSpec { group: None, key: DueOn, direction: Asc }, search: None, date: None }, PageRequest { limit: None, cursor: Some(Cursor("p2")) })"#,
];

fn stored_view() -> SavedView {
    let names = [
        "number",
        "client",
        "issue_on",
        "due_on",
        "total",
        "outstanding",
        "status",
    ];
    let columns = (0u16..)
        .zip(names)
        .map(|(order, name)| ColumnState {
            id: ColumnId::new(name).expect("a column"),
            width: 100 + order,
            visible: name != "client",
            order,
        })
        .collect();
    SavedView {
        id: ViewId(id(1)),
        revision: 1,
        module: ModuleId::new("invoices").expect("a module"),
        kind: ViewKind::View,
        name: "Stored".to_owned(),
        definition: ViewDefinition {
            v: ViewDefinition::VERSION,
            filter:
                r#"{"client":null,"date":null,"overdue_only":true,"search":null,"status":null}"#
                    .to_owned(),
            sort: Some(r#"{"direction":"asc","group":null,"key":"due_on"}"#.to_owned()),
            columns,
            group_by: None,
            widgets: Vec::new(),
        },
        dropped_columns: Vec::new(),
    }
}

#[test]
fn fr_ux_02_invoices_bulk_export_names_the_selected_ids() {
    let mut desk = loaded(150, 3);
    desk.sync();
    select(&mut desk, 3);
    desk.press_named("Export");
    desk.press_named("Export selected rows");
    let asked = desk.model.export_asked.take().expect("an export request");
    assert_eq!(asked, ExportAsk::Records(vec![id(1), id(2), id(3)]));
}

#[test]
fn fr_ux_02_invoices_bulk_all_matches_carries_the_query_and_no_ids() {
    let mut desk = loaded(150, 3);
    desk.sync();
    select(&mut desk, 3);
    desk.press_named("Export");
    desk.press_named("Export all matches");
    let token = desk.model.grid.export_all_matches();
    let asked = desk.model.export_asked.take().expect("an export request");
    let ExportAsk::AllMatches { query, scope } = asked else {
        panic!("all matches carries the query, not ids: {asked:?}");
    };
    assert_eq!(scope, token);
    assert_eq!(&query, desk.model.grid.query());
}

#[test]
fn fr_ux_02_invoices_bulk_footer_states_the_backend_total_never_the_loaded_count() {
    let mut desk = loaded(150, 3);
    let frame = desk.sync();
    assert!(frame.shows("3 of 150 rows loaded"), "{:?}", frame.texts);

    let mut without = Desk::new(Language::En);
    without.backend.queue(
        "list_invoices",
        Ok(Page {
            rows: vec![invoice(1), invoice(2), invoice(3)],
            next: None,
            total: None,
        }),
    );
    let frame = without.sync();
    assert!(frame.shows("3 rows loaded"), "{:?}", frame.texts);
    assert!(!frame.texts.iter().any(|text| text.contains(" of ")));
}

#[test]
fn fr_ux_02_invoices_bulk_sorting_by_total_descending_asks_the_typed_sort() {
    let mut desk = loaded(150, 3);
    desk.sync();
    for _ in 0..2 {
        let rows = (1..=3).map(invoice).collect();
        desk.backend.queue("list_invoices", page(rows));
        desk.press_named("Total");
    }
    let sort = desk.model.grid.query().sort();
    assert_eq!(
        (sort.key, sort.direction),
        (InvoiceSortKey::Total, Direction::Desc)
    );
    let asked = desk.backend.calls().pop().expect("a call").arguments;
    assert!(asked.contains("key: Total"), "{asked}");
    assert!(asked.contains("direction: Desc"), "{asked}");
}

#[test]
fn fr_ux_02_invoices_bulk_settle_is_offered_for_issued_open_invoices_only() {
    let mut desk = loaded(150, 3);
    desk.sync();
    select(&mut desk, 2);
    desk.press_named("Record payments");
    let asked = desk.model.bulk_asked.take().expect("a bulk request");
    assert_eq!(
        asked,
        BulkAsk::Settle(vec![InvoiceId(id(1)), InvoiceId(id(2))])
    );

    let mut desk = Desk::new(Language::En);
    let draft = InvoiceRow {
        status: DocumentStatus::Draft,
        settlement: None,
        ..invoice(1)
    };
    desk.backend.queue(
        "list_invoices",
        Ok(Page {
            rows: vec![draft],
            next: None,
            total: Some(1),
        }),
    );
    desk.sync();
    select(&mut desk, 1);
    let frame = desk.sync();
    assert!(
        frame.shows("Only issued invoices with an amount outstanding can be settled in a batch.")
    );
}

fn asked(desk: &Desk) -> String {
    desk.backend.calls().pop().expect("a call").arguments
}

fn type_range(desk: &mut Desk, from: &str, to: &str) {
    let typed = Some((from.to_owned(), to.to_owned()));
    let mut cx = Context::new(
        Language::En,
        &mut desk.screen.tags,
        &mut desk.screen.commands,
    );
    desk.model.grid_act(GridAction::DateRange(typed), &mut cx);
}

#[test]
fn fr_ux_02_invoices_search_and_dates_are_asked_of_the_backend() {
    let mut desk = loaded(150, 3);
    desk.sync();
    desk.model.search_text = "  Aster  ".to_owned();
    desk.backend.queue("list_invoices", page(vec![invoice(1)]));
    desk.press_named("Search");
    assert!(asked(&desk).contains("Aster"), "{}", asked(&desk));

    desk.backend.queue("list_invoices", page(vec![invoice(1)]));
    type_range(&mut desk, "01/03/2026", "31/03/2026");
    desk.sync();
    let expected = DateRange {
        field: InvoiceDateField::IssueOn,
        from: Some(day("2026-03-01")),
        to: Some(day("2026-03-31")),
    };
    assert_eq!(desk.model.grid.query().date, Some(expected));
    assert!(asked(&desk).contains("IssueOn"), "{}", asked(&desk));
}

#[test]
fn fr_ux_02_invoices_a_reversed_or_unreadable_range_is_said_and_asks_nothing() {
    let mut desk = loaded(150, 3);
    desk.sync();
    let before = desk.backend.calls().len();
    for (from, to, said) in [
        ("31/03/2026", "01/03/2026", "invoices.date.reversed"),
        ("2026-03-01", "", "invoices.date.invalid"),
    ] {
        type_range(&mut desk, from, to);
        let frame = desk.sync();
        assert_eq!(desk.model.refused, Some(said));
        assert!(desk.model.grid.query().date.is_none());
        assert_eq!(desk.backend.calls().len(), before);
        assert!(desk.shows(&frame, said), "{:?}", frame.texts);
    }
}

#[test]
fn hooks_ctrl_n_is_offered_by_the_list_and_the_draft_only() {
    let mut desk = loaded(150, 3);
    desk.sync();
    assert!(desk.model.can_start_new());
    desk.press_named("New invoice");
    assert!(desk.model.can_start_new(), "the draft makes way");
    assert_eq!(desk.model.local_search(), None);

    let mut desk = loaded(150, 3);
    desk.sync();
    desk.open("2026-0001");
    assert!(!desk.model.can_start_new(), "a record offers no New");
    assert_eq!(desk.model.local_search(), None);
}

#[test]
fn hooks_escape_clears_the_search_once_and_keeps_the_filters() {
    let mut desk = loaded(150, 3);
    desk.sync();
    assert!(desk.model.local_search().is_some());
    assert!(!desk.model.escape(), "nothing to clear");

    desk.press_named("Issued");
    desk.model.search_text = "Aster".to_owned();
    desk.backend.queue("list_invoices", page(vec![invoice(1)]));
    desk.press_named("Search");
    assert!(desk.model.grid.query().search.is_some());
    assert!(desk.model.escape());
    assert_eq!(desk.model.search_text, "");
    desk.sync();
    assert!(asked(&desk).contains("search: None"), "{}", asked(&desk));
    assert!(asked(&desk).contains("Some(Issued)"), "{}", asked(&desk));
    assert!(!desk.model.escape());
}

#[test]
fn hooks_ctrl_n_is_refused_while_the_draft_is_saving() {
    let mut desk = Desk::new(Language::En);
    desk.sync();
    let cx = Context::new(
        Language::En,
        &mut desk.screen.tags,
        &mut desk.screen.commands,
    );
    desk.model.receive(Handoff::New);
    let editor = desk.model.editor.as_mut().expect("a new draft");
    editor.pending = Some(cx.tags.next("invoices_write"));
    assert!(!desk.model.can_start_new());
}

fn window(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Wide);
    window.world.backed = true;
    window.world.finance.complete();
    window.show(Route::Invoices);
    window
}

#[test]
fn ctrl_n_opens_the_draft_of_the_new_button() {
    let mut by_button = window(Language::En);
    by_button.press("invoices.new");
    let mut by_key = window(Language::En);
    by_key.key(egui::Key::N, egui::Modifiers::COMMAND);
    assert_eq!(by_key.texts(), by_button.texts());
}

#[test]
fn ctrl_n_over_a_dirty_draft_asks_first_and_keep_editing_changes_nothing() {
    let mut window = window(Language::En);
    window.press("invoices.new");
    let notes = window.tr("invoices.field.notes");
    window.enter(&notes, "Kept");
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    assert!(window.texts().contains(&window.tr("shell.unsaved.title")));
    assert_eq!(window.focused(), window.tr("shell.unsaved.keep"));
    window.key(egui::Key::Space, egui::Modifiers::NONE);
    assert!(!window.texts().contains(&window.tr("shell.unsaved.title")));
    assert!(window.texts().iter().any(|text| text == "Kept"));
}

#[test]
fn ctrl_f_focuses_the_search_and_esc_clears_it_once() {
    let mut window = window(Language::En);
    window.key(egui::Key::F, egui::Modifiers::COMMAND);
    assert_eq!(window.focused(), window.tr("invoices.search.label"));
    window.frame(vec![egui::Event::Text("Aster".to_owned())], false);
    window.settle();
    assert_eq!(window.app.shell.features.invoices.search_text, "Aster");
    window.key(egui::Key::Escape, egui::Modifiers::NONE);
    assert_eq!(window.app.shell.features.invoices.search_text, "");
    assert_eq!(window.app.shell.routes.current(), Route::Invoices);
}

/// Rests the pointer on the control called `name` until its tooltip is drawn.
fn hover(window: &mut Window, name: &str) {
    let tree = window.tree();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, node)| {
            node.supports_action(egui::accesskit::Action::Focus) && window.name_of(node) == name
        })
        .and_then(|(_, node)| node.bounds())
        .expect("the control is drawn");
    let at = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    window.frame(vec![egui::Event::PointerMoved(at)], false);
    for _ in 0..90 {
        window.frame(Vec::new(), false);
    }
}

#[test]
fn the_new_button_and_the_search_say_their_shortcut() {
    for language in LANGUAGES {
        for (context, shortcut, keys_text) in [
            ("invoices.new", Shortcut::New, "(Ctrl+N)"),
            ("invoices.search.label", Shortcut::LocalSearch, "(Ctrl+F)"),
        ] {
            let mut window = window(language);
            let hint = keys::hint(shortcut, window.app.texts());
            assert!(hint.ends_with(keys_text), "{hint}");
            let name = window.tr(context);
            hover(&mut window, &name);
            assert!(window.texts().contains(&hint), "{language:?} {context}");
        }
    }
}

#[test]
fn the_invoices_list_fits_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in LANGUAGES {
            let found = run_scene(Route::Invoices, "invoices", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
