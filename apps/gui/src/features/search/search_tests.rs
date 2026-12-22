//! The global search box and its results (FR-32, V39, C23, C47): the debounce
//! on a fake clock, the one call it sends, opening a hit, the rebuilding notice
//! and the action of a truncated result. The window is the shell's own search
//! box over the real model; the backend is the mock.

use eframe::egui::{self, accesskit};
use wl_backend_api::{
    BackendError, CancelToken, ClientId, Language, RebuildReport, RecordId, RecordKind, RecordRef,
    SearchHit, SearchKind, SearchQuery, SearchResults, SearchText, mock::MockBackend,
};

use super::State;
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
            key: egui::Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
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

    /// The queries and the index builds sent since the last look.
    fn sent(&mut self) -> (Vec<(RequestTag, SearchQuery)>, Vec<RequestTag>) {
        let (mut queries, mut builds) = (Vec::new(), Vec::new());
        for command in std::mem::take(&mut self.commands) {
            match command {
                Command::Search(tag, Request::Search(query)) => queries.push((tag, query)),
                Command::Search(tag, Request::Rebuild) => builds.push(tag),
                _ => {}
            }
        }
        (queries, builds)
    }

    fn reply(&mut self, tag: RequestTag, reply: Result<Reply, Failure>) {
        self.shell.features.search.apply(tag, reply);
    }

    /// Answers the query of `tag` with the missing index.
    fn missing(&mut self, tag: RequestTag) {
        self.reply(tag, Err(BackendError::SearchIndexRebuilding.into()));
    }

    fn built(&mut self, tag: RequestTag) {
        self.reply(tag, Ok(Reply::Rebuilt(RebuildReport { documents: 2 })));
    }

    /// Types "ros", answers it with the missing index and returns the tag of
    /// the build that follows.
    fn building(&mut self) -> RequestTag {
        self.type_text(0.0, "ros");
        self.frame(0.3, vec![]);
        let tag = self.sent().0.remove(0).0;
        self.missing(tag);
        self.frame(0.4, vec![]);
        let (queries, builds) = self.sent();
        assert!(queries.is_empty());
        assert_eq!(builds.len(), 1, "exactly one build");
        assert!(matches!(
            self.shell.features.search.state(),
            State::Building
        ));
        builds[0]
    }

    fn shows(&self, context: &str) -> bool {
        let text = crate::i18n::catalog(Language::En).tr(context);
        assert_ne!(text, context, "no message for {context}");
        self.labels().iter().any(|label| label.contains(text))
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
    let token = CancelToken::default();
    let reply = worker::handle(&backend, &backend, Request::Search(query), &token);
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
fn fr_search_01_the_worker_builds_on_the_write_lane_with_the_job_token() {
    assert!(worker::is_read(&Request::Search(SearchQuery {
        text: SearchText::new("ros").unwrap(),
        kinds: Vec::new(),
        include_archived: false,
        limit: None,
    })));
    assert!(!worker::is_read(&Request::Rebuild));

    let backend = MockBackend::new();
    backend.queue("rebuild_search_index", Ok(RebuildReport { documents: 3 }));
    let token = CancelToken::default();
    token.cancel();
    let reply = worker::handle(&backend, &backend, Request::Rebuild, &token);

    let calls = backend.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].method, "rebuild_search_index");
    assert!(
        calls[0].arguments.contains("true"),
        "the job's token: {calls:?}"
    );
    assert!(matches!(
        reply,
        Ok(Reply::Rebuilt(RebuildReport { documents: 3 }))
    ));
}

#[test]
fn fr_search_02_a_missing_index_is_built_once_and_only_the_latest_text_is_sent() {
    let mut screen = Screen::new();
    let build = screen.building();
    assert!(screen.shows("search.building"));
    assert!(!screen.shows("failure.search_index_rebuilding"));

    for (step, letter) in ["a", " ", "v"].into_iter().enumerate() {
        let at = 1.0 + step as f64;
        screen.frame(at, vec![egui::Event::Text(letter.to_owned())]);
        screen.frame(at + 0.3, vec![]);
        let (queries, builds) = screen.sent();
        assert!(builds.is_empty());
        screen.missing(queries[0].0);
        screen.frame(at + 0.4, vec![]);
        assert!(screen.sent().1.is_empty(), "no second build");
        assert!(screen.shows("search.building"));
    }

    screen.built(build);
    screen.frame(5.0, vec![]);
    let (queries, builds) = screen.sent();
    assert!(builds.is_empty());
    assert_eq!(queries.len(), 1);
    assert_eq!(queries[0].1.text.as_str(), "rosa v");
    screen.frame(6.0, vec![]);
    assert!(screen.sent().0.is_empty(), "sent once");

    screen.answer(queries[0].0, results(client_and_project(), false));
    screen.frame(6.1, vec![]);
    assert!(
        screen
            .named(accesskit::Role::Button, "Rosa Verdi")
            .is_some()
    );
}

#[test]
fn fr_search_02_cleared_text_sends_nothing_after_the_build() {
    let mut screen = Screen::new();
    let build = screen.building();
    screen.shell.features.search.clear();
    screen.built(build);
    screen.frame(1.0, vec![]);
    screen.frame(2.0, vec![]);
    let (queries, builds) = screen.sent();
    assert!(queries.is_empty() && builds.is_empty());
    assert!(matches!(screen.shell.features.search.state(), State::Idle));
}

#[test]
fn fr_search_02_an_older_answer_after_the_build_is_dropped() {
    let mut screen = Screen::new();
    let build = screen.building();
    screen.frame(1.0, vec![egui::Event::Text("a".to_owned())]);
    screen.frame(1.3, vec![]);
    let older = screen.sent().0.remove(0).0;

    screen.built(build);
    screen.answer(older, results(client_and_project(), false));
    screen.frame(1.4, vec![]);

    assert!(
        screen
            .named(accesskit::Role::Button, "Rosa Verdi")
            .is_none()
    );
    assert_eq!(screen.sent().0.len(), 1);
}

#[test]
fn fr_search_03_a_still_missing_index_fails_and_retry_allows_one_build() {
    let mut screen = Screen::new();
    let build = screen.building();
    screen.built(build);
    screen.frame(1.0, vec![]);
    let again = screen.sent().0.remove(0).0;
    screen.missing(again);
    screen.frame(1.1, vec![]);
    screen.frame(2.0, vec![]);
    let (queries, builds) = screen.sent();
    assert!(queries.is_empty() && builds.is_empty(), "no loop");
    assert!(screen.shows("failure.search_index_rebuilding"));

    screen.click(2.1, "Try again");
    let (mut queries, _) = screen.sent();
    assert_eq!(queries.len(), 1);
    screen.missing(queries.remove(0).0);
    screen.frame(2.2, vec![]);
    assert_eq!(screen.sent().1.len(), 1, "one build per Retry");
}

#[test]
fn fr_search_03_a_failed_build_is_shown_with_retry_and_nothing_more_is_sent() {
    for (error, message) in [
        (BackendError::Storage, "failure.storage"),
        (BackendError::DiskFull, "failure.disk_full"),
        (BackendError::PermissionDenied, "failure.permission_denied"),
        (BackendError::Busy, "failure.busy"),
    ] {
        let mut screen = Screen::new();
        let build = screen.building();
        screen.reply(build, Err(error.into()));
        screen.frame(1.0, vec![]);
        screen.frame(2.0, vec![]);

        let (queries, builds) = screen.sent();
        assert!(queries.is_empty() && builds.is_empty(), "{error:?}");
        assert!(screen.shows("search.build_failed"), "{error:?}");
        assert!(screen.shows(message), "{error:?}");
        assert!(
            screen
                .labels()
                .iter()
                .all(|label| !label.contains("sqlite") && !label.contains('/')),
            "{:?}",
            screen.labels()
        );

        screen.click(2.1, "Try again");
        let (mut queries, builds) = screen.sent();
        assert!(builds.is_empty());
        assert_eq!(queries.len(), 1);
        screen.missing(queries.remove(0).0);
        screen.frame(2.2, vec![]);
        assert_eq!(screen.sent().1.len(), 1, "one build per Retry");
    }
}

#[test]
fn fr_search_03_another_error_while_building_keeps_the_build() {
    let mut screen = Screen::new();
    let build = screen.building();
    screen.frame(1.0, vec![egui::Event::Text("a".to_owned())]);
    screen.frame(1.3, vec![]);
    let query = screen.sent().0.remove(0).0;
    screen.reply(query, Err(BackendError::Storage.into()));
    screen.frame(1.4, vec![]);
    assert!(screen.shows("failure.storage"));

    screen.click(1.5, "Try again");
    let (mut queries, builds) = screen.sent();
    assert!(builds.is_empty());
    screen.missing(queries.remove(0).0);
    screen.frame(1.6, vec![]);
    assert!(screen.sent().1.is_empty(), "the build is still in flight");
    assert!(screen.shows("search.building"));

    screen.built(build);
    screen.frame(2.0, vec![]);
    assert_eq!(screen.sent().0[0].1.text.as_str(), "rosa");
}

#[test]
fn fr_search_03_invalidate_drops_the_late_build_reply() {
    let mut screen = Screen::new();
    let build = screen.building();
    screen.shell.features.search.invalidate();
    screen.frame(1.0, vec![]);
    let (mut queries, builds) = screen.sent();
    assert!(builds.is_empty());
    assert_eq!(queries.len(), 1, "the open list is read again");
    let query = queries.remove(0).0;

    screen.reply(build, Err(BackendError::Storage.into()));
    screen.frame(1.1, vec![]);
    assert!(!screen.shows("search.build_failed"));

    screen.missing(query);
    screen.frame(1.2, vec![]);
    let builds = screen.sent().1;
    assert_eq!(builds.len(), 1, "the new dataset is built");
    assert_ne!(builds[0], build);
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

/// The same search box over the executor and the real `GuiBackend`, on a
/// fresh synthetic dataset. Linux only: each test runs again in a child of the
/// test binary whose `XDG_DATA_HOME` is its own.
#[cfg(target_os = "linux")]
mod real_backend {
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Command as Process, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant};
    use std::{env, fs, thread};

    use wl_backend_api::{
        BackendError, CrmBackend, DatasetAdmin, NewClient, PartyKind, UserConfirmed,
    };
    use wl_backend_local::GuiBackend;

    use super::Screen;
    use crate::executor::business::{Dispatch, Done, Runner, Shared, Slot};
    use crate::executor::{JobContext, Repaint};
    use crate::features::clients;
    use crate::features::search::State;
    use crate::features::search::worker::Request;
    use crate::messages::Failure;
    use crate::worker::{Command, Event, Tags};

    const CHILD: &str = "WL_SEARCH_CHILD";
    const PROFILE: &str = "search-build";
    const WAIT: Duration = Duration::from_secs(20);

    /// Runs `body` in a child process over the data directory it is given.
    fn isolated(test: &str, body: impl FnOnce(&Path)) {
        if let Some(work) = env::var_os(CHILD) {
            let work = PathBuf::from(work);
            body(&work);
            fs::write(work.join("ran"), "").unwrap();
            return;
        }
        let work = env::temp_dir().join(format!("wl-search-{}-{test}", std::process::id()));
        fs::create_dir_all(&work).unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let status = Process::new(env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{test}"), "--nocapture"])
            .env(CHILD, &work)
            .env("XDG_DATA_HOME", work.join("data"))
            .status()
            .unwrap();
        let ran = work.join("ran").exists();
        let _ = fs::remove_dir_all(&work);
        assert!(
            status.success() && ran,
            "{test} failed in its child process"
        );
    }

    fn new_client(name: &str) -> NewClient {
        NewClient {
            kind: PartyKind::Client,
            name: name.to_owned(),
            company: None,
            salutation: None,
            address: None,
            country: None,
            website: None,
            application_info: None,
            vat_id: None,
            tax_code: None,
            categories: Vec::new(),
            notes: None,
            locale: None,
            emails: Vec::new(),
            phones: Vec::new(),
            currency: None,
            minimum_fee: None,
            invoice_threshold: None,
            invoice_period: None,
            payment_terms_days: None,
        }
    }

    fn fresh_dataset() -> Arc<GuiBackend> {
        let gui = GuiBackend::open_profile(PROFILE).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        gui.create_client(&new_client("Zephyr Studio"), None)
            .unwrap();
        Arc::new(gui)
    }

    /// The build waits for the latch, or for the cancel of its job.
    #[derive(Default)]
    struct Hold {
        reached: AtomicBool,
        released: AtomicBool,
    }

    struct Held {
        inner: Shared<GuiBackend>,
        hold: Arc<Hold>,
    }

    impl Runner for Held {
        fn run(&self, command: Command, job: &JobContext) -> Done {
            if matches!(command, Command::Search(_, Request::Rebuild)) {
                self.hold.reached.store(true, Ordering::SeqCst);
                while !self.hold.released.load(Ordering::SeqCst) && !job.cancel().is_cancelled() {
                    thread::sleep(Duration::from_millis(5));
                }
            }
            self.inner.run(command, job)
        }
    }

    /// The window: the search box over the executor.
    struct Window {
        screen: Screen,
        dispatch: Dispatch,
        time: f64,
        builds: usize,
        /// The replies, in the order they arrived.
        arrived: Vec<&'static str>,
    }

    impl Window {
        fn over(runner: impl Runner + 'static) -> Self {
            let slot: Slot = Arc::new(OnceLock::new());
            let _ = slot.set(Arc::new(runner));
            let repaint: Repaint = Arc::new(|| {});
            Self {
                screen: Screen::new(),
                dispatch: Dispatch::new(repaint, slot),
                time: 0.0,
                builds: 0,
                arrived: Vec::new(),
            }
        }

        fn open(gui: &Arc<GuiBackend>) -> Self {
            Self::over(Shared(Arc::clone(gui)))
        }

        fn held(gui: &Arc<GuiBackend>) -> (Self, Arc<Hold>) {
            let hold = Arc::new(Hold::default());
            let runner = Held {
                inner: Shared(Arc::clone(gui)),
                hold: Arc::clone(&hold),
            };
            (Self::over(runner), hold)
        }

        fn pump(&mut self) {
            self.time += 0.4;
            self.screen.frame(self.time, vec![]);
            for command in std::mem::take(&mut self.screen.commands) {
                self.builds += usize::from(matches!(command, Command::Search(_, Request::Rebuild)));
                self.dispatch.submit(command).unwrap();
            }
            for event in self.dispatch.take() {
                match event {
                    Event::Search(tag, reply) => {
                        self.arrived.push("search");
                        self.screen.reply(tag, reply);
                    }
                    Event::Clients(_, reply) => {
                        reply.expect("the save succeeds");
                        self.arrived.push("saved");
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(5));
        }

        fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            let began = Instant::now();
            while !done(self) {
                let state = self.screen.shell.features.search.state();
                assert!(began.elapsed() < WAIT, "no {what}: {state:?}");
                self.pump();
            }
        }

        fn state(&self) -> &State {
            self.screen.shell.features.search.state()
        }

        fn found(&self) -> bool {
            matches!(self.state(), State::Found(found)
                if found.hits.iter().any(|hit| hit.title.contains("Zephyr")))
        }

        fn failure(&self) -> Option<Failure> {
            match self.state() {
                State::Failed(failure) | State::BuildFailed(failure) => Some(*failure),
                _ => None,
            }
        }

        fn search(&mut self) {
            self.screen.type_text(self.time, "Zephyr");
        }

        /// Frames with no input for a while: nothing more may be sent.
        fn idle(&mut self) {
            (0..20).for_each(|_| self.pump());
        }
    }

    fn find(root: &Path, name: &str) -> Option<PathBuf> {
        fs::read_dir(root).ok()?.flatten().find_map(|entry| {
            let path = entry.path();
            if entry.file_name() == name {
                Some(path)
            } else {
                find(&path, name)
            }
        })
    }

    /// Builds the index once, removes it and returns where it was.
    fn lost_index(gui: &Arc<GuiBackend>, work: &Path) -> PathBuf {
        let mut window = Window::open(gui);
        window.search();
        window.until("hit", Window::found);
        drop(window);
        let index = find(work, "search.sqlite").expect("the index file");
        for suffix in ["", "-wal", "-shm"] {
            let mut file = index.clone().into_os_string();
            file.push(suffix);
            let _ = fs::remove_file(file);
        }
        index
    }

    #[test]
    fn fr_search_01_the_hit_arrives_with_no_further_input() {
        isolated("fr_search_01_the_hit_arrives_with_no_further_input", |_| {
            let gui = fresh_dataset();
            let mut window = Window::open(&gui);
            window.search();
            window.until("hit", Window::found);
            window.idle();
            assert_eq!(window.builds, 1);
        });
    }

    #[test]
    fn nfr_search_04_a_save_during_the_build_completes_after_it() {
        isolated(
            "nfr_search_04_a_save_during_the_build_completes_after_it",
            |_| {
                let gui = fresh_dataset();
                let (mut window, hold) = Window::held(&gui);
                window.search();
                window.until("build", |_| hold.reached.load(Ordering::SeqCst));
                let save = clients::worker::Request::Create(Box::new(new_client("Later Client")));
                let save = Command::Clients(Tags::default().next("client"), save);
                window.dispatch.submit(save).unwrap();
                window.idle();
                assert!(
                    !window.arrived.contains(&"saved"),
                    "queued behind the build"
                );
                assert!(matches!(window.state(), State::Building));
                let before = window.arrived.len();

                hold.released.store(true, Ordering::SeqCst);
                window.until("hit", Window::found);
                window.until("save", |window| window.arrived.contains(&"saved"));
                assert_eq!(window.arrived[before], "search", "the build ends first");
            },
        );
    }

    #[test]
    fn nfr_search_03_closing_during_a_build_is_prompt_and_the_next_launch_builds() {
        let test = "nfr_search_03_closing_during_a_build_is_prompt_and_the_next_launch_builds";
        isolated(test, |_| {
            let gui = fresh_dataset();
            let (mut window, hold) = Window::held(&gui);
            window.search();
            window.until("build", |_| hold.reached.load(Ordering::SeqCst));
            let began = Instant::now();
            drop(window);
            assert!(began.elapsed() < Duration::from_secs(2));
            drop(gui);

            let next = Arc::new(GuiBackend::open_profile(PROFILE).unwrap());
            let mut window = Window::open(&next);
            window.search();
            window.until("hit", Window::found);
            assert_eq!(window.builds, 1, "the cancelled build left no index");
        });
    }

    #[test]
    fn fr_search_03_an_unwritable_index_fails_once_and_retry_recovers() {
        isolated(
            "fr_search_03_an_unwritable_index_fails_once_and_retry_recovers",
            |work| {
                let gui = fresh_dataset();
                let index = lost_index(&gui, work);
                fs::create_dir(&index).unwrap();
                let mut window = Window::open(&gui);
                window.search();
                window.until("failure", |window| window.failure().is_some());
                window.idle();
                eprintln!(
                    "obstructed: {:?} after {} build(s)",
                    window.state(),
                    window.builds
                );
                assert_eq!(window.builds, 1);
                assert!(window.screen.shows("search.build_failed"));

                fs::remove_dir(&index).unwrap();
                window.screen.click(window.time, "Try again");
                window.until("hit", Window::found);
                assert_eq!(window.builds, 2);
            },
        );
    }

    /// Holds an exclusive transaction on `index` until its input closes.
    const HOLDER: &str = "import sqlite3, sys
db = sqlite3.connect(sys.argv[1], isolation_level=None)
db.execute('BEGIN EXCLUSIVE')
print('held', flush=True)
sys.stdin.read()";

    #[test]
    fn fr_search_03_an_index_held_open_never_loops() {
        isolated("fr_search_03_an_index_held_open_never_loops", |work| {
            let gui = fresh_dataset();
            let index = lost_index(&gui, work);
            let (mut window, hold) = Window::held(&gui);
            window.search();
            window.until("build", |_| hold.reached.load(Ordering::SeqCst));
            let mut holder = Process::new("python3")
                .args(["-I", "-c", HOLDER])
                .arg(&index)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("python3");
            let mut line = String::new();
            BufReader::new(holder.stdout.take().unwrap())
                .read_line(&mut line)
                .unwrap();
            assert_eq!(line.trim(), "held");

            hold.released.store(true, Ordering::SeqCst);
            window.until("result", |window| {
                window.found() || window.failure().is_some()
            });
            window.idle();
            eprintln!("held open: {:?}", window.state());
            assert_eq!(window.builds, 1);
            if let Some(failure) = window.failure() {
                assert_eq!(failure, Failure::from(BackendError::Storage));
            }
            drop(holder.stdin.take());
            holder.wait().unwrap();
        });
    }
}
