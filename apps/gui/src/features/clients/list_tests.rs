//! The clients list, the contacts and the history of a record on the grid
//! core: selection by id, keyboard, states, return from a record and the
//! route hooks.

use eframe::egui::{self, accesskit};
use wl_backend_api::{BackendError, ClientRow, ContactView, HistoryEntryView, Language, PartyKind};

use super::super::worker::{Reply, Request};
use super::{Rig, contact, follow_up, nodes, page};
use crate::acceptance_tests::Window;
use crate::features::{Feature, Handoff};
use crate::layout_tests::{Size, run_scene};
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::grid::view::row_id;
use crate::worker::RequestTag;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

struct Shown {
    label: String,
    selected: bool,
    rect: egui::Rect,
}

impl Rig {
    fn sized(size: Size) -> Self {
        let mut rig = Self::new();
        rig.size = size.dims();
        rig
    }

    fn settled(&mut self) -> egui::FullOutput {
        // Long enough for an animated scroll to arrive.
        for _ in 0..30 {
            self.frame(None);
        }
        self.frame(None)
    }

    fn rows(&mut self) -> Vec<Shown> {
        let output = self.settled();
        let found = nodes(&output);
        let mut rects = Vec::new();
        let mut note = |id: egui::Id| {
            if let Some(response) = self.ctx.read_response(id) {
                rects.push((accesskit::NodeId(id.value()), response.rect));
            }
        };
        for client in self.model.list.rows() {
            note(row_id("clients", &client.id));
        }
        if let Some(record) = &self.model.record {
            for contact in record.contacts.rows() {
                note(row_id("contacts", &contact.id));
            }
            for entry in record.history.rows() {
                note(row_id("history", &entry.id));
            }
        }
        found
            .into_iter()
            .filter(|(_, node)| node.role() == accesskit::Role::Row)
            .filter_map(|(id, node)| {
                let (_, rect) = rects.iter().find(|(row, _)| *row == id)?;
                Some(Shown {
                    label: node.label().unwrap_or_default().to_owned(),
                    selected: node.is_selected() == Some(true),
                    rect: *rect,
                })
            })
            .collect()
    }

    fn row(&mut self, name: &str) -> Shown {
        let rows = self.rows();
        let found = rows.into_iter().find(|row| row.label.contains(name));
        found.unwrap_or_else(|| panic!("no grid row holds {name}"))
    }

    fn selected(&mut self) -> Vec<String> {
        let rows = self.rows().into_iter();
        rows.filter(|row| row.selected)
            .map(|row| row.label)
            .collect()
    }

    fn click_at(&mut self, at: egui::Pos2) {
        for pressed in [true, false] {
            let events = vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: NONE,
                },
            ];
            self.frame_events(events, NONE);
        }
    }

    /// One click, far enough from the previous one not to make a double.
    fn click_row(&mut self, name: &str) {
        for _ in 0..30 {
            self.frame(None);
        }
        let at = self.row(name).rect.center();
        self.click_at(at);
    }

    fn disabled(&mut self, name: &str) -> bool {
        let output = self.settled();
        let found = nodes(&output)
            .into_iter()
            .find(|(_, node)| node.role() == accesskit::Role::Button && node.label() == Some(name));
        found.expect(name).1.is_disabled()
    }

    fn cursor(&mut self) -> Option<String> {
        super::grid_cursor(&self.settled()).map(|(_, label)| label)
    }

    fn focus_grid(&mut self, first: &str) {
        self.settled();
        for _ in 0..80 {
            if self.focus_is_grid() {
                return;
            }
            self.frame(Some(egui::Key::Tab));
        }
        panic!("Tab never reaches the grid of {first}");
    }

    fn focus_is_grid(&mut self) -> bool {
        let output = self.frame(None);
        let focus = output.platform_output.accesskit_update.as_ref();
        let focus = focus.map(|update| update.focus);
        nodes(&output)
            .into_iter()
            .any(|(id, node)| Some(id) == focus && node.role() == accesskit::Role::Grid)
    }
}

fn client_rows(rig: &Rig) -> Vec<ClientRow> {
    let listed = wl_backend_api::CrmBackend::list_clients(
        &rig.backend,
        &Default::default(),
        &Default::default(),
    );
    listed.expect("the list").rows
}

/// A rig whose list holds these clients; also the tag of that list read.
fn listed(size: Size, names: &[&str]) -> (Rig, RequestTag) {
    let mut rig = Rig::sized(size);
    for name in names {
        rig.client(name, PartyKind::Client);
    }
    rig.frame(None);
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::List(..)));
    let rows = client_rows(&rig);
    rig.model.apply(tag, Ok(Reply::Clients(page(rows))));
    (rig, tag)
}

/// Reads the list again and answers it with these rows.
fn refresh(rig: &mut Rig, rows: Vec<ClientRow>) {
    rig.model.invalidate();
    rig.frame(None);
    let (tag, _) = rig.one();
    rig.model.apply(tag, Ok(Reply::Clients(page(rows))));
}

/// A client record with two contacts and one entry, on the tall canvas of the
/// record tests so that every row can be pointed at.
fn recorded() -> (Rig, Vec<ContactView>, Vec<HistoryEntryView>) {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    let mut second = contact(view.id, "Bea");
    second.id = wl_backend_api::ContactId(super::id(8));
    let contacts = vec![contact(view.id, "Ada"), second];
    let history = vec![follow_up(view.id)];
    rig.open(&view, contacts.clone(), history.clone());
    (rig, contacts, history)
}

fn shows_footer(rig: &mut Rig, loaded: u64) -> bool {
    let texts = crate::i18n::catalog(rig.language);
    let n = loaded.to_string();
    let footer = texts.tr_plural("grid.footer.loaded", loaded, &[("n", &n)]);
    rig.shows(&footer)
}

#[test]
fn the_three_lists_draw_the_grid_and_a_click_selects_that_id_only() {
    let (mut rig, _) = listed(Size::Wide, &["Aster", "Birch"]);
    let rows = rig.rows();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| (row.rect.height() - 36.0).abs() < 0.5)
    );
    assert!(shows_footer(&mut rig, 2));
    rig.click_row("Birch");
    let selected = rig.selected();
    assert_eq!(selected.len(), 1);
    assert!(selected[0].contains("Birch"));
    assert!(rig.model.record.is_none(), "a single click does not open");

    let (mut rig, ..) = recorded();
    let rows = rig.rows();
    assert_eq!(rows.len(), 3, "two contacts and one history entry");
    assert!(
        rows.iter()
            .all(|row| (row.rect.height() - 36.0).abs() < 0.5)
    );
    assert!(shows_footer(&mut rig, 2) && shows_footer(&mut rig, 1));
    rig.click_row("Bea");
    assert_eq!(rig.selected().len(), 1);
    rig.click_row("Call back");
    assert_eq!(rig.selected().len(), 2, "one per list");
    assert!(rig.model.editor.is_none());
}

#[test]
fn a_refresh_keeps_the_selected_id_and_never_selects_a_neighbour() {
    let (mut rig, _) = listed(Size::Wide, &["Aster", "Birch"]);
    rig.click_row("Birch");
    let mut rows = client_rows(&rig);
    rows.reverse();
    refresh(&mut rig, rows.clone());
    let selected = rig.selected();
    assert_eq!(selected.len(), 1);
    assert!(selected[0].contains("Birch"));
    rows.retain(|row| row.name != "Birch");
    refresh(&mut rig, rows);
    assert!(rig.selected().is_empty());
    rig.focus_grid("Aster");
    assert_eq!(rig.cursor(), None);

    let (mut rig, contacts, history) = recorded();
    rig.click_row("Bea");
    rig.click_row("Call back");
    assert!(!rig.disabled("Edit contact"));
    rig.model.invalidate();
    rig.frame(None);
    for (tag, request) in rig.requests() {
        match request {
            Request::Client(id) => {
                let view = wl_backend_api::CrmBackend::client(&rig.backend, id);
                rig.model
                    .apply(tag, Ok(Reply::Client(Box::new(view.expect("the client")))));
            }
            Request::Contacts(..) => {
                rig.model
                    .apply(tag, Ok(Reply::Contacts(page(contacts[..1].to_vec()))));
            }
            Request::History(..) => {
                let mut other = history[0].clone();
                other.id = wl_backend_api::HistoryEntryId(super::id(12));
                rig.model.apply(tag, Ok(Reply::History(page(vec![other]))));
            }
            _ => panic!("an unexpected read"),
        }
    }
    assert!(rig.selected().is_empty());
    for button in ["Edit contact", "Archive contact", "Edit entry", "Mark done"] {
        assert!(rig.disabled(button), "{button}");
    }
}

#[test]
fn enter_and_a_double_click_open_or_edit_and_the_grid_is_one_tab_stop() {
    let (mut rig, _) = listed(Size::Wide, &["Aster", "Birch", "Cedar"]);
    let names: Vec<String> = client_rows(&rig).into_iter().map(|r| r.name).collect();
    rig.focus_grid("Aster");
    rig.frame(Some(egui::Key::ArrowDown));
    rig.frame(Some(egui::Key::ArrowDown));
    assert!(rig.cursor().expect("a cursor").contains(&names[1]));
    rig.frame(Some(egui::Key::End));
    assert!(rig.cursor().expect("a cursor").contains(&names[2]));
    rig.frame(Some(egui::Key::Home));
    assert!(rig.cursor().expect("a cursor").contains(&names[0]));
    rig.frame(Some(egui::Key::Tab));
    assert!(!rig.focus_is_grid(), "one press leaves the grid");
    rig.focus_grid("Aster");
    rig.frame(Some(egui::Key::Enter));
    assert!(rig.model.record.is_some());

    let (mut rig, _) = listed(Size::Wide, &["Aster", "Birch"]);
    let at = rig.row("Birch").rect.center();
    rig.click_at(at);
    rig.click_at(at);
    let open = rig.model.record.as_ref().map(|record| record.id);
    let wanted = client_rows(&rig)
        .into_iter()
        .find(|row| row.name == "Birch");
    assert_eq!(open, wanted.map(|row| row.id));

    for (row, target) in [("Bea", "contact"), ("Call back", "entry")] {
        let (mut rig, ..) = recorded();
        let at = rig.row(row).rect.center();
        rig.click_at(at);
        rig.click_at(at);
        assert!(
            rig.model.editor.is_some(),
            "double click edits the {target}"
        );
        let (mut rig, ..) = recorded();
        rig.press(
            if row == "Call back" {
                "02/03/2026"
            } else {
                row
            },
            egui::Key::Enter,
        );
        assert!(rig.model.editor.is_some(), "Enter edits the {target}");
    }
}

#[test]
fn empty_no_match_failure_and_loading_read_differently() {
    let texts = crate::i18n::catalog(Language::En);
    let mut rig = Rig::sized(Size::Wide);
    rig.frame(None);
    let (tag, _) = rig.one();
    assert!(rig.shows(texts.tr("shell.state.loading")));
    assert!(rig.rows().is_empty());
    rig.model.apply(tag, Ok(Reply::Clients(page(Vec::new()))));
    assert!(rig.shows(texts.tr("shell.state.no_data")));
    assert!(rig.rows().is_empty() && !rig.shows("rows loaded"));

    rig.model.filter.search = "zzz".to_owned();
    rig.act(super::Intent::Search);
    let (tag, _) = rig.one();
    rig.model.apply(tag, Ok(Reply::Clients(page(Vec::new()))));
    assert!(rig.shows(texts.tr("shell.state.no_matches")));
    rig.activate(texts.tr("invoices.filter.clear"));
    assert!(rig.model.filter.search.is_empty());
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::List(query, _) if query.search.is_none()));

    let failure = Failure::from(BackendError::Busy);
    rig.model.apply(tag, Err(failure));
    assert!(rig.shows(failure.message(texts)));
    assert!(!rig.shows(texts.tr("shell.state.no_data")));
    rig.activate(texts.tr("shell.state.retry"));
    let (tag, _) = rig.one();
    rig.client("Aster", PartyKind::Client);
    let mut first = page(client_rows(&rig));
    first.next = Some(wl_backend_api::Cursor("next".to_owned()));
    rig.model.apply(tag, Ok(Reply::Clients(first)));
    rig.click_row("Aster");
    rig.activate(texts.tr("grid.footer.more"));
    let (tag, _) = rig.one();
    rig.model.apply(tag, Err(failure));
    assert!(rig.shows(failure.message(texts)));
    let row = rig.row("Aster");
    assert!(row.selected);
    rig.focus_grid("Aster");
    assert!(rig.cursor().expect("the cursor stays").contains("Aster"));
}

#[test]
fn back_restores_selection_filter_and_scroll() {
    let names: Vec<String> = (0..40).map(|n| format!("Client {n:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut rig, _) = listed(Size::Min, &names);
    rig.model.filter.search = "Client".to_owned();
    rig.focus_grid("Client");
    rig.frame(Some(egui::Key::End));
    rig.frame(Some(egui::Key::Space));
    let selected = rig.selected();
    assert_eq!(selected.len(), 1);
    let before = rig.row(&selected[0]).rect;
    rig.frame(Some(egui::Key::Enter));
    assert!(rig.model.record.is_some());
    rig.pump();
    rig.activate("Back to the list");
    assert!(rig.model.record.is_none());
    assert_eq!(rig.model.filter.search, "Client");
    assert_eq!(rig.selected(), selected);
    assert!((rig.row(&selected[0]).rect.top() - before.top()).abs() < 1.0);

    rig.focus_grid("Client");
    rig.frame(Some(egui::Key::Enter));
    let mut rows = client_rows(&rig);
    rows.retain(|row| !selected[0].contains(&row.name));
    rig.model.list.invalidate();
    rig.pump();
    rig.activate("Back to the list");
    rig.frame(None);
    for (tag, request) in rig.requests() {
        assert!(matches!(request, Request::List(..)));
        rig.model.apply(tag, Ok(Reply::Clients(page(rows.clone()))));
    }
    refresh(&mut rig, rows);
    assert!(rig.selected().is_empty());
    assert_eq!(rig.model.filter.search, "Client");
    assert!(rig.model.failure.is_none());
}

#[test]
fn the_header_offers_no_sort() {
    let (mut rig, _) = listed(Size::Wide, &["Aster"]);
    let output = rig.settled();
    let header = crate::widgets::grid::view::header_id("clients", &column("name"));
    drop(output);
    let at = rig
        .ctx
        .read_response(header)
        .expect("the name header")
        .rect
        .center();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: NONE,
        };
        rig.frame_events(vec![egui::Event::PointerMoved(at), button], NONE);
    }
    let shown = rig.shown().join("\n").to_lowercase();
    assert!(
        !shown.contains("sort") && !shown.contains("ascending"),
        "{shown}"
    );
}

fn column(id: &str) -> wl_backend_api::ColumnId {
    wl_backend_api::ColumnId::new(id).expect("a column id")
}

fn window(language: Language, size: Size) -> Window {
    let mut window = Window::open(language, 1.0, size);
    window.world.backed = true;
    window.show(Route::Clients);
    window
}

fn command(window: &mut Window, key: egui::Key) {
    window.key(key, egui::Modifiers::COMMAND);
    window.settle();
}

#[test]
fn ctrl_n_starts_a_client_only_when_the_list_is_idle() {
    let mut window = window(Language::En, Size::Min);
    command(&mut window, egui::Key::N);
    let clients = &mut window.app.shell.features.clients;
    assert!(clients.editor.is_some(), "the form of New");
    assert!(!clients.can_start_new());
    assert_eq!(clients.local_search(), None);
    command(&mut window, egui::Key::N);
    assert!(window.app.shell.features.clients.editor.is_some());

    let mut model = super::Model::default();
    assert!(model.can_start_new());
    model.receive(Handoff::New);
    assert!(model.editor.is_some());
    let (mut rig, ..) = recorded();
    assert!(!rig.model.can_start_new(), "a record is open");
    rig.act(super::Intent::AskConvert);
    assert!(!rig.model.can_start_new(), "a review is open");
}

#[test]
fn ctrl_f_focuses_the_search_and_esc_clears_it_once() {
    let mut window = window(Language::En, Size::Min);
    command(&mut window, egui::Key::F);
    let field = window.app.shell.features.clients.local_search();
    assert_eq!(window.ctx.memory(|memory| memory.focused()), field);
    assert!(field.is_some());
    window.frame(vec![egui::Event::Text("zz".to_owned())], false);
    window.settle();
    assert_eq!(window.app.shell.features.clients.filter.search, "zz");
    window.key(egui::Key::Escape, NONE);
    window.settle();
    assert!(window.app.shell.features.clients.filter.search.is_empty());
    assert!(
        !window.app.shell.features.clients.escape(),
        "nothing left to clear"
    );
}

#[test]
fn new_and_the_search_field_say_their_shortcut_on_hover() {
    for language in [Language::It, Language::En] {
        for (context, keys) in [
            ("clients.action.new_client", "(Ctrl+N)"),
            ("clients.search", "(Ctrl+F)"),
        ] {
            let mut window = window(language, Size::Wide);
            let name = window.tr(context);
            let target = if keys == "(Ctrl+F)" {
                let field = egui::Id::new("clients-search");
                window
                    .ctx
                    .read_response(field)
                    .map(|found| found.rect.center())
            } else {
                let tree = window.tree().nodes.iter();
                let mut buttons = tree.filter(|(_, node)| node.role() == accesskit::Role::Button);
                let button = buttons.find(|(_, node)| window.name_of(node) == name);
                let bounds = button.and_then(|(_, node)| node.bounds());
                bounds.map(|b| egui::pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0))
            };
            let target = target.expect(context);
            window.frame(vec![egui::Event::PointerMoved(target)], false);
            for _ in 0..90 {
                window.frame(Vec::new(), false);
            }
            let texts = window.texts();
            assert!(
                texts.iter().any(|t| t.contains(keys)),
                "{context}: {texts:?}"
            );
        }
    }
}

#[test]
fn the_list_stays_inside_both_windows() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Clients, "clients", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
        let (mut rig, ..) = recorded();
        rig.size.x = size.dims().x;
        for row in rig.rows() {
            assert!(
                row.rect.right() <= size.dims().x + 0.5,
                "{size:?} {}",
                row.label
            );
        }
    }
}
