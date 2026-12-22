//! The Action proposals inbox on the query-free grid core (V100, FR-05 to
//! FR-07, FR-13, FR-14): selection by proposal id and opening the review.

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use super::Model;
use super::worker::{Reply, Request};
use crate::features::files::grid_harness::{Frame, Window};
use crate::i18n::catalog;
use crate::messages::Failure;
use crate::widgets::grid::view::row_id;
use crate::worker::{Command, RequestTag};

const SALT: &str = "proposals";

fn row_widget(n: u16) -> egui::Id {
    row_id(SALT, &id(n))
}

fn loaded_line(count: usize) -> String {
    let n = count.to_string();
    catalog(Language::En).tr_plural("grid.footer.loaded", count as u64, &[("n", &n)])
}

fn tr(context: &'static str) -> String {
    catalog(Language::En).tr(context).to_owned()
}

fn id(n: u16) -> ProposalId {
    let mut bytes = [0; 16];
    bytes[14..].copy_from_slice(&n.to_be_bytes());
    ProposalId(RecordId::from_bytes(bytes))
}

/// The creation time names the row.
fn at(n: u16) -> UtcTimestamp {
    UtcTimestamp::from_unix_millis(1_800_000_000_000 + i64::from(n) * 1000).expect("a time")
}

fn name(n: u16) -> String {
    at(n).to_rfc3339()
}

fn plan() -> Plan {
    Plan {
        operation: OperationId::FxRateAdd,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("plan-1".to_owned()),
    }
}

fn proposal(n: u16) -> ProposalView {
    ProposalView {
        id: id(n),
        revision: 3,
        kind: OperationId::FxRateAdd,
        state: ProposalState::Prepared,
        reason: None,
        source: ExternalInterface::Mcp,
        created_at: at(n),
        expires_at: at(n),
        reviewed_at: None,
        executed_at: None,
        targets: Vec::new(),
        preview: plan(),
        last_failure: None,
        result: None,
    }
}

fn page(numbers: &[u16], next: Option<Cursor>) -> Page<ProposalView> {
    Page {
        rows: numbers.iter().copied().map(proposal).collect(),
        next,
        total: None,
    }
}

fn requests(screen: &mut Window) -> Vec<(RequestTag, Request)> {
    let drained = screen.commands.drain(..);
    drained
        .filter_map(|command| match command {
            Command::Proposals(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

fn one(screen: &mut Window) -> (RequestTag, Request) {
    let mut queued = requests(screen);
    assert_eq!(queued.len(), 1, "exactly one request: {queued:?}");
    queued.remove(0)
}

fn asked() -> (Window, Model, RequestTag) {
    let mut screen = Window::wide();
    let mut model = Model::default();
    screen.settle(&mut model);
    let (tag, request) = one(&mut screen);
    assert!(matches!(request, Request::List { .. }), "{request:?}");
    (screen, model, tag)
}

fn ready(numbers: &[u16]) -> (Window, Model) {
    let (mut screen, mut model, tag) = asked();
    model.apply(tag, Ok(Reply::Proposals(page(numbers, None))));
    screen.settle(&mut model);
    (screen, model)
}

fn refresh(screen: &mut Window, model: &mut Model, numbers: &[u16]) -> Frame {
    model.reload();
    screen.settle(model);
    let (tag, _) = one(screen);
    model.apply(tag, Ok(Reply::Proposals(page(numbers, None))));
    screen.settle(model)
}

fn assert_review(screen: &mut Window, wanted: u16) {
    let (_, request) = one(screen);
    assert!(
        matches!(request, Request::Review(found) if found == id(wanted)),
        "{request:?}"
    );
}

#[test]
fn fr_05_07_the_core_grid_draws_and_a_click_selects_without_opening() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    let shown = screen.settle(&mut model);
    for context in [
        "proposals.column.action",
        "proposals.column.target",
        "proposals.column.origin",
        "proposals.column.created",
        "proposals.column.state",
    ] {
        let title = tr(context);
        assert!(
            shown.find(accesskit::Role::ColumnHeader, &title).is_some(),
            "{title}"
        );
        // The state filter above the grid is labelled like the State column.
        let labelled = context == "proposals.column.state";
        assert!(
            labelled || shown.find(accesskit::Role::Label, &title).is_none(),
            "legacy {title}"
        );
    }
    assert!(shown.shows(&loaded_line(3)));
    let rect = screen.rect(&mut model, row_widget(1)).expect("a row");
    assert_eq!(rect.height(), 36.0);

    let shown = screen.click(&mut model, row_widget(2), 1);

    assert_eq!(model.selected(), Some(id(2)));
    assert_eq!(
        shown.row(&name(2)).expect("a row").is_selected(),
        Some(true)
    );
    assert!(
        requests(&mut screen).is_empty(),
        "a single click opens nothing"
    );
    assert!(!shown.shows(&tr("proposals.review.title")));
}

#[test]
fn fr_06_selection_follows_the_proposal_and_is_dropped_with_it() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    screen.click(&mut model, row_widget(2), 1);

    refresh(&mut screen, &mut model, &[3, 1, 2]);
    assert_eq!(model.selected(), Some(id(2)));
    assert_eq!(model.cursor(), Some(id(2)));

    refresh(&mut screen, &mut model, &[3, 1]);
    assert_eq!(model.selected(), None, "no neighbour is selected");
    assert_eq!(model.cursor(), None);
}

#[test]
fn fr_07_09_keyboard_and_double_click_open_the_review() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    screen.tab_to_grid(&mut model);
    for (pressed, expected) in [
        (egui::Key::ArrowDown, 1),
        (egui::Key::End, 3),
        (egui::Key::Home, 1),
        (egui::Key::ArrowDown, 2),
    ] {
        screen.key(&mut model, pressed);
        assert_eq!(model.cursor(), Some(id(expected)), "{pressed:?}");
    }
    let shown = screen.key(&mut model, egui::Key::Tab);
    assert!(!shown.grid_focused(), "one press leaves the grid");
    screen.tab_to_grid(&mut model);
    let shown = screen.key(&mut model, egui::Key::Enter);
    assert!(shown.shows(&tr("proposals.review.title")));
    assert_review(&mut screen, 2);

    let (mut screen, mut model) = ready(&[1, 2, 3]);
    screen.click(&mut model, row_widget(3), 2);
    assert_review(&mut screen, 3);
}

#[test]
fn fr_13_back_restores_selection_filter_and_scroll() {
    let numbers: Vec<u16> = (1..=100).collect();
    let (mut screen, mut model) = ready(&numbers);
    model.filter = Some(ProposalState::Prepared);
    refresh(&mut screen, &mut model, &numbers);
    screen.tab_to_grid(&mut model);
    for _ in 0..40 {
        screen.key(&mut model, egui::Key::ArrowDown);
    }
    let before = screen.rect(&mut model, row_widget(40)).expect("in view");
    screen.key(&mut model, egui::Key::Enter);
    requests(&mut screen);

    screen.press(&mut model, &tr("proposals.review.back"));
    let (tag, _) = one(&mut screen);
    model.apply(tag, Ok(Reply::Proposals(page(&numbers, None))));
    let after = screen
        .rect(&mut model, row_widget(40))
        .expect("still in view");
    assert_eq!(model.selected(), Some(id(40)));
    assert_eq!(model.filter, Some(ProposalState::Prepared));
    assert_eq!(after.top(), before.top(), "the offset is kept");

    screen.click(&mut model, row_widget(40), 2);
    requests(&mut screen);
    screen.press(&mut model, &tr("proposals.review.back"));
    let (tag, _) = one(&mut screen);
    let without: Vec<u16> = numbers.into_iter().filter(|n| *n != 40).collect();
    model.apply(tag, Ok(Reply::Proposals(page(&without, None))));
    let shown = screen.settle(&mut model);
    assert_eq!(model.selected(), None);
    assert_eq!(model.filter, Some(ProposalState::Prepared));
    assert!(shown.row(&name(41)).is_some(), "the scroll stays");
    assert!(shown.row(&name(1)).is_none());
}

#[test]
fn fr_14_states_outside_the_rows() {
    let (mut screen, mut model, tag) = asked();
    let loading = tr("shell.state.loading");
    let shown = screen.settle(&mut model);
    assert_eq!(
        shown
            .painted
            .iter()
            .filter(|text| **text == loading)
            .count(),
        1
    );

    model.apply(tag, Err(Failure::BackendUnavailable));
    let shown = screen.settle(&mut model);
    assert!(!shown.shows(&tr("shell.state.no_data")));
    screen.press(&mut model, &tr("shell.state.retry"));
    let (tag, _) = one(&mut screen);
    model.apply(tag, Ok(Reply::Proposals(page(&[], None))));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&tr("shell.state.no_data")));
    assert!(!shown.has_grid());
    assert!(!shown.shows(&loaded_line(0)));

    model.filter = Some(ProposalState::Expired);
    model.reload();
    screen.settle(&mut model);
    let (tag, _) = one(&mut screen);
    model.apply(tag, Ok(Reply::Proposals(page(&[], None))));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&tr("shell.state.no_matches")));
    screen.press(&mut model, &tr("invoices.filter.clear"));
    let (_, request) = one(&mut screen);
    assert!(
        matches!(request, Request::List { state: None, .. }),
        "{request:?}"
    );
}

#[test]
fn fr_14_a_failed_later_page_keeps_rows_selection_and_cursor() {
    let (mut screen, mut model, tag) = asked();
    let next = Some(Cursor("more".to_owned()));
    model.apply(tag, Ok(Reply::Proposals(page(&[1, 2], next))));
    screen.click(&mut model, row_widget(2), 1);
    screen.press(&mut model, &tr("grid.footer.more"));
    let (tag, _) = one(&mut screen);
    model.apply(tag, Err(Failure::BackendUnavailable));
    let shown = screen.settle(&mut model);

    assert_eq!(model.selected(), Some(id(2)));
    assert_eq!(model.cursor(), Some(id(2)));
    let message = Failure::BackendUnavailable.message(catalog(Language::En));
    assert!(shown.shows(message), "the danger line");
    assert!(shown.row(&name(1)).is_some(), "the rows stay");
    screen.press(&mut model, &tr("shell.state.retry"));
    let (_, request) = one(&mut screen);
    assert!(
        matches!(
            request,
            Request::List {
                cursor: Some(_),
                ..
            }
        ),
        "{request:?}"
    );
}

#[test]
fn fr_11_54_the_header_offers_no_sort_and_the_inbox_no_record_button() {
    let (mut screen, mut model) = ready(&[1, 2]);
    let shown = screen.settle(&mut model);
    let sorting = |name: &&str| name.to_lowercase().contains("sort");
    assert_eq!(shown.names().find(sorting), None);
    for context in [
        "proposals.action.approve",
        "proposals.action.reject",
        "proposals.action.execute",
    ] {
        assert!(
            shown.find(accesskit::Role::Button, &tr(context)).is_none(),
            "{context}"
        );
    }
}
