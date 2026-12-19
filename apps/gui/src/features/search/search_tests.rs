//! The global search box and its results (FR-32, V39, C23, C47): the debounce
//! on a fake clock, the one call it sends, opening a hit, the rebuilding notice
//! and the action of a truncated result. The window is the shell's own search
//! box over the real model; the backend is the mock.

use eframe::egui::{self, accesskit};
use wl_backend_api::{
    BackendError, ClientId, Language, RecordId, RecordKind, RecordRef, SearchHit, SearchKind,
    SearchQuery, SearchResults, mock::MockBackend,
};

use super::worker::{self, Reply, Request};
use crate::features::Feature;
use crate::messages::Failure;
use crate::shell::{Route, Shell};
use crate::worker::{Command, RequestTag};

struct Screen {
    ctx: egui::Context,
    shell: Shell,
    commands: Vec<Command>,
    last: egui::FullOutput,
}

impl Screen {
    fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            shell: Shell::default(),
            commands: Vec::new(),
            last: egui::FullOutput::default(),
        }
    }

    /// One frame of the fake clock at `time` seconds.
    fn frame(&mut self, time: f64, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        self.last = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                self.shell.search_box(ui, Language::En, &mut self.commands);
            });
        });
    }

    /// Focuses the entry the way the shortcut does and types `text`.
    fn type_text(&mut self, time: f64, text: &str) {
        let key = egui::Event::Key {
            key: egui::Key::K,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        self.frame(time, vec![key]);
        self.frame(time, vec![]);
        self.frame(time, vec![egui::Event::Text(text.to_owned())]);
    }

    fn searches(&mut self) -> Vec<(RequestTag, SearchQuery)> {
        let commands = std::mem::take(&mut self.commands);
        commands
            .into_iter()
            .filter_map(|command| match command {
                Command::Search(tag, Request::Search(query)) => Some((tag, query)),
                _ => None,
            })
            .collect()
    }

    fn answer(&mut self, tag: RequestTag, results: SearchResults) {
        self.shell
            .features
            .search
            .apply(tag, Ok(Reply::Results(results)));
    }

    fn named(&self, role: accesskit::Role, name: &str) -> Option<accesskit::NodeId> {
        let update = self.last.platform_output.accesskit_update.as_ref()?;
        update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == role && node.label() == Some(name))
            .map(|(id, _)| *id)
    }

    fn labels(&self) -> Vec<String> {
        let update = self.last.platform_output.accesskit_update.as_ref();
        let nodes = update
            .map(|update| update.nodes.clone())
            .unwrap_or_default();
        nodes
            .into_iter()
            .flat_map(|(_, node)| [node.label(), node.value()].map(|text| text.map(str::to_owned)))
            .flatten()
            .collect()
    }

    fn click(&mut self, time: f64, name: &str) {
        let target = self
            .named(accesskit::Role::Button, name)
            .unwrap_or_else(|| panic!("no button named {name:?} in {:?}", self.labels()));
        let request = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target,
            data: None,
        };
        self.frame(time, vec![egui::Event::AccessKitActionRequest(request)]);
        self.frame(time, vec![]);
    }
}

fn id(number: u8) -> RecordId {
    RecordId::from_bytes([number; 16])
}

fn hit(kind: SearchKind, record: RecordKind, number: u8, title: &str) -> SearchHit {
    SearchHit {
        kind,
        record: RecordRef {
            kind: record,
            id: id(number),
            code: None,
            number: None,
        },
        title: title.to_owned(),
        snippet: format!("{title}: a plain snippet"),
        archived: false,
    }
}

fn results(hits: Vec<SearchHit>, truncated: bool) -> SearchResults {
    SearchResults { hits, truncated }
}

fn client_and_project() -> Vec<SearchHit> {
    vec![
        hit(SearchKind::Client, RecordKind::Client, 1, "Rosa Verdi"),
        hit(SearchKind::Project, RecordKind::Project, 2, "Rosa site"),
    ]
}

#[test]
fn fr_ux_02_global_search() {
    let mut screen = Screen::new();
    screen.type_text(0.05, "ros");
    assert!(
        screen.searches().is_empty(),
        "nothing is sent inside the debounce"
    );
    screen.frame(0.2, vec![]);
    assert!(screen.searches().is_empty());

    screen.frame(0.31, vec![]);
    let mut sent = screen.searches();
    assert_eq!(sent.len(), 1, "one call after the debounce");
    let (tag, query) = sent.remove(0);
    assert_eq!(query.text.as_str(), "ros");
    assert!(query.kinds.is_empty());
    screen.frame(0.6, vec![]);
    assert!(
        screen.searches().is_empty(),
        "the same text is not sent twice"
    );

    // The call the worker makes is one call of the backend, with the text as typed.
    let backend = MockBackend::new();
    backend.queue("search", Ok(results(client_and_project(), false)));
    let reply = worker::handle(&backend, &backend, Request::Search(query));
    let calls = backend.calls();
    assert_eq!(
        calls.iter().filter(|call| call.method == "search").count(),
        1
    );
    assert!(calls[0].arguments.contains("ros"), "{calls:?}");
    let Ok(Reply::Results(found)) = reply else {
        panic!("the backend answered {reply:?}");
    };
    screen.answer(tag, found);
    screen.frame(0.7, vec![]);

    let entry = screen.last.platform_output.accesskit_update.as_ref();
    let labelled = entry.is_some_and(|update| {
        update.nodes.iter().any(|(_, node)| {
            node.role() == accesskit::Role::TextInput && !node.labelled_by().is_empty()
        })
    });
    assert!(labelled, "the entry has a label bound to it");
    for name in ["Rosa Verdi", "Rosa site"] {
        assert!(
            screen.named(accesskit::Role::Button, name).is_some(),
            "{name}"
        );
    }

    screen.click(0.8, "Rosa Verdi");
    assert_eq!(screen.shell.routes.current(), Route::Clients);
    let open = screen.shell.features.clients.record.as_ref();
    assert_eq!(open.map(|record| record.id), Some(ClientId(id(1))));
    let asked_for_the_client = screen
        .commands
        .iter()
        .any(|command| matches!(command, Command::Clients(..)));
    assert!(asked_for_the_client);
}

#[test]
fn fr_ux_02_global_search_stale_answers_are_dropped() {
    let mut screen = Screen::new();
    screen.type_text(0.0, "ro");
    screen.frame(0.3, vec![]);
    let (first, _) = screen.searches().remove(0);
    screen.frame(0.4, vec![egui::Event::Text("s".to_owned())]);
    screen.frame(0.7, vec![]);
    let (second, query) = screen.searches().remove(0);
    assert_eq!(query.text.as_str(), "ros");

    screen.answer(second, results(client_and_project(), false));
    screen.answer(first, results(Vec::new(), false));
    screen.frame(0.8, vec![]);
    assert!(
        screen
            .named(accesskit::Role::Button, "Rosa Verdi")
            .is_some()
    );
}

#[test]
fn fr_ux_02_global_search_rebuilding_notice_retries_once() {
    let mut screen = Screen::new();
    screen.type_text(0.0, "ros");
    screen.frame(0.3, vec![]);
    let (tag, _) = screen.searches().remove(0);
    let rebuilding = Failure::from(BackendError::SearchIndexRebuilding);
    screen.shell.features.search.apply(tag, Err(rebuilding));
    screen.frame(0.4, vec![]);

    let notice = crate::i18n::catalog(Language::En).tr("failure.search_index_rebuilding");
    let shown = screen.labels();
    assert!(shown.iter().any(|text| text.contains(notice)), "{shown:?}");
    screen.frame(1.0, vec![]);
    assert!(
        screen.searches().is_empty(),
        "no retry before the rebuild ends"
    );

    screen.shell.features.search.invalidate();
    screen.frame(1.1, vec![]);
    let mut again = screen.searches();
    assert_eq!(again.len(), 1, "one retry once the rebuild is done");
    let (tag, query) = again.remove(0);
    assert_eq!(query.text.as_str(), "ros");

    screen.shell.features.search.apply(tag, Err(rebuilding));
    screen.frame(1.5, vec![]);
    screen.frame(2.5, vec![]);
    assert!(
        screen.searches().is_empty(),
        "a second failure waits for the next completion"
    );
}

#[test]
fn fr_ux_02_global_search_truncated_offers_the_grid_with_the_same_text() {
    let mut screen = Screen::new();
    screen.type_text(0.0, "ros");
    screen.frame(0.3, vec![]);
    let (tag, _) = screen.searches().remove(0);
    screen.answer(tag, results(client_and_project(), true));
    screen.frame(0.4, vec![]);

    screen.click(0.5, "Show all in Clients");
    assert_eq!(screen.shell.routes.current(), Route::Clients);
    assert_eq!(screen.shell.features.clients.filter.search, "ros");
    let listed = screen
        .commands
        .iter()
        .any(|command| matches!(command, Command::Clients(..)));
    assert!(listed, "the grid asks for the rows of the same text");
}

#[test]
fn fr_ux_02_global_search_an_untruncated_result_offers_no_grid_action() {
    let mut screen = Screen::new();
    screen.type_text(0.0, "ros");
    screen.frame(0.3, vec![]);
    let (tag, _) = screen.searches().remove(0);
    screen.answer(tag, results(client_and_project(), false));
    screen.frame(0.4, vec![]);
    assert!(
        screen
            .named(accesskit::Role::Button, "Show all in Clients")
            .is_none()
    );
}

#[test]
fn fr_ux_02_global_search_no_matches_keeps_the_text() {
    let mut screen = Screen::new();
    screen.type_text(0.0, "zzz");
    screen.frame(0.3, vec![]);
    let (tag, _) = screen.searches().remove(0);
    screen.answer(tag, results(Vec::new(), false));
    screen.frame(0.4, vec![]);
    let none = crate::i18n::catalog(Language::En).tr("shell.state.no_matches");
    assert!(screen.labels().iter().any(|text| text.contains(none)));
    assert_eq!(screen.shell.features.search.text, "zzz");
}
