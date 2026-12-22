//! Plan B regression acceptance (TASK-40): the checks that no single feature
//! task owns, run through the whole window on scripted records and, for the
//! theme, on the real profile registry.
//!
//! * the selected row of the lists in light and dark, in every state (FR-04,
//!   FR-05, NFR-01, canon 2.2, C40, AM-05);
//! * Back restores filter, selection and scroll on Clients, Projects, Jobs and
//!   Invoices (FR-06);
//! * the registry of the backend is the one of commit 22e3d4e and no migrated
//!   list but Jobs and Invoices sorts (FR-11, NFR-09);
//! * the colour theme round trip (FR-34, FR-35, NFR-10, NFR-13);
//! * user text with the retired Italian terms is shown as it was stored
//!   (FR-29, NFR-12, NFR-14).
//!
//! The Python side (CLI help, MCP schema, catalogs) is
//! `tests/test_plan_b_regression.py`.

use std::sync::mpsc;

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use crate::acceptance_tests::{
    Finance, Window, World, client, eur, id, job, page, project, reference,
};
use crate::app::App;
use crate::features::Feature;
use crate::features::jobs::worker::Listed;
use crate::features::projects::worker::ProjectLine;
use crate::features::{clients, invoices, jobs, projects};
use crate::layout_tests::Size;
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::grid::view::row_id;
use crate::widgets::palette::{self, ColorRole, Role};
use crate::worker::{Command, Event, Preference};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// More rows than the minimum window shows, so that a list scrolls.
const MANY: usize = 40;
/// The selection cap of a list (FR-ux-02).
const CAP: usize = 500;

/// A record id that is unique per list and row.
fn key(tag: u8, n: usize) -> RecordId {
    let mut bytes = [tag; 16];
    bytes[0] = (n >> 8) as u8;
    bytes[1] = n as u8;
    RecordId::from_bytes(bytes)
}

/// The name every scripted row carries, so that one search term matches all.
fn rec(n: usize) -> String {
    format!("Rec {n:03}")
}

/// The numbers of the rows behind each list; a row can be removed.
struct Rows {
    clients: Vec<usize>,
    projects: Vec<usize>,
    jobs: Vec<usize>,
    invoices: Vec<usize>,
}

impl Rows {
    fn new(count: usize) -> Self {
        let all: Vec<usize> = (1..=count).collect();
        Self {
            clients: all.clone(),
            projects: all.clone(),
            jobs: all.clone(),
            invoices: all.into_iter().take(200).collect(),
        }
    }
}

fn client_row(n: usize) -> ClientRow {
    let base = client();
    ClientRow {
        id: ClientId(key(1, n)),
        code: format!("CL-{n:03}"),
        kind: base.kind,
        name: rec(n),
        company: None,
        country: base.country,
        archived: false,
        revision: 1,
    }
}

fn project_line(n: usize) -> ProjectLine {
    let base = project();
    ProjectLine {
        row: ProjectRow {
            id: ProjectId(key(2, n)),
            code: format!("PJ-{n:03}"),
            name: rec(n),
            client: base.client,
            deadline_at: None,
            status: base.status,
            revision: 1,
        },
        client_name: "Aster".to_owned(),
    }
}

fn job_line(n: usize) -> Listed {
    let base = job();
    Listed {
        row: JobRow {
            id: JobId(key(3, n)),
            code: format!("JB-{n:03}"),
            name: rec(n),
            client: base.client,
            project: None,
            deadline_at: base.deadline_at,
            status: base.status,
            total: eur("100.00"),
            revision: 1,
            billing: JobBilling::Unbilled,
        },
        client: "Aster".to_owned(),
    }
}

fn invoice_row(n: usize) -> InvoiceRow {
    let number = format!("2026-{n:04}");
    InvoiceRow {
        id: reference(RecordKind::Invoice, n as u8, &number),
        client: ClientId(id(1)),
        client_name: rec(n),
        status: DocumentStatus::Issued,
        settlement: None,
        overdue: false,
        currency: "EUR".to_owned(),
        issue_on: None,
        due_on: None,
        total: Some(eur("100.00")),
        outstanding: Some(eur("100.00")),
        flags: Vec::new(),
        revision: 1,
    }
}

/// The whole window over [`Rows`]: the lists answer from them, and every other
/// request is answered by the shared world of the acceptance harness.
struct Rig {
    window: Window,
    rows: Rows,
    /// What the operating system reports, as the raw input of every frame.
    system: Option<egui::Theme>,
    /// Who answers `SetTheme`.
    themes: ThemeStore,
    /// The records carry the user text of `NAME` and `NOTES`.
    user_text: bool,
}

/// The store a theme choice is written to.
enum ThemeStore {
    /// Accepts every choice.
    Scripted,
    /// The profile registry of the local backend.
    #[cfg(target_os = "linux")]
    Real(wl_backend_local::GuiBackend),
    /// Refuses every choice, as the registry does while it is locked.
    Refused(BackendError),
}

impl Rig {
    /// Scrolls the list under the pointer until the row is drawn, as a mouse
    /// does, and returns its rectangle.
    fn scroll_to(&mut self, place: &dyn Fn(&Rig) -> Option<egui::Rect>) -> egui::Rect {
        let middle = egui::pos2(self.window.canvas.x * 0.6, self.window.canvas.y * 0.7);
        self.frame(vec![egui::Event::PointerMoved(middle)]);
        for _ in 0..200 {
            if let Some(rect) = place(self)
                && rect.bottom() < self.window.canvas.y - 40.0
            {
                return rect;
            }
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -240.0),
                modifiers: NONE,
            };
            self.frame(vec![wheel]);
            self.settle();
        }
        panic!("the row never comes into view");
    }

    /// A double click opens the row (FR-ux-02). The row is looked for again
    /// before each click: a focused row scrolls into view.
    fn open_row(&mut self, place: &dyn Fn(&Rig) -> Option<egui::Rect>) {
        for _ in 0..2 {
            let at = place(self)
                .expect("the row is drawn before a click")
                .center();
            self.click(at);
        }
    }

    fn click(&mut self, at: egui::Pos2) {
        for pressed in [true, false] {
            let button = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(at), button]);
        }
        self.settle();
    }

    fn open(language: Language, size: Size, count: usize) -> Self {
        let mut window = Window::open(language, 1.0, size);
        window.world.backed = true;
        Self {
            window,
            rows: Rows::new(count),
            system: None,
            themes: ThemeStore::Scripted,
            user_text: false,
        }
    }

    /// A window that starts on a profile whose stored theme is `theme`: the
    /// first frame drawn is the first ready one.
    fn start(language: Language, theme: Option<ThemeMode>, themes: ThemeStore) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let (command_tx, commands) = mpsc::channel();
        let (events, event_rx) = mpsc::channel();
        let app = App::headless(&ctx, command_tx, event_rx);
        let status = DatasetStatus {
            state: DatasetState::Ready { schema: 3 },
            supported_schema: 3,
            app_version: "0.0.0-test".to_owned(),
            synthetic: true,
            last_verified_backup: None,
            pre_upgrade_backup: None,
        };
        let loaded = Event::Loaded {
            generation: 0,
            language: Some(language),
            format_region: None,
            theme,
            status: Ok(status),
        };
        events.send(loaded).expect("the window listens");
        let world = World {
            mode: WorkflowMode::Mixed,
            created: Vec::new(),
            finance: Finance::new(),
            held: false,
            backed: true,
            log: Vec::new(),
        };
        let window = Window {
            ctx,
            app,
            commands,
            events,
            world,
            scale: 1.0,
            language,
            canvas: Size::Wide.dims(),
            tree: None,
            viewport_commands: Vec::new(),
            shapes: Vec::new(),
            ring_required: false,
            repaint_now: false,
        };
        Self {
            window,
            rows: Rows::new(3),
            system: None,
            themes,
            user_text: false,
        }
    }

    fn is_dark(&self) -> bool {
        self.window.ctx.style().visuals.dark_mode
    }

    fn answer(&mut self, command: Command) -> Option<Event> {
        let search = |text: &Option<SearchText>, name: &str| {
            text.as_ref()
                .is_none_or(|text| name.to_lowercase().contains(&text.as_str().to_lowercase()))
        };
        let rows = &self.rows;
        Some(match command {
            Command::Clients(tag, clients::worker::Request::List(query, _)) => {
                let wanted = query.search.unwrap_or_default().to_lowercase();
                let lines = rows.clients.iter().map(|n| client_row(*n));
                let lines = lines.filter(|row| row.name.to_lowercase().contains(&wanted));
                let reply = clients::worker::Reply::Clients(page(lines.collect()));
                Event::Clients(tag, Ok(reply))
            }
            Command::Clients(tag, clients::worker::Request::Client(_)) if self.user_text => {
                let mut view = client();
                view.name = NAME.to_owned();
                view.notes = Some(NOTES.to_owned());
                Event::Clients(tag, Ok(clients::worker::Reply::Client(Box::new(view))))
            }
            Command::Jobs(tag, jobs::worker::Request::Record(_)) if self.user_text => {
                let mut view = job();
                view.name = NAME.to_owned();
                view.work_notes = Some(NOTES.to_owned());
                let record = jobs::worker::Record {
                    job: view,
                    client: "Aster".to_owned(),
                    project: None,
                    contact: None,
                };
                Event::Jobs(tag, Ok(jobs::worker::Reply::Record(Box::new(record))))
            }
            Command::Projects(tag, projects::worker::Request::List(..)) => {
                let lines = rows.projects.iter().map(|n| project_line(*n));
                let reply = projects::worker::Reply::Projects(page(lines.collect()));
                Event::Projects(tag, Ok(reply))
            }
            Command::Jobs(tag, jobs::worker::Request::List { query, .. }) => {
                let lines = rows.jobs.iter().map(|n| job_line(*n));
                let lines = lines.filter(|line| search(&query.search, &line.row.name));
                let reply = jobs::worker::Reply::Page(page(lines.collect()));
                Event::Jobs(tag, Ok(reply))
            }
            Command::Invoices(tag, invoices::worker::Request::List { query, .. }) => {
                let lines = rows.invoices.iter().map(|n| invoice_row(*n));
                let lines = lines.filter(|row| search(&query.search, &row.client_name));
                let reply = invoices::worker::Reply::Page(page(lines.collect()));
                Event::Invoices(tag, Ok(reply))
            }
            Command::SetTheme(mode) => {
                let stored = match &self.themes {
                    ThemeStore::Scripted => Ok(()),
                    #[cfg(target_os = "linux")]
                    ThemeStore::Real(backend) => backend.set_theme(mode).map_err(Failure::from),
                    ThemeStore::Refused(error) => Err(Failure::from(*error)),
                };
                Event::Preference(Preference::Theme(mode, stored))
            }
            other => return self.window.world.answer(other),
        })
    }

    /// One frame as the window draws it, with the system theme of the rig.
    fn frame(&mut self, events: Vec<egui::Event>) {
        let w = &mut self.window;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, w.canvas)),
            modifiers: events
                .iter()
                .find_map(|event| match event {
                    egui::Event::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default(),
            events,
            system_theme: self.system,
            ..Default::default()
        };
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.native_pixels_per_point = Some(w.scale);
        w.ctx.data_mut(|data| {
            for panel in ["modules", "module-rail"] {
                data.remove::<egui::containers::panel::PanelState>(egui::Id::new(panel));
            }
        });
        let app = &mut w.app;
        let mut output = w.ctx.run(input, |ctx| app.draw(ctx));
        w.tree = output.platform_output.accesskit_update.take();
        w.shapes = std::mem::take(&mut output.shapes);
        if let Some(root) = output.viewport_output.remove(&egui::ViewportId::ROOT) {
            w.repaint_now = root.repaint_delay.is_zero();
        }
    }

    /// Frames until every request is answered and the layout is still.
    fn settle(&mut self) {
        for _ in 0..20 {
            for drawn in 0..60 {
                if drawn >= 3 && !self.window.repaint_now {
                    break;
                }
                self.frame(Vec::new());
            }
            self.window.app.settle_jobs();
            let asked: Vec<_> = self.window.commands.try_iter().collect();
            let mut answered = false;
            for command in asked {
                if let Some(event) = self.answer(command) {
                    self.window.events.send(event).expect("the window listens");
                    answered = true;
                }
            }
            if !answered {
                return;
            }
        }
        panic!("the window never stops asking");
    }

    /// Animations (a scroll to a row) need frames without a request.
    fn rest(&mut self) {
        for _ in 0..30 {
            self.frame(Vec::new());
        }
        self.settle();
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event]);
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.to_owned())]);
        self.settle();
    }

    fn show(&mut self, route: Route) {
        self.window.app.leave(crate::shell::Leave::To(route));
        self.settle();
        assert_eq!(self.window.app.shell.routes.current(), route);
    }

    fn dark(&mut self, dark: bool) {
        let mode = if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        palette::apply_theme(&self.window.ctx, mode);
        self.rest();
        assert_eq!(self.window.ctx.style().visuals.dark_mode, dark);
    }

    // What the screen reader is told.

    fn nodes(&self) -> Vec<(accesskit::NodeId, accesskit::Node)> {
        self.window.tree().nodes.clone()
    }

    fn focused(&self) -> String {
        self.window.focused()
    }

    fn focused_is_grid(&self) -> bool {
        let tree = self.window.tree();
        let found = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        found.is_some_and(|(_, node)| node.role() == accesskit::Role::Grid)
    }

    /// The row the focused grid keeps as its active descendant.
    fn cursor(&self) -> Option<String> {
        let tree = self.window.tree();
        let (_, grid) = tree.nodes.iter().find(|(id, _)| *id == tree.focus)?;
        let cursor = grid.active_descendant()?;
        let (_, row) = tree.nodes.iter().find(|(id, _)| *id == cursor)?;
        Some(self.window.name_of(row))
    }

    /// The names of the rows the tree reports as selected.
    fn selected(&self) -> Vec<String> {
        let rows = self.nodes();
        // A core grid reports its rows as rows; the grid view of Jobs and
        // Invoices reports each row as a button that is pressed when selected.
        let chosen = |node: &accesskit::Node| match node.role() {
            accesskit::Role::Row => node.is_selected() == Some(true),
            accesskit::Role::Button => node.toggled() == Some(accesskit::Toggled::True),
            _ => false,
        };
        let selected = rows.iter().filter(|(_, node)| chosen(node));
        selected
            .map(|(_, node)| self.window.name_of(node))
            .collect()
    }

    /// Moves the focus to the grid row whose name holds `name`: by Tab for a
    /// list whose rows are stops, by Home and ArrowDown for a core grid.
    fn focus_row(&mut self, name: &str) {
        for _ in 0..250 {
            let focused = self.focused();
            if focused.contains(name) {
                return;
            }
            if self.focused_is_grid() && self.walk_grid_to(name) {
                return;
            }
            self.key(egui::Key::Tab, NONE);
        }
        panic!(
            "Tab never reaches {name:?}; the focus is on {:?}",
            self.focused()
        );
    }

    fn walk_grid_to(&mut self, name: &str) -> bool {
        self.key(egui::Key::Home, NONE);
        let mut last = None;
        for _ in 0..CAP {
            let Some(row) = self.cursor() else {
                return false;
            };
            if row.contains(name) {
                return true;
            }
            if last.as_ref() == Some(&row) {
                return false;
            }
            last = Some(row);
            self.key(egui::Key::ArrowDown, NONE);
        }
        false
    }

    /// Moves the focus to the control with this name by Tab alone.
    fn tab_to(&mut self, name: &str) {
        for _ in 0..120 {
            if self.focused() == name {
                return;
            }
            self.key(egui::Key::Tab, NONE);
        }
        panic!(
            "Tab never reaches {name:?}; the focus is on {:?}",
            self.focused()
        );
    }

    /// Clicks the control with this role and name, as a pointer does.
    fn click_named(&mut self, name: &str, role: accesskit::Role) {
        let nodes = self.nodes();
        let found = nodes
            .iter()
            .filter(|(_, node)| node.role() == role && self.window.name_of(node) == name);
        let bounds = found.filter_map(|(_, node)| node.bounds()).next();
        let b = bounds.unwrap_or_else(|| panic!("no {role:?} named {name:?} is on screen"));
        self.click(egui::pos2(
            ((b.x0 + b.x1) / 2.0) as f32,
            ((b.y0 + b.y1) / 2.0) as f32,
        ));
        self.rest();
    }

    /// The Preferences page of Settings.
    fn open_preferences(&mut self) {
        self.show(Route::Settings);
        let open = self.tr("settings.preferences.open");
        self.click_named(&open, accesskit::Role::Button);
    }

    fn choose_theme(&mut self, option: &'static str) {
        let (row, option) = (self.tr("settings.preferences.theme"), self.tr(option));
        self.click_named(&row, accesskit::Role::ComboBox);
        self.click_named(&option, accesskit::Role::Button);
    }

    fn press(&mut self, name: &str) {
        self.tab_to(name);
        self.key(egui::Key::Space, NONE);
    }

    fn texts(&self) -> Vec<String> {
        self.window.texts()
    }

    fn tr(&self, context: &'static str) -> String {
        self.window.tr(context)
    }

    /// The rectangle of a drawn row.
    fn row_rect(&self, salt: &str, record: &impl std::hash::Hash) -> Option<egui::Rect> {
        let found = self.window.ctx.read_response(row_id(salt, record));
        found.map(|response| response.rect)
    }

    fn hover(&mut self, at: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(Vec::new());
    }
}

// What a frame painted.

/// A shape of the frame reduced to what the canon states describe.
#[derive(Clone, Debug)]
struct Painted {
    rect: egui::Rect,
    fill: egui::Color32,
    stroke: egui::Stroke,
    text: Option<(String, egui::Color32)>,
    /// The colour of an open line: the stroke of a check mark.
    line: Option<egui::Color32>,
}

fn flatten(shape: &egui::Shape, found: &mut Vec<Painted>) {
    let mut painted = Painted {
        rect: shape.visual_bounding_rect(),
        fill: egui::Color32::TRANSPARENT,
        stroke: egui::Stroke::NONE,
        text: None,
        line: None,
    };
    match shape {
        egui::Shape::Vec(shapes) => return shapes.iter().for_each(|shape| flatten(shape, found)),
        egui::Shape::Rect(rect) => {
            painted.rect = rect.rect;
            painted.fill = rect.fill;
            painted.stroke = rect.stroke;
        }
        egui::Shape::Text(text) => {
            let format = text.galley.job.sections.first().map(|s| s.format.color);
            let colour = text
                .override_text_color
                .or(format)
                .filter(|colour| *colour != egui::Color32::PLACEHOLDER)
                .unwrap_or(text.fallback_color);
            painted.text = Some((text.galley.text().to_owned(), colour));
        }
        egui::Shape::Path(path) if !path.closed => {
            if let egui::epaint::ColorMode::Solid(colour) = path.stroke.color {
                painted.line = Some(colour);
            }
        }
        _ => return,
    }
    found.push(painted);
}

/// The shapes drawn inside `row`, in paint order.
fn inside(shapes: &[egui::epaint::ClippedShape], row: egui::Rect) -> Vec<Painted> {
    let mut found = Vec::new();
    for clipped in shapes {
        flatten(&clipped.shape, &mut found);
    }
    found.retain(|painted| {
        row.contains(painted.rect.center()) && painted.rect.height() <= row.height()
    });
    found
}

fn role(of: ColorRole, dark: bool) -> egui::Color32 {
    Role::of_role(of).of(dark)
}

/// The full-strength selection fill.
fn has_fill(shapes: &[Painted], dark: bool) -> bool {
    shapes
        .iter()
        .any(|s| s.fill == role(ColorRole::Selection, dark))
}

/// The 3 pt accent marker on the left edge.
fn has_marker(shapes: &[Painted], row: egui::Rect, dark: bool) -> bool {
    shapes.iter().any(|s| {
        s.fill == role(ColorRole::Accent, dark)
            && s.rect.width() == 3.0
            && s.rect.left() == row.left()
            && s.rect.height() == row.height()
    })
}

/// A check box mark or the check glyph in the lead column.
fn has_check(shapes: &[Painted], row: egui::Rect, dark: bool) -> bool {
    let accent = role(ColorRole::Accent, dark);
    shapes.iter().any(|s| {
        let leading = s.rect.center().x < row.left() + 36.0;
        let glyph = s
            .text
            .as_ref()
            .is_some_and(|(text, colour)| text == "\u{2713}" && *colour == accent);
        leading && (glyph || s.line == Some(accent))
    })
}

/// Whether the last shape of the row is the 2 pt focus outline.
fn outline_last(shapes: &[Painted], row: egui::Rect, dark: bool) -> bool {
    let wanted = egui::Stroke::new(palette::FOCUS_WIDTH, role(ColorRole::Focus, dark));
    shapes
        .last()
        .is_some_and(|last| last.stroke == wanted && last.rect == row.shrink(1.0))
}

/// Whether the hover tint is painted after the fill and before the marker.
fn tint_between_fill_and_marker(
    rig: &Rig,
    shapes: &[Painted],
    row: egui::Rect,
    dark: bool,
) -> bool {
    let tint = rig
        .window
        .ctx
        .style_of(rig.window.ctx.theme())
        .visuals
        .widgets
        .hovered
        .weak_bg_fill
        .gamma_multiply(0.5);
    let at = |wanted: &dyn Fn(&Painted) -> bool| shapes.iter().position(wanted);
    let fill = at(&|s| s.fill == role(ColorRole::Selection, dark));
    let hover = at(&|s| s.fill == tint);
    let marker = at(&|s| {
        s.fill == role(ColorRole::Accent, dark)
            && s.rect.width() == 3.0
            && s.rect.left() == row.left()
    });
    matches!((fill, hover, marker), (Some(f), Some(h), Some(m)) if f < h && h < m)
}

// 1. The selected row of Clients and Jobs.

/// Selects the second client by keyboard and returns its name.
fn select_second_client(rig: &mut Rig) -> (String, ClientId) {
    let name = rec(2);
    rig.focus_row(&name);
    rig.key(egui::Key::Space, NONE);
    assert_eq!(rig.selected().len(), 1, "one row is selected");
    (name, ClientId(key(1, 2)))
}

fn clients_rig(dark: bool) -> (Rig, String, egui::Rect) {
    let mut rig = Rig::open(Language::En, Size::Wide, 3);
    rig.show(Route::Clients);
    rig.dark(dark);
    let (name, record) = select_second_client(&mut rig);
    rig.rest();
    let row = rig.row_rect("clients", &record).expect("the row is drawn");
    (rig, name, row)
}

fn row_shapes(rig: &mut Rig, row: egui::Rect) -> Vec<Painted> {
    rig.frame(Vec::new());
    inside(&rig.window.shapes, row)
}

#[test]
fn fr_01_a_selected_client_row_keeps_fill_marker_and_check_in_light_and_dark() {
    for dark in [false, true] {
        let (mut rig, _, row) = clients_rig(dark);
        // Selected, with the focus moved to another control.
        rig.key(egui::Key::Tab, NONE);
        assert!(!rig.focused_is_grid(), "the focus left the list");
        let shapes = row_shapes(&mut rig, row);
        let found = [
            has_fill(&shapes, dark),
            has_marker(&shapes, row, dark),
            has_check(&shapes, row, dark),
            outline_last(&shapes, row, dark),
        ];
        assert_eq!(found, [true, true, true, false], "selected, dark {dark}");
    }
}

#[test]
fn fr_02_a_focused_selected_client_row_keeps_the_state_and_ends_with_the_outline() {
    for dark in [false, true] {
        let (mut rig, name, row) = clients_rig(dark);
        // The focus is on the list after the keyboard selection.
        assert!(rig.focused_is_grid(), "the list has the focus");
        assert_eq!(
            rig.cursor().as_deref().map(|c| c.contains(&name)),
            Some(true)
        );
        let shapes = row_shapes(&mut rig, row);
        let found = [
            has_fill(&shapes, dark),
            has_marker(&shapes, row, dark),
            has_check(&shapes, row, dark),
            outline_last(&shapes, row, dark),
        ];
        assert_eq!(found, [true; 4], "focused, dark {dark}");
    }
}

#[test]
fn fr_02_a_hovered_focused_selected_client_row_paints_the_tint_between_fill_and_marker() {
    for dark in [false, true] {
        let (mut rig, _, row) = clients_rig(dark);
        rig.hover(row.center());
        let shapes = row_shapes(&mut rig, row);
        let found = [
            has_fill(&shapes, dark),
            has_marker(&shapes, row, dark),
            has_check(&shapes, row, dark),
            outline_last(&shapes, row, dark),
            tint_between_fill_and_marker(&rig, &shapes, row, dark),
        ];
        assert_eq!(found, [true; 5], "hovered, dark {dark}");
    }
}

#[test]
fn fr_01_the_other_client_rows_show_no_selection_state() {
    let (mut rig, _, _) = clients_rig(false);
    let other = rig
        .row_rect("clients", &ClientId(key(1, 3)))
        .expect("a row");
    let shapes = row_shapes(&mut rig, other);
    assert!(!has_fill(&shapes, false) && !has_marker(&shapes, other, false));
}

#[test]
fn fr_01_five_hundred_selected_jobs_keep_marker_and_check() {
    for dark in [false, true] {
        let mut rig = Rig::open(Language::En, Size::Wide, CAP);
        rig.show(Route::Jobs);
        rig.dark(dark);
        let select_all = rig.tr("grid.select.all");
        rig.press(&select_all);
        rig.rest();
        let shown = rig.selected().len();
        assert!(shown >= 5, "{shown} rows selected");
        let bar = rig.texts().into_iter().find(|text| text.contains("500"));
        assert!(
            bar.is_some(),
            "no selection bar counts 500: {:?}",
            rig.texts()
        );
        let drawn: Vec<(usize, egui::Rect)> = (1..=CAP)
            .filter_map(|n| Some((n, rig.row_rect("jobs", &JobId(key(3, n)))?)))
            .collect();
        assert!(drawn.len() >= 5, "{} rows drawn", drawn.len());
        // The last drawn row may be cut by the viewport.
        for (n, row) in &drawn[..drawn.len() - 1] {
            let shapes = row_shapes(&mut rig, *row);
            assert!(
                has_marker(&shapes, *row, dark),
                "marker of row {n}, dark {dark}"
            );
            assert!(
                has_check(&shapes, *row, dark),
                "check of row {n}, dark {dark}"
            );
            assert!(has_fill(&shapes, dark), "fill of row {n}, dark {dark}");
        }
    }
}

// 3. Back restores filter, selection and scroll.

/// Where a row is on the screen, if it is drawn.
type Place = Box<dyn Fn(&Rig) -> Option<egui::Rect>>;

/// One list of the window and how to drive it.
struct Listing {
    route: Route,
    /// The salt of its rows.
    salt: &'static str,
    /// What the button back to the list is called.
    back: &'static str,
    /// Types the filter into the window and returns what the model keeps.
    filter: fn(&mut Rig),
    kept: fn(&Rig) -> String,
    id: fn(usize) -> Place,
    remove: fn(&mut Rig, usize),
}

fn type_search(rig: &mut Rig) {
    rig.key(egui::Key::F, egui::Modifiers::COMMAND);
    rig.type_text("Rec");
    rig.key(egui::Key::Enter, NONE);
}

fn listings() -> Vec<(&'static str, Listing)> {
    vec![
        (
            "clients",
            Listing {
                route: Route::Clients,
                salt: "clients",
                back: "Back to the list",
                filter: type_search,
                kept: |rig| rig.window.app.shell.features.clients.filter.search.clone(),
                id: |n| Box::new(move |rig| rig.row_rect("clients", &ClientId(key(1, n)))),
                remove: |rig, n| rig.rows.clients.retain(|row| *row != n),
            },
        ),
        (
            "projects",
            Listing {
                route: Route::Projects,
                salt: "projects",
                back: "Back to the list",
                filter: |rig| {
                    // The list of projects filters by status, not by text.
                    let model = &mut rig.window.app.shell.features.projects;
                    model.filter = Some(WorkStatus::Open);
                    model.invalidate();
                    rig.settle();
                },
                kept: |rig| format!("{:?}", rig.window.app.shell.features.projects.filter),
                id: |n| Box::new(move |rig| rig.row_rect("projects", &ProjectId(key(2, n)))),
                remove: |rig, n| rig.rows.projects.retain(|row| *row != n),
            },
        ),
        (
            "jobs",
            Listing {
                route: Route::Jobs,
                salt: "jobs",
                back: "Back to jobs",
                filter: type_search,
                kept: |rig| rig.window.app.shell.features.jobs.browse.search.clone(),
                id: |n| Box::new(move |rig| rig.row_rect("jobs", &JobId(key(3, n)))),
                remove: |rig, n| rig.rows.jobs.retain(|row| *row != n),
            },
        ),
        (
            "invoices",
            Listing {
                route: Route::Invoices,
                salt: "invoices",
                back: "Back to invoices",
                filter: type_search,
                kept: |rig| rig.window.app.shell.features.invoices.search_text.clone(),
                id: |n| {
                    Box::new(move |rig| {
                        let record =
                            reference(RecordKind::Invoice, n as u8, &format!("2026-{n:04}"));
                        rig.row_rect("invoices", &record.id)
                    })
                },
                remove: |rig, n| rig.rows.invoices.retain(|row| *row != n),
            },
        ),
    ]
}

/// Where the row is inside the list: its top below the header, which does not
/// move with the scroll of the page around the list.
fn offset(rig: &Rig, place: &dyn Fn(&Rig) -> Option<egui::Rect>) -> Option<f32> {
    let (_, header) = headers(rig).into_iter().next()?;
    Some(place(rig)?.top() - header.y)
}

/// Opens the last row of a filtered list, comes back and says what stayed.
struct Trip {
    selected: Vec<String>,
    top_before: f32,
    top_after: f32,
    filter_before: String,
    filter_after: String,
}

fn open_last_and_back(rig: &mut Rig, listing: &Listing) -> Trip {
    rig.show(listing.route);
    (listing.filter)(rig);
    let filter_before = (listing.kept)(rig);
    let place = (listing.id)(MANY);
    let row = rig.scroll_to(&place);
    rig.rest();
    let row = place(rig).unwrap_or(row);
    rig.click(row.center());
    // The selection bar takes room from the list: look at the row again.
    rig.scroll_to(&place);
    rig.rest();
    let selected = rig.selected();
    let top_before = offset(rig, &place).unwrap_or_else(|| {
        panic!(
            "{}: the last row is not drawn after the click",
            listing.salt
        )
    });
    rig.open_row(&place);
    rig.rest();
    assert!(
        rig.texts().iter().any(|t| t == listing.back),
        "{:?}",
        rig.texts()
    );
    rig.press(listing.back);
    rig.rest();
    let top_after = offset(rig, &place).unwrap_or(f32::NAN);
    Trip {
        selected,
        top_before,
        top_after,
        filter_before,
        filter_after: (listing.kept)(rig),
    }
}

#[test]
fn fr_06_back_restores_filter_selection_and_scroll_on_the_four_lists() {
    for (name, listing) in listings() {
        let mut rig = Rig::open(Language::En, Size::Min, MANY);
        let trip = open_last_and_back(&mut rig, &listing);
        assert_eq!(trip.selected.len(), 1, "{name}: one row is selected");
        assert!(
            trip.selected[0].contains(&rec(MANY)),
            "{name}: {:?}",
            trip.selected
        );
        assert_eq!(
            rig.selected(),
            trip.selected,
            "{name}: the selection came back"
        );
        assert_eq!(trip.filter_after, trip.filter_before, "{name}: the filter");
        assert!(trip.top_before > 0.0, "{name}: the list is scrolled");
        assert!(
            (trip.top_after - trip.top_before).abs() < 1.0,
            "{name}: scroll {} then {}",
            trip.top_before,
            trip.top_after
        );
    }
}

#[test]
fn fr_06_back_after_the_record_was_removed_selects_nothing_and_shows_no_error() {
    for (name, listing) in listings() {
        let mut rig = Rig::open(Language::En, Size::Min, MANY);
        rig.show(listing.route);
        (listing.filter)(&mut rig);
        let kept = (listing.kept)(&rig);
        let last = rec(MANY);
        let place = (listing.id)(MANY);
        let row = rig.scroll_to(&place);
        rig.click(row.center());
        rig.scroll_to(&place);
        rig.rest();
        rig.open_row(&place);
        rig.rest();
        (listing.remove)(&mut rig, MANY);
        let features = &mut rig.window.app.shell.features;
        features.get(listing.route).expect("a module").invalidate();
        rig.press(listing.back);
        rig.rest();
        assert!(rig.selected().is_empty(), "{name}: {:?}", rig.selected());
        assert_eq!((listing.kept)(&rig), kept, "{name}: the filter stays");
        let retry = rig.tr("shell.state.retry");
        assert!(!rig.texts().contains(&retry), "{name}: an error is shown");
        assert!(
            !rig.texts().iter().any(|t| t.contains(&last)),
            "{name}: the row is gone"
        );
        let _ = listing.salt;
    }
}

// 2b. No list but Jobs and Invoices sorts.

/// The header cells of the list on the screen.
fn headers(rig: &Rig) -> Vec<(accesskit::Node, egui::Pos2)> {
    let nodes = rig.nodes();
    let found = nodes
        .into_iter()
        .filter(|(_, node)| node.role() == accesskit::Role::ColumnHeader);
    found
        .filter_map(|(_, node)| {
            let b = node.bounds()?;
            let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
            Some((node, at))
        })
        .collect()
}

/// The text a secondary click on the first header of the list brings up.
fn header_menu(rig: &mut Rig) -> Vec<String> {
    let before = rig.texts();
    let (_, at) = headers(rig).into_iter().next().expect("a header");
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: NONE,
        };
        rig.frame(vec![egui::Event::PointerMoved(at), button]);
    }
    rig.rest();
    rig.texts()
        .into_iter()
        .filter(|text| !before.contains(text))
        .collect()
}

fn says_sort(texts: &[String]) -> bool {
    let all = texts.join("\n").to_lowercase();
    ["sort", "ascending", "descending", "ordina", "crescente"]
        .iter()
        .any(|word| all.contains(word))
}

/// The routes whose lists are drawn by the query-free grid core and show a
/// header on the scripted records. The other migrated lists (Payments, Credit
/// notes, Refunds, Rates, Proposals, Accounts, Batch, Files, Templates) draw
/// no header over the scripted world; their own list tests cover them.
const CORE_LISTS: [Route; 6] = [
    Route::Clients,
    Route::Projects,
    Route::Quotes,
    Route::Prices,
    Route::Catalog,
    Route::Settings,
];

#[test]
fn fr_11_no_header_of_a_core_list_sorts_or_offers_a_sort() {
    for route in CORE_LISTS {
        let mut rig = Rig::open(Language::En, Size::Wide, 5);
        rig.show(route);
        let sorted = headers(&rig)
            .iter()
            .filter(|(node, _)| node.sort_direction().is_some())
            .count();
        assert!(!headers(&rig).is_empty(), "{route:?}: no header");
        assert_eq!(sorted, 0, "{route:?}: a header carries a sort state");
        let menu = header_menu(&mut rig);
        assert!(!menu.is_empty(), "{route:?}: the header menu did not open");
        assert!(!says_sort(&menu), "{route:?}: {menu:?}");
    }
}

#[test]
fn fr_11_jobs_and_invoices_keep_their_sort_state_on_the_headers() {
    for route in [Route::Jobs, Route::Invoices] {
        let mut rig = Rig::open(Language::En, Size::Wide, 5);
        rig.show(route);
        let sorted = headers(&rig)
            .iter()
            .filter(|(node, _)| node.sort_direction().is_some())
            .count();
        assert!(sorted >= 1, "{route:?}: no header shows the sort");
    }
}

// 2a. The backend registry is the one of commit 22e3d4e.

/// Every operation code of `OperationId` at 22e3d4e, in declaration order. Plan B
/// adds no operation, no sort key and no filter (rule 9 of the plan).
const OPERATIONS_22E3D4E: [&str; 231] = [
    "session.check",
    "demo.read",
    "demo.increment",
    "client.list",
    "client.get",
    "contact.list",
    "contact.get",
    "history.list",
    "client.create",
    "client.update",
    "client.convert_prospect",
    "client.archive",
    "client.unarchive",
    "contact.create",
    "contact.update",
    "history.create",
    "history.update",
    "contact.archive",
    "contact.unarchive",
    "service_group.list",
    "service.list",
    "service.get",
    "unit.list",
    "ratio.list",
    "price.list",
    "price.get",
    "price.resolve",
    "price.preview_item",
    "service_group.create",
    "service_group.update",
    "service_group.archive",
    "service_group.unarchive",
    "service.create",
    "service.update",
    "service.archive",
    "service.unarchive",
    "unit.create",
    "unit.update",
    "unit.archive",
    "unit.unarchive",
    "ratio.create",
    "ratio.update",
    "ratio.archive",
    "price.create",
    "price.update",
    "price.archive",
    "price.unarchive",
    "price.copy_to_client",
    "workflow.get",
    "special_status.list",
    "project.list",
    "project.get",
    "job.list",
    "job.get",
    "quote.list",
    "quote.get",
    "workflow.set",
    "special_status.define",
    "special_status.update",
    "special_status.archive",
    "project.create",
    "project.update",
    "project.complete",
    "project.reopen",
    "project.cancel",
    "job.create",
    "job.update",
    "job.complete",
    "job.reopen",
    "job.reassign",
    "job.cancel",
    "quote.create",
    "quote.update",
    "quote.clone",
    "quote.decide",
    "quote.convert",
    "document.list",
    "document.get",
    "document.preview",
    "document.verify",
    "issuer.get",
    "template.list",
    "template.get",
    "template.resolve",
    "template.variables",
    "document.export_pdf",
    "document.export_bundle",
    "document.regenerate",
    "document.generate",
    "document.capture_facts",
    "document.open",
    "document.print",
    "file.open",
    "validator.status",
    "template.highlight",
    "template.check",
    "template.draft_file_get",
    "files.list",
    "file.get",
    "folders.get",
    "folder_template.list",
    "file_incident.list",
    "document.save_as",
    "template.export",
    "template.derive",
    "template.customize",
    "template.draft_file_put",
    "template.checkout",
    "template.reload",
    "template.promote",
    "template.discard_draft",
    "template.import",
    "legacy.catalogue",
    "legacy.map",
    "template.set_default",
    "issuer.save",
    "validator.set",
    "business_root.set",
    "folder_template.save",
    "folders.ensure",
    "folder.adopt",
    "files.associate",
    "files.rescan",
    "files.reconcile",
    "file.remove_reference",
    "file.set_backup_inclusion",
    "file.restore_working_copy",
    "file.delete",
    "relocation.cleanup",
    "relocation.run",
    "folders.bulk_rename",
    "files.recover",
    "files.sweep_orphans",
    "finance.today",
    "invoice.list",
    "invoice.get",
    "invoice.billable_jobs",
    "invoice.calculate",
    "credit_note.list",
    "credit_note.get",
    "payment.list",
    "payment.get",
    "refund.list",
    "refund.get",
    "settlement.get",
    "settlement.simulate",
    "account.get",
    "account.activity",
    "finance.summary",
    "finance.realized_fx",
    "finance.valuation",
    "fx_rate.list",
    "fx_rate.suggest",
    "batch.invoice_preview",
    "batch.payment_preview",
    "batch.get",
    "numbering.list",
    "finance.export",
    "invoice.create_draft",
    "invoice.update_draft",
    "invoice.discard_draft",
    "invoice.correct",
    "credit_note.create_draft",
    "credit_note.update_draft",
    "credit_note.discard_draft",
    "batch.invoice_commit",
    "invoice.issue",
    "invoice.void",
    "credit_note.void",
    "credit_note.issue",
    "payment.record",
    "refund.record",
    "payment.allocate",
    "refund.allocate",
    "payment.reverse",
    "refund.reverse",
    "adjustment.record",
    "settlement.reverse",
    "fx_rate.add",
    "fx_rate.supersede",
    "batch.payment_commit",
    "numbering.define",
    "numbering.update",
    "numbering.archive",
    "numbering.set_next",
    "settings.set_base_currency",
    "settings.get_base_currency",
    "finance.save_export",
    "proposal.simulate",
    "proposal.list",
    "proposal.get",
    "proposal.create",
    "proposal.approve",
    "proposal.reject",
    "proposal.execute",
    "view.list",
    "view.save",
    "view.rename",
    "view.delete",
    "search.records",
    "dashboard.get",
    "calendar.range",
    "reminder.list",
    "timer.get",
    "time_entry.list",
    "reminder.save",
    "reminder.dismiss",
    "timer.start",
    "timer.pause",
    "timer.resume",
    "timer.stop",
    "time_entry.correct",
    "timer.recover",
    "time_entry.apply",
    "search.rebuild",
    "kb.list",
    "kb.get",
    "kb.save",
    "kb.delete",
    "kb.resolve_conflict",
    "kb.attach",
    "export.records",
    "import.dry_run",
    "import.get",
    "import.run",
    "migration.inventory",
    "migration.dry_run",
    "migration.report",
    "migration.stage",
    "migration.signoff",
    "migration.abandon",
];

const JOB_SORT_KEYS_22E3D4E: [&str; 7] = [
    "Code",
    "Name",
    "Client",
    "Status",
    "AssignedAt",
    "DeadlineAt",
    "Amount",
];

const INVOICE_SORT_KEYS_22E3D4E: [&str; 6] =
    ["Number", "IssueOn", "DueOn", "Client", "Total", "Status"];

/// Every variant, named by a match that stops compiling when one is added.
fn job_sort_keys() -> Vec<&'static str> {
    use JobSortKey::*;
    [Code, Name, Client, Status, AssignedAt, DeadlineAt, Amount]
        .into_iter()
        .map(|key| match key {
            Code => "Code",
            Name => "Name",
            Client => "Client",
            Status => "Status",
            AssignedAt => "AssignedAt",
            DeadlineAt => "DeadlineAt",
            Amount => "Amount",
        })
        .collect()
}

fn invoice_sort_keys() -> Vec<&'static str> {
    use InvoiceSortKey::*;
    [Number, IssueOn, DueOn, Client, Total, Status]
        .into_iter()
        .map(|key| match key {
            Number => "Number",
            IssueOn => "IssueOn",
            DueOn => "DueOn",
            Client => "Client",
            Total => "Total",
            Status => "Status",
        })
        .collect()
}

#[test]
fn nfr_09_the_operation_list_is_the_one_of_22e3d4e() {
    let now: Vec<&str> = OperationId::ALL
        .iter()
        .map(|operation| operation.code())
        .collect();
    assert_eq!(now, OPERATIONS_22E3D4E);
}

#[test]
fn nfr_09_the_sort_keys_of_the_backend_are_the_ones_of_22e3d4e() {
    assert_eq!(job_sort_keys(), JOB_SORT_KEYS_22E3D4E);
    assert_eq!(invoice_sort_keys(), INVOICE_SORT_KEYS_22E3D4E);
}

// 4. The theme round trip on the profile registry (FR-34, FR-35, NFR-10).

#[cfg(target_os = "linux")]
const CHILD: &str = "WL_PLAN_B_CHILD";
#[cfg(target_os = "linux")]
const PROFILE: &str = "plan-b-theme";

/// Runs `body` in a child of this test binary whose data directory is its own,
/// so that the profile registry of the developer is never touched.
#[cfg(target_os = "linux")]
fn isolated(test: &str, body: impl FnOnce()) {
    if std::env::var_os(CHILD).is_some() {
        return body();
    }
    let work = std::env::temp_dir().join(format!("wl-plan-b-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("a scratch directory");
    let status = std::process::Command::new(std::env::current_exe().expect("this binary"))
        .args([
            "--exact",
            &format!("acceptance_plan_b_tests::{test}"),
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("XDG_DATA_HOME", work.join("data"))
        .status()
        .expect("the child runs");
    let _ = std::fs::remove_dir_all(&work);
    assert!(status.success(), "{test} failed in its child process");
}

#[cfg(target_os = "linux")]
fn profile() -> wl_backend_local::GuiBackend {
    wl_backend_local::GuiBackend::open_profile(PROFILE).expect("the profile opens")
}

/// Every file with this name below the data directory of the child.
#[cfg(target_os = "linux")]
fn stored(name: &str) -> Vec<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, name: &str, found: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, name, found);
            } else if path.file_name().is_some_and(|file| file == name) {
                found.push(path);
            }
        }
    }
    let root = std::env::var_os("XDG_DATA_HOME").expect("the child has its own data directory");
    let mut found = Vec::new();
    walk(std::path::Path::new(&root), name, &mut found);
    found
}

/// A failure line of a page starts with this mark.
#[cfg(target_os = "linux")]
fn shows_failure(rig: &Rig) -> bool {
    rig.texts().iter().any(|text| text.contains('\u{26a0}'))
}

#[cfg(target_os = "linux")]
#[test]
fn fr_35_a_dark_theme_set_on_the_page_is_the_first_ready_frame_after_a_restart() {
    isolated(
        "fr_35_a_dark_theme_set_on_the_page_is_the_first_ready_frame_after_a_restart",
        || {
            let first = profile();
            let mut rig = Rig::start(Language::En, first.theme().ok(), ThemeStore::Real(first));
            rig.system = Some(egui::Theme::Light);
            rig.settle();
            assert!(!rig.is_dark(), "a fresh profile follows the light system");
            rig.open_preferences();
            rig.choose_theme("settings.preferences.theme.dark");
            assert!(rig.is_dark(), "the acknowledged choice is applied");
            drop(rig);

            // The same profile, a new process of the application.
            let second = profile();
            assert_eq!(second.theme(), Ok(ThemeMode::Dark));
            let mut restarted =
                Rig::start(Language::En, second.theme().ok(), ThemeStore::Real(second));
            restarted.system = Some(egui::Theme::Light);
            restarted.frame(Vec::new());
            assert!(restarted.is_dark(), "the first ready frame is light");
        },
    );
}

#[test]
fn fr_34_a_locked_registry_keeps_the_old_theme_and_shows_the_failure() {
    let busy = ThemeStore::Refused(BackendError::Busy);
    let mut rig = Rig::start(Language::En, Some(ThemeMode::Light), busy);
    rig.system = Some(egui::Theme::Dark);
    rig.settle();
    assert!(!rig.is_dark(), "Light stays light under a dark system");
    rig.open_preferences();
    rig.choose_theme("settings.preferences.theme.dark");
    assert!(!rig.is_dark(), "a refused choice is not applied");
    let failed = rig.tr("settings.preferences.failed");
    assert!(
        rig.texts().iter().any(|text| text.contains(&failed)),
        "{:?}",
        rig.texts()
    );
    let light = rig.tr("settings.preferences.theme.light");
    assert!(
        rig.texts().contains(&light),
        "the control shows the old theme"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn nfr_10_a_damaged_business_store_leaves_the_preferences_readable() {
    isolated(
        "nfr_10_a_damaged_business_store_leaves_the_preferences_readable",
        || {
            let gui = profile();
            gui.create_dataset(UserConfirmed::by_owner())
                .expect("a dataset");
            gui.set_theme(ThemeMode::Dark).expect("the theme is stored");
            let stores = stored("business.sqlite");
            assert!(!stores.is_empty(), "the dataset has a business store");
            for store in stores {
                std::fs::write(store, b"not a database").expect("the store is damaged");
            }

            let again = profile();
            assert_eq!(again.theme(), Ok(ThemeMode::Dark));
            let mut rig = Rig::start(Language::En, again.theme().ok(), ThemeStore::Real(again));
            rig.system = Some(egui::Theme::Light);
            rig.settle();
            rig.open_preferences();
            let (theme, language) = (
                rig.tr("settings.preferences.theme"),
                rig.tr("settings.preferences.language"),
            );
            let texts = rig.texts();
            assert!(
                texts.contains(&theme) && texts.contains(&language),
                "{texts:?}"
            );
            assert!(rig.is_dark() && !shows_failure(&rig), "{texts:?}");
        },
    );
}

#[cfg(target_os = "linux")]
#[test]
fn nfr_10_an_unreadable_registry_starts_on_the_system_theme_without_a_banner() {
    isolated(
        "nfr_10_an_unreadable_registry_starts_on_the_system_theme_without_a_banner",
        || {
            let gui = profile();
            gui.set_theme(ThemeMode::Dark)
                .expect("the registry is written");
            let registries = stored("profile.sqlite");
            assert!(!registries.is_empty(), "the profile has a registry");
            for registry in registries {
                std::fs::write(registry, b"not a database").expect("the registry is damaged");
            }

            // What the worker reports at start: a theme it cannot read is System.
            let theme = profile().theme();
            assert_eq!(theme, Ok(ThemeMode::System));
            let mut rig = Rig::start(Language::En, theme.ok(), ThemeStore::Scripted);
            rig.system = Some(egui::Theme::Dark);
            rig.frame(Vec::new());
            assert!(rig.is_dark(), "System follows the dark system");
            rig.settle();
            assert!(!shows_failure(&rig), "{:?}", rig.texts());
        },
    );
}

#[test]
fn fr_34_the_system_appearance_is_followed_only_while_system_is_chosen() {
    // (the stored theme, the dark appearances it shows under a light, a dark
    // and again a light system)
    let cases = [
        (ThemeMode::System, [false, true, false]),
        (ThemeMode::Light, [false, false, false]),
        (ThemeMode::Dark, [true, true, true]),
    ];
    for (mode, expected) in cases {
        let mut rig = Rig::start(Language::En, Some(mode), ThemeStore::Scripted);
        let mut shown = Vec::new();
        for system in [egui::Theme::Light, egui::Theme::Dark, egui::Theme::Light] {
            rig.system = Some(system);
            rig.frame(Vec::new());
            rig.frame(Vec::new());
            shown.push(rig.is_dark());
        }
        assert_eq!(shown, expected, "{mode:?}");
    }
}

// 6. User text with the retired Italian terms is shown as it was stored.

/// A client name and notes written by the user: the words the interface
/// stopped using for a Job (FR-29) are part of the data.
const NAME: &str = "Commessa Rossi";
const NOTES: &str = "Il cliente ha chiesto un incarico per la commessa di marzo.";

/// Whether the screen reader tree holds this exact text.
fn shows_exactly(rig: &Rig, text: &str) -> bool {
    rig.texts().iter().any(|shown| shown == text)
}

#[test]
fn nfr_12_a_client_record_shows_incarico_and_commessa_as_written() {
    let mut rig = Rig::open(Language::It, Size::Wide, 3);
    rig.user_text = true;
    rig.show(Route::Clients);
    let place = |rig: &Rig| rig.row_rect("clients", &ClientId(key(1, 2)));
    rig.open_row(&place);
    rig.rest();
    // The title of the record carries the name after the code.
    let title = format!("CL-1 \u{b7} {NAME}");
    assert!(shows_exactly(&rig, &title), "{:?}", rig.texts());
    assert!(shows_exactly(&rig, NOTES), "{:?}", rig.texts());
}

#[test]
fn nfr_12_a_job_record_shows_incarico_and_commessa_as_written() {
    let mut rig = Rig::open(Language::It, Size::Wide, 3);
    rig.user_text = true;
    rig.show(Route::Jobs);
    let place = |rig: &Rig| rig.row_rect("jobs", &JobId(key(3, 2)));
    rig.open_row(&place);
    rig.rest();
    let texts = rig.texts();
    assert!(texts.iter().any(|text| text.contains(NAME)), "{texts:?}");
    assert!(texts.iter().any(|text| text.contains(NOTES)), "{texts:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn nfr_12_the_store_returns_incarico_and_commessa_unchanged_after_a_restart() {
    isolated(
        "nfr_12_the_store_returns_incarico_and_commessa_unchanged_after_a_restart",
        || {
            let first = profile();
            first
                .create_dataset(UserConfirmed::by_owner())
                .expect("a dataset");
            let request = NewClient {
                kind: PartyKind::Client,
                name: NAME.to_owned(),
                company: None,
                salutation: None,
                address: None,
                country: None,
                website: None,
                application_info: None,
                vat_id: None,
                tax_code: None,
                categories: Vec::new(),
                notes: Some(NOTES.to_owned()),
                locale: None,
                emails: Vec::new(),
                phones: Vec::new(),
                currency: None,
                minimum_fee: None,
                invoice_threshold: None,
                invoice_period: None,
                payment_terms_days: None,
            };
            let created = first.create_client(&request, None).expect("a client").id;
            drop(first);

            let reopened = profile();
            let read = reopened.client(created).expect("the client is read");
            assert_eq!(
                (read.name.as_str(), read.notes.as_deref()),
                (NAME, Some(NOTES))
            );
        },
    );
}
