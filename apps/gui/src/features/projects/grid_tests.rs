//! The projects list and the jobs of a project over the core grid, and the
//! shortcut hooks of the route (canon plan TASK-17).

use eframe::egui::{self, accesskit, accesskit::Role};
use wl_backend_api::*;

use super::Model;
use super::model::Intent;
use super::worker::{ProjectLine, ProjectRecord, Reply, Request};
use crate::acceptance_tests::Window;
use crate::features::{Context, Feature, Handoff, PageLayout};
use crate::i18n::catalog;
use crate::layout_tests::{Size, run_scene};
use crate::messages::Failure;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::grid::view::row_id;
use crate::widgets::scroll;
use crate::worker::{Command, RequestTag, Tags};

fn record_id(number: u8) -> RecordId {
    RecordId::from_bytes([number; 16])
}

fn project_id(number: u8) -> ProjectId {
    ProjectId(record_id(number))
}

fn job_id(number: u8) -> JobId {
    JobId(record_id(number))
}

fn open_status() -> Coded<WorkStatus> {
    Coded {
        value: Some(WorkStatus::Open),
        code: "open".to_owned(),
        needs_review: false,
    }
}

fn line(number: u8) -> ProjectLine {
    ProjectLine {
        row: ProjectRow {
            id: project_id(number),
            code: format!("PJ-{number}"),
            name: format!("Manual {number}"),
            client: ClientId(record_id(200)),
            deadline_at: None,
            status: open_status(),
            revision: 1,
        },
        client_name: "Acme".to_owned(),
    }
}

fn job(number: u8) -> JobRow {
    JobRow {
        id: job_id(number),
        code: format!("JB-{number}"),
        name: "Translate".to_owned(),
        client: ClientId(record_id(200)),
        project: Some(project_id(1)),
        deadline_at: None,
        status: open_status(),
        total: Amount {
            currency: "EUR".to_owned(),
            amount: "0".to_owned(),
        },
        revision: 1,
        billing: JobBilling::Unbilled,
    }
}

fn project(number: u8) -> Reply {
    let row = line(number).row;
    Reply::Project(Box::new(ProjectRecord {
        view: ProjectView {
            id: row.id,
            code: row.code,
            client: row.client,
            name: row.name,
            description: None,
            start_at: None,
            deadline_at: None,
            completed_at: None,
            cancelled_at: None,
            status: row.status,
            special_statuses: Vec::new(),
            origin_quote: None,
            created_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
            revision: 1,
        },
        client_name: "Acme".to_owned(),
    }))
}

fn page<T>(rows: Vec<T>, more: bool) -> Page<T> {
    Page {
        rows,
        next: more.then(|| Cursor("next".to_owned())),
        total: None,
    }
}

/// A headless window over the module, drawn as the shell draws a page. It
/// keeps its context, so that a test can ask where a grid row was drawn.
struct Screen {
    ctx: egui::Context,
    size: egui::Vec2,
    language: Language,
    tags: Tags,
    commands: Vec<Command>,
}

/// What one frame showed.
struct Frame {
    /// The focused node is a grid: its row area, named after the list.
    grid_focused: bool,
    focus: Option<egui::Rect>,
    /// The name, role and place of every node; grid rows have no place.
    nodes: Vec<(String, Role, Option<egui::Rect>)>,
    painted: Vec<String>,
    /// The rows in view, by their code.
    rows: Vec<(String, egui::Rect)>,
}

impl Frame {
    fn shows(&self, text: &str) -> bool {
        self.nodes.iter().any(|(name, ..)| name.contains(text))
    }

    fn button(&self, name: &str) -> Option<egui::Rect> {
        let found = self
            .nodes
            .iter()
            .find(|(own, role, _)| own == name && *role == Role::Button);
        found.and_then(|(.., rect)| *rect)
    }
}

fn texts(shape: &egui::Shape, found: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => found.push(text.galley.text().to_owned()),
        egui::Shape::Vec(inner) => inner.iter().for_each(|shape| texts(shape, found)),
        _ => {}
    }
}

impl Screen {
    fn new(language: Language, size: egui::Vec2) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            size,
            language,
            tags: Tags::default(),
            commands: Vec::new(),
        }
    }

    fn frame(&mut self, model: &mut Model, events: Vec<egui::Event>) -> Frame {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
        let output = self.ctx.run(input, |ctx| {
            scroll::pass_over(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(language, tags, commands);
                if model.page_layout() == PageLayout::ShellScroll {
                    let area = egui::ScrollArea::vertical();
                    scroll::show(ui, area, |ui| model.show(ui, &mut cx));
                } else {
                    model.show(ui, &mut cx);
                }
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let name = |node: &accesskit::Node| {
            let own = node.label().or_else(|| node.value());
            own.unwrap_or_default().to_owned()
        };
        let place = |node: &accesskit::Node| {
            let bounds = node.bounds()?;
            let point = |x: f64, y: f64| egui::pos2(x as f32, y as f32);
            let (min, max) = (point(bounds.x0, bounds.y0), point(bounds.x1, bounds.y1));
            Some(egui::Rect::from_min_max(min, max))
        };
        let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
        let mut painted = Vec::new();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut painted);
        }
        let projects = (1..=99).map(|n| (format!("PJ-{n}"), row_id("projects", &project_id(n))));
        let jobs = (1..=9).map(|n| (format!("JB-{n}"), row_id("project-jobs", &job_id(n))));
        let in_record = model.record.is_some();
        let drawn = projects
            .filter(|_| !in_record)
            .chain(jobs.filter(|_| in_record))
            .filter_map(|(code, id)| Some((code, self.ctx.read_response(id)?.rect)));
        Frame {
            grid_focused: focused.is_some_and(|(_, node)| node.role() == Role::Grid),
            focus: focused.and_then(|(_, node)| place(node)),
            rows: drawn.collect(),
            nodes: update
                .nodes
                .iter()
                .map(|(_, node)| (name(node), node.role(), place(node)))
                .collect(),
            painted,
        }
    }

    fn settle(&mut self, model: &mut Model) -> Frame {
        self.frame(model, Vec::new());
        self.frame(model, Vec::new())
    }
}

struct Rig {
    model: Model,
    screen: Screen,
    projects: Vec<u8>,
    jobs: Vec<u8>,
}

impl Rig {
    fn new(projects: &[u8]) -> Self {
        Self::sized(Size::Wide, projects)
    }

    fn sized(size: Size, projects: &[u8]) -> Self {
        let dims = size.dims();
        let mut rig = Self {
            model: Model::default(),
            screen: Screen::new(Language::En, dims),
            projects: projects.to_vec(),
            jobs: vec![1, 2],
        };
        rig.answer();
        rig
    }

    fn requests(&mut self) -> Vec<(RequestTag, Request)> {
        std::mem::take(&mut self.screen.commands)
            .into_iter()
            .filter_map(|command| match command {
                Command::Projects(tag, request) => Some((tag, request)),
                _ => None,
            })
            .collect()
    }

    /// Draws, then answers every read with the rows of the rig.
    fn answer(&mut self) -> Frame {
        self.screen.settle(&mut self.model);
        for (tag, request) in self.requests() {
            let reply = match request {
                Request::List(..) => {
                    let rows = self.projects.iter().map(|&n| line(n)).collect();
                    Reply::Projects(page(rows, false))
                }
                Request::Project(id) => {
                    let found = (1..=99).find(|&n| project_id(n) == id);
                    project(found.expect("a known project"))
                }
                Request::Jobs(..) => {
                    let rows = self.jobs.iter().map(|&n| job(n)).collect();
                    Reply::Jobs(page(rows, false))
                }
                Request::Statuses => Reply::Statuses(Vec::new()),
                _ => panic!("unexpected request"),
            };
            self.model.apply(tag, Ok(reply));
        }
        self.screen.settle(&mut self.model)
    }

    fn settle(&mut self) -> Frame {
        self.screen.settle(&mut self.model)
    }

    fn act(&mut self, intent: Intent) {
        let screen = &mut self.screen;
        let mut cx = Context::new(screen.language, &mut screen.tags, &mut screen.commands);
        self.model.act(intent, &mut cx);
    }

    fn key(&mut self, key: egui::Key) -> Frame {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        self.screen.frame(&mut self.model, vec![event]);
        self.settle()
    }

    fn click(&mut self, at: egui::Pos2, button: egui::PointerButton, times: usize) -> Frame {
        self.screen
            .frame(&mut self.model, vec![egui::Event::PointerMoved(at)]);
        for _ in 0..times {
            for pressed in [true, false] {
                let event = egui::Event::PointerButton {
                    pos: at,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                self.screen.frame(&mut self.model, vec![event]);
            }
        }
        self.settle()
    }

    fn click_row(&mut self, code: &str, times: usize) -> Frame {
        let frame = self.settle();
        let at = row(&frame, code).center();
        self.click(at, egui::PointerButton::Primary, times)
    }

    /// Tabs until the focus is on the area that holds the row of `code`.
    fn tab_into_grid(&mut self, code: &str) -> Frame {
        for _ in 0..40 {
            let frame = self.key(egui::Key::Tab);
            if in_grid(&frame, code) {
                return frame;
            }
        }
        panic!("Tab never reaches the grid of {code}");
    }
}

/// A grid row area is named after its list and contains its rows.
fn in_grid(frame: &Frame, code: &str) -> bool {
    let center = row(frame, code).center();
    frame.grid_focused && frame.focus.is_some_and(|area| area.contains(center))
}

fn row(frame: &Frame, code: &str) -> egui::Rect {
    frame
        .rows
        .iter()
        .find(|(found, _)| found == code)
        .unwrap_or_else(|| panic!("no row {code}"))
        .1
}

/// The row nodes of the accessibility tree.
fn rows(frame: &Frame) -> Vec<&str> {
    frame
        .nodes
        .iter()
        .filter(|(_, role, _)| *role == Role::Row)
        .map(|(name, ..)| name.as_str())
        .collect()
}

fn tr(context: &'static str) -> &'static str {
    catalog(Language::En).tr(context)
}

fn list_selected(rig: &Rig) -> Vec<ProjectId> {
    let selection = rig.model.grid.core.selection();
    (1..=99)
        .map(project_id)
        .filter(|id| selection.contains(id))
        .collect()
}

#[test]
fn both_lists_draw_the_core_grid_and_a_click_selects_by_id() {
    let mut rig = Rig::new(&[1, 2]);
    let frame = rig.settle();
    assert_eq!(rows(&frame).len(), 2);
    assert!((row(&frame, "PJ-1").height() - 36.0).abs() < 0.5);
    assert!(frame.shows("2 rows loaded"));
    assert!(frame.shows(tr("projects.column.code")));
    assert!(!frame.shows(tr("shell.grid.more")));

    rig.click_row("PJ-2", 1);
    assert_eq!(list_selected(&rig), [project_id(2)]);
    assert!(rig.model.record.is_none());

    rig.act(Intent::Open(project_id(1)));
    let frame = rig.answer();
    assert_eq!(rows(&frame).len(), 2);
    assert!((row(&frame, "JB-1").height() - 36.0).abs() < 0.5);
    assert!(frame.shows("2 rows loaded"));
    assert!(!frame.shows(tr("shell.grid.more")));
}

#[test]
fn a_refresh_keeps_the_record_selected_and_never_its_neighbour() {
    let mut rig = Rig::new(&[1, 2, 3]);
    rig.click_row("PJ-2", 1);

    rig.projects = vec![3, 1, 2];
    rig.model.invalidate();
    rig.answer();
    assert_eq!(list_selected(&rig), [project_id(2)]);
    assert_eq!(rig.model.grid.core.cursor(), Some(&project_id(2)));

    rig.projects = vec![3, 1];
    rig.model.invalidate();
    rig.answer();
    assert!(list_selected(&rig).is_empty());
    assert_eq!(rig.model.grid.core.cursor(), None);
}

#[test]
fn the_grid_is_one_tab_stop_that_enter_and_a_double_click_open() {
    let mut rig = Rig::new(&[1, 2, 3]);
    rig.tab_into_grid("PJ-1");
    for (key, at) in [
        (egui::Key::ArrowDown, 1),
        (egui::Key::End, 3),
        (egui::Key::Home, 1),
    ] {
        rig.key(key);
        assert_eq!(
            rig.model.grid.core.cursor(),
            Some(&project_id(at)),
            "{key:?}"
        );
    }
    let frame = rig.key(egui::Key::Tab);
    assert!(!in_grid(&frame, "PJ-1"), "Tab stays in the grid");

    rig.tab_into_grid("PJ-1");
    rig.key(egui::Key::Enter);
    assert_eq!(rig.model.record.as_ref().map(|r| r.id), Some(project_id(1)));

    rig.answer();
    rig.tab_into_grid("JB-1");
    rig.key(egui::Key::End);
    rig.key(egui::Key::Enter);
    let record = rig.model.record.as_ref().expect("a record");
    assert!(record.grid.core.selection().contains(&job_id(2)));
    assert!(!record.grid.core.selection().contains(&job_id(1)));

    let mut rig = Rig::new(&[1, 2]);
    rig.click_row("PJ-2", 2);
    assert_eq!(rig.model.record.as_ref().map(|r| r.id), Some(project_id(2)));
    rig.answer();
    rig.click_row("JB-2", 2);
    let record = rig.model.record.as_ref().expect("a record");
    assert!(record.grid.core.selection().contains(&job_id(2)));
}

#[test]
fn empty_no_match_error_and_loading_stay_outside_the_grid() {
    let no_grid = |frame: &Frame| {
        assert!(rows(frame).is_empty());
        assert!(!frame.shows(tr("projects.column.code")));
        assert!(!frame.shows("loaded"));
    };
    let mut rig = Rig::new(&[]);
    let frame = rig.settle();
    no_grid(&frame);
    assert!(frame.shows(tr("shell.state.no_data")));

    rig.act(Intent::Filter(Some(WorkStatus::Cancelled)));
    let frame = rig.settle();
    no_grid(&frame);
    assert!(frame.shows(tr("shell.state.loading")));
    let frame = rig.answer();
    no_grid(&frame);
    assert!(frame.shows(tr("shell.state.no_matches")));
    let clear = frame.button(tr("invoices.filter.clear")).expect("a button");
    rig.click(clear.center(), egui::PointerButton::Primary, 1);
    assert_eq!(rig.model.filter, None);

    for (tag, _) in rig.requests() {
        rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    }
    let frame = rig.settle();
    no_grid(&frame);
    assert!(frame.shows(tr("shell.state.retry")));
    assert!(!frame.shows(tr("shell.state.no_data")));
}

#[test]
fn a_failed_later_page_keeps_rows_selection_and_cursor() {
    let mut rig = Rig::new(&[]);
    rig.act(Intent::Reload);
    for (tag, _) in rig.requests() {
        let rows = vec![line(1), line(2)];
        rig.model.apply(tag, Ok(Reply::Projects(page(rows, true))));
    }
    rig.click_row("PJ-2", 1);
    let frame = rig.settle();
    let more = frame.button(tr("grid.footer.more")).expect("more");
    rig.click(more.center(), egui::PointerButton::Primary, 1);
    for (tag, _) in rig.requests() {
        rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    }
    let frame = rig.settle();
    assert_eq!(rows(&frame).len(), 2);
    let retry = frame.button(tr("shell.state.retry")).expect("retry");
    assert!(retry.bottom() <= row(&frame, "PJ-1").top());
    assert_eq!(list_selected(&rig), [project_id(2)]);
    assert_eq!(rig.model.grid.core.cursor(), Some(&project_id(2)));
}

#[test]
fn back_restores_selection_filter_and_scroll() {
    let numbers: Vec<u8> = (1..=60).collect();
    let mut rig = Rig::sized(Size::Min, &numbers);
    rig.act(Intent::Filter(Some(WorkStatus::Open)));
    rig.answer();
    rig.tab_into_grid("PJ-1");
    rig.key(egui::Key::End);
    rig.key(egui::Key::Space);
    // The scroll to the last row is animated.
    for _ in 0..30 {
        rig.settle();
    }
    let before = row(&rig.settle(), "PJ-60");
    rig.key(egui::Key::Enter);
    rig.answer();
    rig.act(Intent::CloseRecord);
    let frame = rig.answer();
    assert_eq!(row(&frame, "PJ-60"), before);
    assert_eq!(list_selected(&rig), [project_id(60)]);
    assert_eq!(rig.model.filter, Some(WorkStatus::Open));

    rig.act(Intent::Open(project_id(60)));
    rig.answer();
    rig.projects.pop();
    rig.model.invalidate();
    rig.answer();
    rig.act(Intent::CloseRecord);
    let frame = rig.answer();
    assert!(list_selected(&rig).is_empty());
    assert_eq!(rig.model.filter, Some(WorkStatus::Open));
    assert!(!frame.shows(tr("shell.state.retry")));
}

#[test]
fn the_header_offers_no_sort() {
    let mut rig = Rig::new(&[1]);
    let frame = rig.settle();
    let title = frame
        .nodes
        .iter()
        .find(|(name, ..)| name == tr("field.project.name"))
        .and_then(|(.., rect)| *rect)
        .expect("a header");
    let frame = rig.click(title.center(), egui::PointerButton::Secondary, 1);
    let sorting = |text: &str| text.to_lowercase().contains("sort");
    assert!(!frame.nodes.iter().any(|(name, ..)| sorting(name)));
    assert!(!frame.painted.iter().any(|text| sorting(text)));
}

#[test]
fn only_an_idle_list_can_start_a_new_record() {
    let mut rig = Rig::new(&[1]);
    assert!(rig.model.can_start_new());
    assert_eq!(rig.model.local_search(), None);
    assert!(!rig.model.escape());

    rig.act(Intent::Open(project_id(1)));
    rig.answer();
    assert!(!rig.model.can_start_new());
    rig.act(Intent::CloseRecord);
    assert!(rig.model.can_start_new());

    rig.model.receive(Handoff::New);
    assert!(rig.model.editor.is_some());
    assert!(!rig.model.can_start_new());
}

#[test]
fn ctrl_n_opens_the_form_from_the_list_only() {
    let new = |window: &mut Window| window.key(egui::Key::N, egui::Modifiers::COMMAND);
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Projects);
    new(&mut window);
    assert!(window.app.shell.features.projects.editor.is_some());
}

#[test]
fn the_new_button_tells_its_shortcut_in_both_languages() {
    for language in [Language::It, Language::En] {
        let mut model = Model::default();
        let mut screen = Screen::new(language, Size::Min.dims());
        let name = catalog(language).tr("projects.action.new");
        let button = screen.settle(&mut model).button(name).expect("New");
        screen.frame(&mut model, vec![egui::Event::PointerMoved(button.center())]);
        for _ in 0..90 {
            screen.frame(&mut model, Vec::new());
        }
        let shown = screen.frame(&mut model, Vec::new()).painted;
        let hint = keys::hint(Shortcut::New, catalog(language));
        assert!(hint.ends_with("(Ctrl+N)"), "{hint}");
        assert!(shown.contains(&hint), "{language:?}: {shown:?}");
    }
}

#[test]
fn the_list_fits_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Projects, "projects", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:#?}");
        }
    }
}
