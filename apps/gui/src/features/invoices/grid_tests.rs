//! The invoices list on the shared grid (V18, C38 to C42, C71, C73): bulk
//! requests by stable id, the scoped total of the footer and the typed sort.

use wl_backend_api::*;

use super::grid::{BulkAsk, ExportAsk};
use super::invoices_tests::{Desk, day, id, page, reference, row};
use crate::features::Context;
use crate::widgets::grid::model::GridQuery;
use crate::widgets::grid::view::GridAction;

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
