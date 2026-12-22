//! The Files browser on the query-free grid core (V27, FR-05 to FR-07, FR-13,
//! FR-14, FR-54): selection by entry id, the four states and the keyboard.

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use super::Model;
use super::worker::{Reply, Request};
use crate::features::files::grid_harness::{Frame, Window};
use crate::i18n::catalog;
use crate::messages::Failure;
use crate::widgets::grid::view::row_id;
use crate::widgets::status::Tone;
use crate::worker::{Command, RequestTag};

const SALT: &str = "files-grid";

fn row_widget(n: u16) -> egui::Id {
    row_id(SALT, &entry(n))
}

fn loaded_line(count: usize) -> String {
    let n = count.to_string();
    catalog(Language::En).tr_plural("grid.footer.loaded", count as u64, &[("n", &n)])
}

fn tr(context: &'static str) -> String {
    catalog(Language::En).tr(context).to_owned()
}

fn id(n: u16) -> RecordId {
    let mut bytes = [0; 16];
    bytes[14..].copy_from_slice(&n.to_be_bytes());
    RecordId::from_bytes(bytes)
}

fn entry(n: u16) -> FileEntryId {
    FileEntryId(id(n))
}

fn name(n: u16) -> String {
    format!("file-{n:03}.pdf")
}

fn row(n: u16) -> FileEntryRow {
    FileEntryRow {
        id: entry(n),
        record: RecordRef {
            kind: RecordKind::Job,
            id: id(900),
            code: Some("J-1042".to_owned()),
            number: None,
        },
        mode: FileMode::Managed,
        state: FileState::Present,
        ownership: FileOwnership::Managed,
        name: name(n),
        relative_path: Some(format!("Jobs/J-1042/{}", name(n))),
        revision: 3,
    }
}

fn page(numbers: &[u16], next: Option<Cursor>) -> Page<FileEntryRow> {
    Page {
        rows: numbers.iter().copied().map(row).collect(),
        next,
        total: None,
    }
}

fn requests(screen: &mut Window) -> Vec<(RequestTag, Request)> {
    let drained = screen.commands.drain(..);
    drained
        .filter_map(|command| match command {
            Command::Files(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

fn one(screen: &mut Window) -> (RequestTag, Request) {
    let mut queued = requests(screen);
    assert_eq!(queued.len(), 1, "exactly one request: {queued:?}");
    queued.remove(0)
}

/// A wide window with the root read and the first page asked for.
fn asked() -> (Window, Model, RequestTag) {
    let mut screen = Window::wide();
    let mut model = Model::default();
    screen.settle(&mut model);
    let (tag, _) = one(&mut screen);
    let settings = FolderSettingsView {
        root: Some(RootView {
            path_display: "/synthetic/root".to_owned(),
            available: true,
        }),
        create_on_record_creation: false,
    };
    model.apply(tag, Ok(Reply::Settings(settings)));
    screen.settle(&mut model);
    let (tag, request) = one(&mut screen);
    assert!(matches!(request, Request::List(_)), "{request:?}");
    (screen, model, tag)
}

fn ready(numbers: &[u16]) -> (Window, Model) {
    let (mut screen, mut model, tag) = asked();
    model.apply(tag, Ok(Reply::List(page(numbers, None))));
    screen.settle(&mut model);
    (screen, model)
}

/// Refreshes the list, answers it with these rows and drops any detail read.
fn refresh(screen: &mut Window, model: &mut Model, numbers: &[u16]) -> Frame {
    model.refresh_root();
    screen.settle(model);
    for (tag, request) in requests(screen) {
        match request {
            Request::Settings => {}
            Request::List(_) => model.apply(tag, Ok(Reply::List(page(numbers, None)))),
            _ => {}
        }
    }
    screen.settle(model)
}

fn marks(frame: &Frame) -> usize {
    let mark = Tone::Success.mark();
    frame.painted.iter().filter(|text| *text == mark).count()
}

#[test]
fn fr_05_07_the_core_grid_draws_and_a_click_selects_without_opening() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    let shown = screen.settle(&mut model);
    for context in [
        "files.col.name",
        "files.col.association",
        "files.col.storage",
        "files.col.location",
        "files.col.availability",
    ] {
        let title = tr(context);
        assert!(
            shown.find(accesskit::Role::ColumnHeader, &title).is_some(),
            "{title}"
        );
        assert!(
            shown.find(accesskit::Role::Label, &title).is_none(),
            "legacy {title}"
        );
    }
    assert!(shown.shows(&loaded_line(3)));
    let rect = screen.rect(&mut model, row_widget(1)).expect("a row");
    assert_eq!(rect.height(), 36.0);
    let before = marks(&shown);

    let shown = screen.click(&mut model, row_widget(2), 1);

    assert_eq!(model.browse.selected(), Some(entry(2)));
    assert_eq!(marks(&shown), before + 1, "the selected marker");
    assert_eq!(
        shown.row(&name(2)).expect("a row").is_selected(),
        Some(true)
    );
    let (_, request) = one(&mut screen);
    assert!(
        matches!(request, Request::Detail(found) if found == entry(2)),
        "a single click reads the detail and opens nothing: {request:?}"
    );
}

#[test]
fn fr_06_selection_follows_the_entry_and_is_dropped_with_it() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    screen.click(&mut model, row_widget(2), 1);
    requests(&mut screen);

    refresh(&mut screen, &mut model, &[3, 1, 2]);
    assert_eq!(model.browse.selected(), Some(entry(2)));
    assert_eq!(model.browse.cursor(), Some(entry(2)));
    requests(&mut screen);

    let shown = refresh(&mut screen, &mut model, &[3, 1]);
    assert_eq!(model.browse.selected(), None, "no neighbour is selected");
    assert_eq!(model.browse.cursor(), None);
    for context in ["files.action.open", "files.action.remove_reference"] {
        let button = shown.find(accesskit::Role::Button, &tr(context));
        assert!(button.expect("the button stays").is_disabled(), "{context}");
    }
}

#[test]
fn fr_07_09_keyboard_and_double_click_open_and_the_grid_is_one_tab_stop() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    screen.tab_to_grid(&mut model);
    for (pressed, expected) in [
        (egui::Key::ArrowDown, 1),
        (egui::Key::ArrowDown, 2),
        (egui::Key::End, 3),
        (egui::Key::Home, 1),
    ] {
        screen.key(&mut model, pressed);
        assert_eq!(model.browse.cursor(), Some(entry(expected)), "{pressed:?}");
    }
    assert!(requests(&mut screen).is_empty(), "moving selects nothing");
    screen.key(&mut model, egui::Key::Enter);
    let (tag, request) = one(&mut screen);
    assert!(matches!(request, Request::Open(found) if found == entry(1)));
    model.apply(tag, Ok(Reply::Opened(DesktopOutcome::Done)));

    let shown = screen.key(&mut model, egui::Key::Tab);
    assert!(!shown.grid_focused(), "one press leaves the grid");

    screen.click(&mut model, row_widget(3), 2);
    let opened = requests(&mut screen)
        .iter()
        .any(|(_, request)| matches!(request, Request::Open(found) if *found == entry(3)));
    assert!(opened, "a double click opens");
}

#[test]
fn fr_14_no_rows_has_no_header_and_a_filter_can_be_cleared() {
    let (mut screen, mut model) = ready(&[]);
    let shown = screen.settle(&mut model);
    let header = tr("files.col.name");
    assert!(shown.shows(&tr("shell.state.no_data")));
    assert!(shown.find(accesskit::Role::ColumnHeader, &header).is_none());
    assert!(!shown.shows(&loaded_line(0)));
    assert!(!shown.has_grid());

    screen.press(&mut model, &tr("files.filter.linked"));
    let (tag, _) = one(&mut screen);
    model.apply(tag, Ok(Reply::List(page(&[], None))));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&tr("shell.state.no_matches")));
    assert!(!shown.shows(&tr("shell.state.no_data")));

    screen.press(&mut model, &tr("invoices.filter.clear"));
    let (_, request) = one(&mut screen);
    let Request::List(query) = request else {
        panic!("not a list: {request:?}");
    };
    assert_eq!((query.mode, query.state, query.record), (None, None, None));
}

#[test]
fn fr_14_loading_and_a_failed_first_page_are_not_an_empty_list() {
    let (mut screen, mut model, tag) = asked();
    let shown = screen.settle(&mut model);
    let loading = tr("shell.state.loading");
    let count = shown
        .painted
        .iter()
        .filter(|text| **text == loading)
        .count();
    assert_eq!(count, 1, "one loading indicator");

    model.apply(tag, Err(Failure::BackendUnavailable));
    let shown = screen.settle(&mut model);
    assert!(!shown.shows(&tr("shell.state.no_data")));
    screen.press(&mut model, &tr("shell.state.retry"));
    assert!(matches!(one(&mut screen).1, Request::List(_)));
}

#[test]
fn fr_14_a_failed_later_page_keeps_rows_selection_and_cursor() {
    let (mut screen, mut model, tag) = asked();
    let next = Some(Cursor("more".to_owned()));
    model.apply(tag, Ok(Reply::List(page(&[1, 2], next))));
    screen.click(&mut model, row_widget(2), 1);
    requests(&mut screen);
    screen.press(&mut model, &tr("grid.footer.more"));
    let (tag, _) = one(&mut screen);
    model.apply(tag, Err(Failure::BackendUnavailable));
    let shown = screen.settle(&mut model);

    assert_eq!(model.browse.selected(), Some(entry(2)));
    assert_eq!(model.browse.cursor(), Some(entry(2)));
    let message = Failure::BackendUnavailable.message(catalog(Language::En));
    assert!(shown.shows(message), "the danger line");
    assert!(shown.row(&name(1)).is_some(), "the rows stay");

    requests(&mut screen);
    screen.press(&mut model, &tr("shell.state.retry"));
    let (_, request) = one(&mut screen);
    let Request::List(query) = request else {
        panic!("not a list: {request:?}");
    };
    assert!(query.page.cursor.is_some(), "the same page again");
}

#[test]
fn fr_13_leaving_and_returning_restores_selection_filter_and_scroll() {
    let numbers: Vec<u16> = (1..=100).collect();
    let (mut screen, mut model) = ready(&[]);
    screen.press(&mut model, &tr("files.filter.managed"));
    let (tag, _) = one(&mut screen);
    model.apply(tag, Ok(Reply::List(page(&numbers, None))));
    screen.tab_to_grid(&mut model);
    for _ in 0..40 {
        screen.key(&mut model, egui::Key::ArrowDown);
    }
    screen.key(&mut model, egui::Key::Space);
    let before = screen.rect(&mut model, row_widget(40)).expect("in view");
    assert_eq!(model.browse.selected(), Some(entry(40)));
    requests(&mut screen);

    screen.press(&mut model, &tr("files.tab.relocate"));
    screen.press(&mut model, &tr("files.tab.files"));
    requests(&mut screen);
    let after = screen
        .rect(&mut model, row_widget(40))
        .expect("still in view");
    assert_eq!(model.browse.selected(), Some(entry(40)));
    assert_eq!(model.browse.filter_mode(), Some(FileMode::Managed));
    assert_eq!(after.top(), before.top(), "the offset is kept");

    let without: Vec<u16> = numbers.into_iter().filter(|n| *n != 40).collect();
    let shown = refresh(&mut screen, &mut model, &without);
    assert_eq!(model.browse.selected(), None);
    assert_eq!(model.browse.filter_mode(), Some(FileMode::Managed));
    assert!(shown.row(&name(41)).is_some(), "the scroll stays");
    assert!(shown.row(&name(1)).is_none());
}

#[test]
fn fr_11_54_the_header_offers_no_sort() {
    let (mut screen, mut model) = ready(&[1, 2, 3]);
    let header = egui::Id::new((SALT, "header", "name"));
    screen.click(&mut model, header, 1);
    assert!(requests(&mut screen).is_empty(), "no sort query");
    let shown = screen.settle(&mut model);
    let sorting = |name: &&str| name.to_lowercase().contains("sort");
    assert_eq!(shown.names().find(sorting), None);
}
