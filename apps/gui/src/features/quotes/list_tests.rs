//! The quotes list on the canon grid: selection by id, keyboard, states, Back
//! and the route hooks.

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use super::super::model::Model;
use super::super::worker::{Listed, Reply, Request};
use super::{Desk, amount_text, coded, eur, id, received, record, window};
use crate::acceptance_tests::Window;
use crate::features::Feature;
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::handoff::Handoff;
use crate::layout_tests::harness::{Size, run_scene};
use crate::messages::Failure;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::grid::FooterCount;
use crate::worker::{Command, RequestTag};

fn quote_id(n: u8) -> QuoteId {
    QuoteId(id(n))
}

fn listed(n: u8) -> Listed {
    Listed {
        row: QuoteRow {
            id: quote_id(n),
            code: format!("QT-{n}"),
            title: "Manual".to_owned(),
            client: ClientId(id(1)),
            status: coded(QuoteStatus::Received, "received"),
            total: eur("170.00"),
            revision: 1,
        },
        client: "Aster".to_owned(),
    }
}

fn page(rows: &[u8], next: bool) -> std::result::Result<Reply, Failure> {
    Ok(Reply::Page(Page {
        rows: rows.iter().map(|&n| listed(n)).collect(),
        next: next.then(|| Cursor("next".to_owned())),
        total: None,
    }))
}

/// The list alone, with every reply given by the test.
struct Rig {
    screen: Screen,
    model: Model,
    queries: Vec<QuoteQuery>,
}

impl Rig {
    fn new(language: Language, width: f32, height: f32) -> Self {
        Self {
            screen: Screen::windowed(language, width, height),
            model: Model::default(),
            queries: Vec::new(),
        }
    }

    fn loaded(rows: &[u8]) -> Self {
        let mut rig = Self::new(Language::En, 1440.0, 900.0);
        rig.reply(page(rows, false));
        rig
    }

    fn frame(&mut self) -> Frame {
        self.screen.settle(&mut self.model)
    }

    /// The tag of the list request on its way.
    fn asked(&mut self) -> RequestTag {
        self.frame();
        let commands = std::mem::take(&mut self.screen.commands);
        let mut asked = commands.into_iter().filter_map(|command| match command {
            Command::Quotes(tag, Request::List { query, .. }) => Some((tag, query)),
            _ => None,
        });
        let (tag, query) = asked.next_back().expect("a list request");
        self.queries.push(query);
        tag
    }

    fn reply(&mut self, result: std::result::Result<Reply, Failure>) -> Frame {
        let tag = self.asked();
        self.model.apply(tag, result);
        self.frame()
    }

    /// A refresh that answers with these rows.
    fn refresh(&mut self, rows: &[u8]) -> Frame {
        self.model.invalidate();
        self.reply(page(rows, false))
    }

    fn tr(&self, context: &'static str) -> String {
        self.screen.tr(context)
    }

    fn click_at(&mut self, at: egui::Pos2) -> Frame {
        for pressed in [true, false] {
            let button = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            let events = vec![egui::Event::PointerMoved(at), button];
            self.screen.frame(&mut self.model, events);
        }
        self.frame()
    }

    fn click_row(&mut self, code: &str) -> Frame {
        let at = row(&self.frame(), code).center();
        self.click_at(at)
    }

    fn click_button(&mut self, context: &'static str) -> Frame {
        let name = self.tr(context);
        let at = self.frame().button(&name).expect("a button").center();
        self.click_at(at)
    }

    fn key(&mut self, key: egui::Key) -> Frame {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        self.screen.frame(&mut self.model, vec![event]);
        self.frame()
    }

    fn selection(&self) -> Vec<QuoteId> {
        self.model.grid.selection().ids().copied().collect()
    }

    fn cursor(&self) -> Option<QuoteId> {
        self.model.grid.cursor().copied()
    }

    /// Reaches the grid by Tab, which puts the cursor on the first row. A click
    /// does not leave it focused inside the page's scroll area (see the task
    /// report), so the keyboard tests come in this way.
    fn tab_into_grid(&mut self) {
        self.model.grid.set_cursor(None);
        for _ in 0..40 {
            self.key(egui::Key::Tab);
            self.key(egui::Key::Home);
            if self.cursor().is_some() {
                return;
            }
        }
        panic!("Tab never reaches the grid");
    }

    /// Lets an animated scroll come to rest.
    fn rest(&mut self) {
        for _ in 0..30 {
            self.frame();
        }
    }

    /// Opens what the list asked for.
    fn answer_record(&mut self) -> Frame {
        self.frame();
        let commands = std::mem::take(&mut self.screen.commands);
        for command in commands {
            if let Command::Quotes(tag, Request::Record(_)) = command {
                let reply = Reply::Record(Box::new(record(received())));
                self.model.apply(tag, Ok(reply));
            }
        }
        self.frame()
    }
}

/// The code cell of a grid row, the point a test clicks. (The row nodes of the
/// grid carry no bounds, so the cell stands for the row.)
pub(super) fn row(frame: &Frame, code: &str) -> egui::Rect {
    let found = frame
        .places
        .iter()
        .find(|(name, role, _)| *role == accesskit::Role::Label && name == code);
    found
        .unwrap_or_else(|| panic!("no row {code}: {:?}", frame.texts))
        .2
}

/// How many grid rows are drawn: a row is named by all of its cells.
fn rows_of(frame: &Frame) -> usize {
    let mut names: Vec<_> = frame
        .texts
        .iter()
        .filter(|name| name.starts_with("QT-") && name.contains(", "))
        .collect();
    names.dedup();
    names.len()
}

fn has_grid(frame: &Frame) -> bool {
    let nodes = frame.places.iter();
    nodes
        .into_iter()
        .any(|(_, role, _)| *role == accesskit::Role::Grid)
}

fn count(frame: &Frame, text: &str) -> usize {
    frame
        .painted
        .iter()
        .filter(|shown| shown.as_str() == text)
        .count()
}

fn footer_text(language: Language, loaded: u64) -> String {
    let n = loaded.to_string();
    crate::i18n::catalog(language).tr_plural("grid.footer.loaded", loaded, &[("n", &n)])
}

#[test]
fn the_list_is_the_canon_grid_and_a_click_selects_one_record() {
    let mut rig = Rig::loaded(&[1, 2]);
    let frame = rig.frame();
    assert!(has_grid(&frame));
    assert_eq!(rows_of(&frame), 2);
    let pitch = row(&frame, "QT-2").center().y - row(&frame, "QT-1").center().y;
    assert_eq!(pitch, 36.0, "one-line rows");
    assert!(
        frame.shows(&footer_text(Language::En, 2)),
        "{:?}",
        frame.texts
    );
    assert_eq!(rig.model.grid.footer(), Some(FooterCount::Loaded(2)));
    assert!(frame.painted.contains(&amount_text("170.00", Language::En)));
    rig.click_row("QT-2");
    assert_eq!(rig.selection(), [quote_id(2)]);
    assert_eq!(rig.model.shown, None, "a single click does not open");
}

#[test]
fn a_refresh_keeps_the_selected_record_and_never_picks_a_neighbour() {
    let mut rig = Rig::loaded(&[1, 2]);
    rig.click_row("QT-2");
    rig.refresh(&[2, 1]);
    assert_eq!(rig.selection(), [quote_id(2)]);
    assert_eq!(rig.cursor(), Some(quote_id(2)));
    rig.refresh(&[1, 3]);
    assert_eq!(rig.selection(), []);
    assert_eq!(rig.cursor(), None);
    rig.click_button("quotes.open");
    assert_eq!(
        rig.model.shown, None,
        "Open is disabled without a selection"
    );
}

#[test]
fn the_keyboard_moves_the_cursor_and_tab_leaves_the_grid_at_once() {
    let mut rig = Rig::loaded(&[1, 2, 3]);
    rig.tab_into_grid();
    rig.key(egui::Key::ArrowDown);
    assert_eq!(rig.cursor(), Some(quote_id(2)));
    rig.key(egui::Key::End);
    assert_eq!(rig.cursor(), Some(quote_id(3)));
    rig.key(egui::Key::Home);
    assert_eq!(rig.cursor(), Some(quote_id(1)));
    rig.key(egui::Key::Tab);
    rig.key(egui::Key::ArrowDown);
    assert_eq!(rig.cursor(), Some(quote_id(1)), "one Tab left the grid");
}

#[test]
fn enter_and_a_double_click_open_the_quote() {
    let mut rig = Rig::loaded(&[1, 2]);
    rig.tab_into_grid();
    rig.key(egui::Key::ArrowDown);
    rig.key(egui::Key::Enter);
    assert_eq!(rig.model.shown, Some(quote_id(2)));

    let mut rig = Rig::loaded(&[1, 2]);
    let at = row(&rig.frame(), "QT-2").center();
    rig.click_at(at);
    rig.click_at(at);
    assert_eq!(rig.model.shown, Some(quote_id(2)));
}

#[test]
fn loading_empty_and_no_match_are_distinct_states_without_a_grid() {
    let mut rig = Rig::new(Language::En, 1440.0, 900.0);
    let loading = rig.frame();
    let (wait, none) = (rig.tr("shell.state.loading"), rig.tr("shell.state.no_data"));
    let unmatched = rig.tr("shell.state.no_matches");
    assert_eq!(count(&loading, &wait), 1, "{:?}", loading.painted);
    assert!(!loading.shows(&none));

    let empty = rig.reply(page(&[], false));
    assert!(empty.shows(&none) && !empty.shows(&unmatched));
    assert!(!has_grid(&empty));
    assert!(!empty.shows(&footer_text(Language::En, 0)));

    rig.click_button("quotes.new");
    rig.model.close_editor();
    let accepted = rig.tr("quotes.status.accepted");
    rig.screen.press(&mut rig.model, &accepted);
    let filtered = rig.reply(page(&[], false));
    assert!(filtered.shows(&unmatched) && !filtered.shows(&none));
    assert!(!has_grid(&filtered));
    rig.click_button("invoices.filter.clear");
    assert_eq!(rig.model.filter.status, None);
    rig.asked();
    assert_eq!(rig.queries.last(), Some(&QuoteQuery::default()));
}

#[test]
fn a_failed_first_page_is_an_error_with_retry_and_never_empty() {
    let mut rig = Rig::new(Language::En, 1440.0, 900.0);
    let failed = rig.reply(Err(Failure::from(BackendError::Storage)));
    let texts = crate::i18n::catalog(Language::En);
    assert!(failed.shows(Failure::from(BackendError::Storage).message(texts)));
    assert!(!failed.shows(&rig.tr("shell.state.no_data")));
    rig.click_button("shell.state.retry");
    assert!(rig.reply(page(&[1], false)).shows("QT-1"));
}

#[test]
fn a_failed_later_page_keeps_rows_selection_and_cursor() {
    let mut rig = Rig::new(Language::En, 1440.0, 900.0);
    rig.reply(page(&[1, 2], true));
    rig.click_row("QT-2");
    rig.click_button("grid.footer.more");
    let failed = rig.reply(Err(Failure::from(BackendError::Busy)));
    let texts = crate::i18n::catalog(Language::En);
    let message = Failure::from(BackendError::Busy).message(texts);
    let said = failed
        .places
        .iter()
        .find(|(name, _, _)| name.contains(message));
    assert!(said.expect("the danger line").2.bottom() <= row(&failed, "QT-1").top());
    assert_eq!(rows_of(&failed), 2);
    assert_eq!(rig.selection(), [quote_id(2)]);
    assert_eq!(rig.cursor(), Some(quote_id(2)));
    rig.click_button("shell.state.retry");
    rig.reply(page(&[3], false));
    assert_eq!(rows_of(&rig.frame()), 3);
    assert_eq!(rig.selection(), [quote_id(2)]);
}

#[test]
fn back_restores_selection_filter_and_scroll() {
    let rows: Vec<u8> = (1..=60).collect();
    let mut rig = Rig::new(Language::En, 900.0, 640.0);
    rig.model.filter.status = Some(QuoteStatus::Received);
    rig.reply(page(&rows, false));
    rig.tab_into_grid();
    rig.key(egui::Key::End);
    rig.rest();
    rig.key(egui::Key::Space);
    let before = row(&rig.frame(), "QT-60");
    rig.key(egui::Key::Enter);
    rig.answer_record();
    assert_eq!(rig.model.shown, Some(quote_id(60)));
    rig.click_button("quotes.back");
    rig.rest();
    let after = row(&rig.frame(), "QT-60");
    assert_eq!(after, before);
    assert_eq!(rig.selection(), [quote_id(60)]);
    assert_eq!(rig.model.filter.status, Some(QuoteStatus::Received));

    rig.tab_into_grid();
    rig.key(egui::Key::End);
    rig.key(egui::Key::Space);
    rig.key(egui::Key::Enter);
    rig.answer_record();
    rig.model.invalidate();
    rig.click_button("quotes.back");
    rig.reply(page(&rows[..59], false));
    assert_eq!(rig.selection(), []);
    assert_eq!(rig.cursor(), None);
    assert_eq!(rig.model.filter.status, Some(QuoteStatus::Received));
    let kept = rig.frame();
    assert!(
        row(&kept, "QT-59").bottom() <= 640.0,
        "the scroll offset stays"
    );
}

#[test]
fn a_header_offers_no_sort_and_sends_no_query() {
    let mut rig = Rig::loaded(&[1]);
    let title = rig.tr("quotes.column.code");
    let frame = rig.frame();
    let header = frame.places.iter().find(|(name, _, _)| *name == title);
    let at = header.expect("the header").2.center();
    rig.click_at(at);
    assert!(rig.screen.commands.is_empty());
}

#[test]
fn new_can_start_only_from_the_idle_list() {
    let mut rig = Rig::loaded(&[1]);
    assert!(rig.model.can_start_new());
    assert_eq!(rig.model.local_search(), None, "quotes have no text search");
    rig.model.receive(Handoff::New);
    assert!(rig.model.edit.open.is_some());
    assert!(!rig.model.can_start_new(), "an editor is open");

    let mut rig = Rig::loaded(&[1]);
    rig.click_row("QT-1");
    rig.click_button("quotes.open");
    rig.answer_record();
    assert!(!rig.model.can_start_new(), "a record, so also its review");
}

#[test]
fn the_new_button_tells_its_shortcut() {
    for language in [Language::It, Language::En] {
        let mut rig = Rig::new(language, 1440.0, 900.0);
        rig.reply(page(&[1], false));
        let at = rig
            .frame()
            .button(&rig.tr("quotes.new"))
            .expect("New")
            .center();
        rig.screen
            .frame(&mut rig.model, vec![egui::Event::PointerMoved(at)]);
        for _ in 0..90 {
            rig.screen.frame(&mut rig.model, Vec::new());
        }
        let hint = keys::hint(Shortcut::New, crate::i18n::catalog(language));
        assert!(hint.ends_with("(Ctrl+N)"), "{hint}");
        assert!(rig.frame().painted.contains(&hint), "{hint}");
    }
}

#[test]
fn ctrl_n_starts_a_quote_through_the_shell() {
    let mut window = Window::open(Language::It, 1.0, Size::Wide);
    window.show(Route::Quotes);
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    assert!(window.app.shell.features.quotes.edit.open.is_some());
}

#[test]
fn the_list_fits_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            // The record scenes wait for a harness that can open a grid row.
            for scene in ["quotes", "new quote", "quote item"] {
                let found = run_scene(Route::Quotes, scene, size, language);
                assert!(found.is_empty(), "{scene} {size:?} {language:?}: {found:?}");
            }
        }
    }
}

#[test]
fn ctrl_s_saves_the_quote_draft_as_save_does_unless_a_modal_is_open() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    let mut window = window::Window::new((900.0, 640.0), Language::En);
    window.shell_modal(true);
    window.settle(&mut desk.model);
    window.ctrl_s(&mut desk.model);
    assert!(!desk.model.is_saving(), "behind a modal dialog");
    window.shell_modal(false);
    window.ctrl_s(&mut desk.model);
    assert!(desk.model.is_saving(), "the save of the commit bar");
}

#[test]
fn the_module_consumes_no_key_of_its_own_and_keeps_no_row_index() {
    for source in [
        include_str!("view.rs"),
        include_str!("view_record.rs"),
        include_str!("view_form.rs"),
        include_str!("model.rs"),
    ] {
        assert!(!source.contains("consume_key"));
        assert!(!source.contains("selected: Option<usize>"));
        assert!(!source.contains("Select(usize)") && !source.contains("Open(usize)"));
        assert!(!source.contains("grid::show") && !source.contains("GridEvent"));
    }
}
