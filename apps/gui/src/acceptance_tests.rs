//! Headless acceptance of the M3 views in the whole window (FR-41 to FR-43,
//! NFR-05, NFR-06): the minimum window at 100 % and 200 % OS scaling in Italian
//! and English, keyboard only. Screen-reader and visual sessions are not
//! covered here and are reported as not run (OQ-40).

use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, accesskit};
use wl_backend_api::input::{ForLanguage, RegionalFormat, parse_decimal};
use wl_backend_api::*;

use crate::app::App;
use crate::features::{catalog, clients, jobs, prices, projects, quotes, settings};
use crate::shell::{Leave, Route};
use crate::worker::{Command, Event};

/// The minimum window, in logical points. OS scaling changes only the pixels
/// per point (canon 2.4).
const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 640.0;
const SCALES: [f32; 2] = [1.0, 2.0];
const LANGUAGES: [Language; 2] = [Language::It, Language::En];

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn coded<T>(value: T, code: &str) -> Coded<T> {
    Coded {
        value: Some(value),
        code: code.to_owned(),
        needs_review: false,
    }
}

fn eur(amount: &str) -> Amount {
    Amount {
        currency: "EUR".to_owned(),
        amount: amount.to_owned(),
    }
}

fn epoch() -> UtcTimestamp {
    UtcTimestamp::from_unix_millis(0).expect("a time")
}

fn page<T>(rows: Vec<T>) -> Page<T> {
    Page { rows, next: None }
}

fn pricing() -> PricingView {
    PricingView {
        mode: coded(PricingMode::PerUnit, "per_unit"),
        currency: "EUR".to_owned(),
        quantity: "12500".to_owned(),
        unit: Some(UnitSnapshot {
            id: UnitId(id(20)),
            kind: coded(UnitKind::Words, "words"),
            name: "word".to_owned(),
        }),
        conversion: None,
        rate: Some("0.085".to_owned()),
        price_source: coded(PriceSource::Client, "client"),
        price: None,
        minimum_fee_applied: None,
        total: eur("1062.50"),
    }
}

fn client() -> ClientView {
    ClientView {
        id: ClientId(id(1)),
        code: "CL-1".to_owned(),
        kind: coded(PartyKind::Client, "client"),
        name: "Aster".to_owned(),
        company: Some("Aster Studio Associato di Traduzione".to_owned()),
        salutation: None,
        address: Some("Via di prova 1".to_owned()),
        country: Some("IT".to_owned()),
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: Some("first\nsecond".to_owned()),
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: "EUR".to_owned(),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: Some(30),
        pm_contact: None,
        converted_at: None,
        archived_at: None,
        created_at: epoch(),
        revision: 1,
    }
}

fn job() -> JobView {
    JobView {
        id: JobId(id(5)),
        code: "JB-1".to_owned(),
        client: ClientId(id(1)),
        project: None,
        contact: None,
        name: "Manual".to_owned(),
        client_reference: None,
        po_number: Some("PO 7".to_owned()),
        service_group: None,
        service: None,
        pricing: pricing(),
        assigned_at: None,
        deadline_at: Some(CivilDateTime::parse("2026-12-31T18:00").expect("a time")),
        completed_at: None,
        cancelled_at: None,
        status: coded(WorkStatus::Open, "open"),
        work_notes: Some("first\nsecond".to_owned()),
        instructions: None,
        special_statuses: Vec::new(),
        origin: None,
        created_at: epoch(),
        revision: 3,
    }
}

fn project() -> ProjectView {
    ProjectView {
        id: ProjectId(id(2)),
        code: "PJ-1".to_owned(),
        client: ClientId(id(1)),
        name: "Website".to_owned(),
        description: None,
        start_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: coded(WorkStatus::Open, "open"),
        special_statuses: Vec::new(),
        origin_quote: None,
        created_at: epoch(),
        revision: 3,
    }
}

fn quote() -> QuoteView {
    QuoteView {
        id: QuoteId(id(6)),
        code: "QT-1".to_owned(),
        client: ClientId(id(1)),
        contact: None,
        title: "Brochure".to_owned(),
        currency: "EUR".to_owned(),
        status: coded(QuoteStatus::Accepted, "accepted"),
        requested_on: None,
        answered_on: None,
        notes: None,
        items: vec![QuoteItemView {
            id: QuoteItemId(id(7)),
            position: 1,
            name: "Translation".to_owned(),
            service_group: None,
            service: None,
            pricing: pricing(),
            notes: None,
        }],
        total: eur("1062.50"),
        conversion: None,
        cloned_from: None,
        created_at: epoch(),
        revision: 3,
    }
}

fn group() -> ServiceGroupView {
    ServiceGroupView {
        id: ServiceGroupId(id(30)),
        parent: None,
        name: "Editorial".to_owned(),
        archived_at: None,
        revision: 1,
    }
}

fn unit() -> UnitView {
    UnitView {
        id: UnitId(id(20)),
        kind: coded(UnitKind::Words, "words"),
        name: "word".to_owned(),
        archived_at: None,
        revision: 1,
    }
}

fn service() -> ServiceView {
    ServiceView {
        id: ServiceId(id(10)),
        group: ServiceGroupId(id(30)),
        name: "Translation".to_owned(),
        service_type: "DTP".to_owned(),
        source_language: None,
        target_language: None,
        archived_at: None,
        revision: 1,
    }
}

fn price() -> prices::model::PriceRow {
    prices::model::PriceRow {
        price: PriceView {
            id: PriceId(id(8)),
            client: None,
            service: ServiceId(id(10)),
            unit: UnitId(id(20)),
            currency: "EUR".to_owned(),
            unit_price: "1234.085".to_owned(),
            archived_at: None,
            revision: 3,
        },
        client_name: None,
    }
}

/// The scripted records behind the window.
struct World {
    mode: WorkflowMode,
    /// What the job form sent.
    created: Vec<NewJob>,
}

impl World {
    fn answer(&mut self, command: Command) -> Option<Event> {
        Some(match command {
            Command::Clients(tag, request) => Event::Clients(tag, Ok(self.clients(request)?)),
            Command::Catalog(tag, request) => Event::Catalog(tag, Ok(self.catalog(request)?)),
            Command::Prices(tag, request) => Event::Prices(tag, Ok(self.prices(request)?)),
            Command::Projects(tag, request) => Event::Projects(tag, Ok(self.projects(request)?)),
            Command::Jobs(tag, request) => Event::Jobs(tag, self.jobs(request)?),
            Command::Quotes(tag, request) => Event::Quotes(tag, Ok(self.quotes(request)?)),
            Command::Settings(tag, request) => Event::Settings(tag, Ok(self.settings(request)?)),
            _ => return None,
        })
    }

    fn clients(&self, request: clients::worker::Request) -> Option<clients::worker::Reply> {
        use clients::worker::{Reply, Request};
        let view = client();
        Some(match request {
            Request::List(..) => Reply::Clients(page(vec![ClientRow {
                id: view.id,
                code: view.code,
                kind: view.kind,
                name: view.name,
                company: view.company,
                country: view.country,
                archived: false,
                revision: 1,
            }])),
            Request::Client(_) => Reply::Client(Box::new(view)),
            Request::Contacts(..) | Request::Choices(..) => Reply::Contacts(page(Vec::new())),
            Request::History(..) => Reply::History(page(Vec::new())),
            _ => return None,
        })
    }

    fn catalog(&self, request: catalog::worker::Request) -> Option<catalog::worker::Reply> {
        use catalog::model::{Names, Record};
        use catalog::worker::{Reply, Request};
        Some(match request {
            Request::List { .. } => Reply::Page(page(vec![Record::Unit(unit())])),
            Request::Names => Reply::Names(Names {
                groups: vec![group()],
                units: vec![unit()],
            }),
            _ => return None,
        })
    }

    fn prices(&self, request: prices::worker::Request) -> Option<prices::worker::Reply> {
        use prices::model::Names;
        use prices::worker::{Reply, Request};
        Some(match request {
            Request::List { .. } => Reply::Page(page(vec![price()])),
            Request::Names => Reply::Names(Names {
                groups: vec![group()],
                services: vec![service()],
                units: vec![unit()],
            }),
            Request::Clients { .. } => Reply::Clients(page(Vec::new())),
            _ => return None,
        })
    }

    fn projects(&self, request: projects::worker::Request) -> Option<projects::worker::Reply> {
        use projects::worker::{ProjectLine, ProjectRecord, Reply, Request};
        let view = project();
        let client_name = "Aster".to_owned();
        Some(match request {
            Request::List(..) => Reply::Projects(page(vec![ProjectLine {
                row: ProjectRow {
                    id: view.id,
                    code: view.code,
                    name: view.name,
                    client: view.client,
                    deadline_at: None,
                    status: view.status,
                    revision: view.revision,
                },
                client_name,
            }])),
            Request::Project(_) => Reply::Project(Box::new(ProjectRecord { view, client_name })),
            Request::Jobs(..) => Reply::Jobs(page(Vec::new())),
            Request::Statuses => Reply::Statuses(Vec::new()),
            Request::Clients { .. } => {
                Reply::Clients(page(vec![(view.client, client_name, "CL-1".to_owned())]))
            }
            _ => return None,
        })
    }

    fn jobs(
        &mut self,
        request: jobs::worker::Request,
    ) -> Option<std::result::Result<jobs::worker::Reply, crate::messages::Failure>> {
        use jobs::worker::{Listed, Record, Reply, Request, Write};
        let view = job();
        Some(Ok(match request {
            Request::List { .. } => Reply::Page(page(vec![Listed {
                row: JobRow {
                    id: view.id,
                    code: view.code,
                    name: view.name,
                    client: view.client,
                    project: None,
                    deadline_at: view.deadline_at,
                    status: view.status,
                    total: view.pricing.total,
                    revision: view.revision,
                },
                client: "Aster".to_owned(),
            }])),
            Request::Record(_) => Reply::Record(Box::new(Record {
                job: view,
                client: "Aster".to_owned(),
                project: None,
                contact: None,
            })),
            Request::Clients { .. } => {
                Reply::Choices(page(vec![(id(1), "Aster".to_owned(), "CL-1".to_owned())]))
            }
            Request::Projects { .. } => {
                Reply::Choices(page(vec![(id(2), "Website".to_owned(), "PJ-1".to_owned())]))
            }
            Request::Contacts { .. } => Reply::Choices(page(Vec::new())),
            Request::Currency(_) => Reply::Currency("EUR".to_owned()),
            Request::Refs => Reply::Refs(Box::default()),
            Request::Units => Reply::Units(Box::default()),
            Request::Preview(_) => Reply::Preview(Box::new(pricing())),
            Request::Write(Write::Create(new)) => return Some(self.create(*new)),
            Request::Write(_) => return None,
        }))
    }

    /// The membership rules of the three modes, as the backend applies them.
    fn create(
        &mut self,
        new: NewJob,
    ) -> std::result::Result<jobs::worker::Reply, crate::messages::Failure> {
        let refused = match (self.mode, new.project) {
            (WorkflowMode::Project, None) => Some(RuleViolation::ModeRequiresProject),
            (WorkflowMode::Independent, Some(_)) => Some(RuleViolation::ModeForbidsProjectJob),
            _ => None,
        };
        if let Some(rule) = refused {
            return Err(BackendError::Rule(rule).into());
        }
        self.created.push(new);
        Ok(jobs::worker::Reply::Saved(JobId(id(5))))
    }

    fn quotes(&self, request: quotes::worker::Request) -> Option<quotes::worker::Reply> {
        use quotes::worker::{Listed, Record, Reply, Request};
        let view = quote();
        Some(match request {
            Request::List { .. } => Reply::Page(page(vec![Listed {
                row: QuoteRow {
                    id: view.id,
                    code: view.code,
                    title: view.title,
                    client: view.client,
                    status: view.status,
                    total: view.total,
                    revision: view.revision,
                },
                client: "Aster".to_owned(),
            }])),
            Request::Record(_) => Reply::Record(Box::new(Record {
                quote: view,
                client: "Aster".to_owned(),
                contact: None,
                project: None,
                jobs: Vec::new(),
                cloned_from: None,
            })),
            Request::Refs => Reply::Refs(Box::default()),
            Request::Units => Reply::Units(Box::default()),
            Request::Clients { .. } => {
                Reply::Choices(page(vec![(id(1), "Aster".to_owned(), "CL-1".to_owned())]))
            }
            Request::Contacts { .. } => Reply::Choices(page(Vec::new())),
            Request::Currency(_) => Reply::Currency("EUR".to_owned()),
            Request::Preview(_) => Reply::Preview(Box::new(pricing())),
            Request::Workflow => Reply::Workflow(coded(self.mode, "mode")),
            Request::Write(_) => return None,
        })
    }

    fn settings(&self, request: settings::worker::Request) -> Option<settings::worker::Reply> {
        use settings::worker::{Reply, Request};
        Some(match request {
            Request::Workflow => Reply::Workflow(WorkflowView {
                mode: coded(self.mode, "mode"),
                revision: 1,
                projects: 7,
                jobs: 41,
            }),
            Request::Statuses(_) => Reply::Statuses(vec![SpecialStatusView {
                id: SpecialStatusId(id(9)),
                name: "Waiting".to_owned(),
                colour: coded(StatusColour::Amber, "amber"),
                applies_to: coded(AppliesTo::Both, "both"),
                archived_at: None,
                revision: 1,
            }]),
            _ => return None,
        })
    }
}

/// The whole window on a ready dataset.
struct Window {
    ctx: egui::Context,
    app: App,
    commands: Receiver<Command>,
    events: Sender<Event>,
    world: World,
    scale: f32,
    language: Language,
    tree: Option<accesskit::TreeUpdate>,
    viewport_commands: Vec<egui::ViewportCommand>,
    /// The last frame asked to be drawn again at once.
    repaint_now: bool,
}

impl Window {
    fn open(language: Language, scale: f32) -> Self {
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
            status: Ok(status),
        };
        events.send(loaded).expect("the window listens");
        let mut window = Self {
            ctx,
            app,
            commands,
            events,
            world: World {
                mode: WorkflowMode::Mixed,
                created: Vec::new(),
            },
            scale,
            language,
            tree: None,
            viewport_commands: Vec::new(),
            repaint_now: false,
        };
        window.settle();
        window
    }

    fn frame(&mut self, events: Vec<egui::Event>, closing: bool) {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(WIDTH, HEIGHT),
            )),
            modifiers: events
                .iter()
                .find_map(|event| match event {
                    egui::Event::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default(),
            events,
            ..Default::default()
        };
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.native_pixels_per_point = Some(self.scale);
        if closing {
            root.events.push(egui::ViewportEvent::Close);
        }
        let app = &mut self.app;
        let mut output = self.ctx.run(input, |ctx| app.draw(ctx));
        self.tree = output.platform_output.accesskit_update.take();
        if let Some(root) = output.viewport_output.remove(&egui::ViewportId::ROOT) {
            self.viewport_commands.extend(root.commands);
            self.repaint_now = root.repaint_delay.is_zero();
        }
    }

    /// Frames until every request is answered and the layout is still.
    fn settle(&mut self) {
        for _ in 0..20 {
            // As the window does: draw again while a repaint is asked for.
            for drawn in 0..60 {
                if drawn >= 3 && !self.repaint_now {
                    break;
                }
                self.frame(Vec::new(), false);
            }
            let asked: Vec<_> = self.commands.try_iter().collect();
            let mut answered = false;
            for command in asked {
                if let Some(event) = self.world.answer(command) {
                    self.events.send(event).expect("the window listens");
                    answered = true;
                }
            }
            if !answered {
                return;
            }
        }
        panic!("the window never stops asking");
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event], false);
        self.settle();
    }

    fn tab(&mut self) {
        self.key(egui::Key::Tab, egui::Modifiers::NONE);
    }

    fn tree(&self) -> &accesskit::TreeUpdate {
        self.tree.as_ref().expect("a tree")
    }

    fn text_of(&self, node: accesskit::NodeId) -> Option<&str> {
        let (_, node) = self.tree().nodes.iter().find(|(id, _)| *id == node)?;
        node.label().or_else(|| node.value())
    }

    /// The accessible name: the bound label, else the own one.
    fn name_of(&self, node: &accesskit::Node) -> String {
        let bound = node.labelled_by().iter().find_map(|&id| self.text_of(id));
        bound
            .or_else(|| node.label())
            .unwrap_or_default()
            .to_owned()
    }

    fn focused(&self) -> String {
        let tree = self.tree();
        let found = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        found.map_or_else(String::new, |(_, node)| self.name_of(node))
    }

    fn texts(&self) -> Vec<String> {
        let nodes = self.tree().nodes.iter();
        nodes
            .flat_map(|(_, node)| [node.label(), node.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    fn tr(&self, context: &'static str) -> String {
        crate::i18n::catalog(self.language).tr(context).to_owned()
    }

    fn required(&self, context: &'static str) -> String {
        let label = self.tr(context);
        crate::i18n::catalog(self.language).tr_args("shell.field.required", &[("label", &label)])
    }

    /// Moves the focus by Tab alone to the control with this name.
    fn tab_to(&mut self, name: &str) {
        let mut seen = Vec::new();
        for _ in 0..120 {
            let focused = self.focused();
            // A grid row is named by all of its cells.
            if focused == name || focused.starts_with(&format!("{name}, ")) {
                return;
            }
            seen.push(focused);
            self.tab();
        }
        panic!("Tab never reaches {name:?}: {seen:?}");
    }

    fn press_named(&mut self, name: &str) {
        self.tab_to(name);
        self.key(egui::Key::Space, egui::Modifiers::NONE);
    }

    fn press(&mut self, context: &'static str) {
        let name = self.tr(context);
        self.press_named(&name);
    }

    fn enter(&mut self, name: &str, text: &str) {
        self.tab_to(name);
        self.frame(vec![egui::Event::Text(text.to_owned())], false);
        self.settle();
    }

    /// Through the module menu of the narrow window.
    fn go(&mut self, route: Route) {
        self.press("shell.navigation.menu");
        self.press(route.title());
        assert_eq!(self.app.shell.routes.current(), route);
    }

    /// Enter on a grid row opens it.
    fn open_row(&mut self, row: &str) {
        self.tab_to(row);
        self.key(egui::Key::Enter, egui::Modifiers::NONE);
    }

    /// Every focusable control has a role, a name and, where it holds one, a
    /// value or state.
    fn unnamed(&self) -> Vec<String> {
        use accesskit::Role as R;
        let mut problems = Vec::new();
        for (_, node) in &self.tree().nodes {
            if !node.supports_action(accesskit::Action::Focus) {
                continue;
            }
            let name = self.name_of(node);
            let lacks = match node.role() {
                R::Unknown | R::GenericContainer => Some("role"),
                _ if name.trim().is_empty() => Some("name"),
                R::TextInput | R::MultilineTextInput => node.value().is_none().then_some("value"),
                R::CheckBox | R::RadioButton => node.toggled().is_none().then_some("state"),
                R::ComboBox => node
                    .value()
                    .or_else(|| node.label())
                    .is_none()
                    .then_some("value"),
                _ => None,
            };
            if let Some(lacks) = lacks {
                problems.push(format!(
                    "no {lacks}: {:?} {name:?} {:?}",
                    node.role(),
                    node.bounds()
                ));
            }
        }
        problems
    }

    /// Controls and, outside the scrolling grids, texts that leave the window
    /// sideways.
    fn outside(&self, grid: bool) -> Vec<String> {
        let mut problems = Vec::new();
        for (_, node) in &self.tree().nodes {
            let control = node.supports_action(accesskit::Action::Focus);
            let Some(bounds) = node.bounds().filter(|_| control || !grid) else {
                continue;
            };
            if bounds.x0 < -0.5 || bounds.x1 > f64::from(WIDTH) + 0.5 {
                let name = self.name_of(node);
                problems.push(format!(
                    "outside: {:?} {name:?} {:.0}..{:.0}",
                    node.role(),
                    bounds.x0,
                    bounds.x1
                ));
            }
        }
        problems
    }

    /// Walks the Tab cycle: each focused control is wholly visible, the order
    /// follows the reading order and no enabled control is left out.
    fn walk(&mut self, modal: bool) -> Vec<String> {
        let mut problems = Vec::new();
        let mut visited = Vec::new();
        let mut reached = BTreeSet::new();
        let mut backwards = Vec::new();
        for _ in 0..150 {
            self.tab();
            let Some(focus) = self.ctx.memory(|memory| memory.focused()) else {
                continue;
            };
            let name = self.focused();
            let Some(response) = self.ctx.read_response(focus) else {
                problems.push(format!("focus on nothing drawn: {name:?}"));
                continue;
            };
            let previous = visited.last().copied();
            let again = visited.contains(&focus);
            if let Some(before) = previous.and_then(|id| self.ctx.read_response(id)) {
                let (a, b) = (before.rect, response.rect);
                let above = b.bottom() <= a.top() + 0.5;
                let left = b.top() < a.bottom() && b.right() <= a.left() + 0.5;
                if above || left {
                    backwards.push(name.clone());
                }
            }
            if again {
                break;
            }
            visited.push(focus);
            reached.insert(self.tree().focus.0);
            let shown = response.interact_rect;
            let whole = shown.width() + 1.0 >= response.rect.width()
                && shown.height() + 1.0 >= response.rect.height();
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, HEIGHT));
            if !whole || !window.expand(1.0).contains_rect(response.rect) {
                problems.push(format!(
                    "focus not visible: {name:?} {:?} shows {shown:?}",
                    response.rect
                ));
            }
        }
        // One step goes back, from the last control to the first.
        if backwards.len() > 1 {
            problems.push(format!("Tab goes back more than once: {backwards:?}"));
        }
        if !modal {
            for (id, node) in &self.tree().nodes {
                let control = node.supports_action(accesskit::Action::Focus) && !node.is_disabled();
                if control && !reached.contains(&id.0) {
                    let name = self.name_of(node);
                    problems.push(format!("Tab misses: {:?} {name:?}", node.role()));
                }
            }
        }
        problems
    }

    fn audit(&mut self, view: &str, kind: Kind, report: &mut Report) {
        let grid = matches!(kind, Kind::List);
        let mut problems = self.unnamed();
        problems.extend(self.outside(grid));
        problems.extend(self.walk(matches!(kind, Kind::Dialog)));
        for problem in problems {
            let at = format!("{:?} x{} {view}", self.language, self.scale);
            report.entry(problem).or_insert(at);
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// A grid may scroll sideways; its controls may not start outside.
    List,
    Page,
    Dialog,
}

/// Each problem once, with the first place it was seen.
type Report = std::collections::BTreeMap<String, String>;

type Steps = fn(&mut Window);

fn views() -> Vec<(&'static str, Route, Kind, Steps)> {
    use Kind::{Dialog, List, Page};
    vec![
        ("clients", Route::Clients, List, |_| {}),
        ("client record", Route::Clients, Page, |w| {
            w.open_row("CL-1");
        }),
        ("new client", Route::Clients, Page, |w| {
            w.press("clients.action.new_client");
        }),
        ("catalog groups", Route::Catalog, List, |_| {}),
        ("new group", Route::Catalog, Page, |w| {
            w.press("catalog.new")
        }),
        ("new service", Route::Catalog, Page, |w| {
            w.press("catalog.tab.services");
            w.press("catalog.new");
        }),
        ("new unit", Route::Catalog, Page, |w| {
            w.press("catalog.tab.units");
            w.press("catalog.new");
        }),
        ("new ratio", Route::Catalog, Page, |w| {
            w.press("catalog.tab.ratios");
            w.press("catalog.new");
        }),
        ("prices", Route::Prices, List, |_| {}),
        ("new price", Route::Prices, Page, |w| w.press("prices.new")),
        ("price lookup", Route::Prices, Page, |w| {
            w.press("prices.lookup");
        }),
        ("projects", Route::Projects, List, |_| {}),
        ("project record", Route::Projects, Page, |w| {
            w.open_row("PJ-1");
        }),
        ("client edit", Route::Clients, Page, |w| {
            w.open_row("CL-1");
            w.press("clients.action.edit");
        }),
        ("new contact", Route::Clients, Page, |w| {
            w.open_row("CL-1");
            w.press("clients.action.new_contact");
        }),
        ("new note", Route::Clients, Page, |w| {
            w.open_row("CL-1");
            w.press("clients.action.new_note");
        }),
        ("new project", Route::Projects, Page, |w| {
            w.press("projects.action.new");
        }),
        ("project edit", Route::Projects, Page, |w| {
            w.open_row("PJ-1");
            w.press("projects.action.edit");
        }),
        ("project completion", Route::Projects, Page, |w| {
            w.open_row("PJ-1");
            w.press("projects.action.complete");
        }),
        ("project cancellation", Route::Projects, Dialog, |w| {
            w.open_row("PJ-1");
            w.press("projects.action.cancel");
        }),
        ("jobs", Route::Jobs, List, |_| {}),
        ("job record", Route::Jobs, Page, |w| {
            w.open_row("JB-1");
        }),
        ("new job", Route::Jobs, Page, |w| w.press("jobs.new")),
        ("job edit", Route::Jobs, Page, |w| {
            w.open_row("JB-1");
            w.press("jobs.edit");
        }),
        ("job completion", Route::Jobs, Page, |w| {
            w.open_row("JB-1");
            w.press("jobs.complete");
        }),
        ("job reassignment", Route::Jobs, Page, |w| {
            w.open_row("JB-1");
            w.press("jobs.reassign");
        }),
        ("job cancellation", Route::Jobs, Dialog, |w| {
            w.open_row("JB-1");
            w.press("jobs.cancel_job");
        }),
        ("quotes", Route::Quotes, List, |_| {}),
        ("quote record", Route::Quotes, Page, |w| {
            w.open_row("QT-1");
        }),
        ("new quote", Route::Quotes, Page, |w| w.press("quotes.new")),
        ("quote item", Route::Quotes, Page, |w| {
            w.press("quotes.new");
            w.press("quotes.choose_client");
            w.press_named("Aster · CL-1");
            w.press("quotes.item.add");
        }),
        ("quote edit", Route::Quotes, Page, |w| {
            w.open_row("QT-1");
            w.press("quotes.edit");
        }),
        ("quote conversion", Route::Quotes, Page, |w| {
            w.open_row("QT-1");
            w.press("quotes.convert");
        }),
        ("unit edit", Route::Catalog, Page, |w| {
            w.press("catalog.tab.units");
            w.open_row("word");
        }),
        ("price edit", Route::Prices, Page, |w| {
            w.open_row("Editorial");
        }),
        ("status edit", Route::Settings, Page, |w| {
            w.open_row("Waiting");
        }),
        ("settings", Route::Settings, List, |_| {}),
        ("workflow mode", Route::Settings, Page, |w| {
            w.press("settings.mode.change");
        }),
        ("new status", Route::Settings, Page, |w| {
            w.press("settings.status.new");
        }),
    ]
}

#[test]
fn every_m3_view_is_named_unclipped_and_walked_by_tab_at_the_minimum_window() {
    let mut report = Report::new();
    for language in LANGUAGES {
        for scale in SCALES {
            for (view, route, kind, steps) in views() {
                let mut window = Window::open(language, scale);
                assert!((window.ctx.pixels_per_point() - scale).abs() < f32::EPSILON);
                window.go(route);
                steps(&mut window);
                window.audit(view, kind, &mut report);
            }
        }
    }
    assert!(report.is_empty(), "{report:#?}");
}

#[test]
fn a_job_is_created_by_keyboard_in_each_workflow_mode() {
    for language in LANGUAGES {
        for mode in [
            WorkflowMode::Mixed,
            WorkflowMode::Project,
            WorkflowMode::Independent,
        ] {
            let mut window = Window::open(language, 1.0);
            window.world.mode = mode;
            window.go(Route::Jobs);
            window.press("jobs.new");
            window.press("jobs.choose_client");
            window.press_named("Aster · CL-1");
            let name = window.required("field.job.name");
            window.enter(&name, "Manuale");
            window.press("pricing.mode.free");
            if mode == WorkflowMode::Project {
                window.press("shell.commit.save");
                let rule = BackendError::Rule(RuleViolation::ModeRequiresProject);
                let failure = crate::messages::Failure::from(rule);
                let text = failure
                    .detail(crate::i18n::catalog(language))
                    .expect("a text");
                assert!(window.texts().iter().any(|shown| shown.contains(text)));
                assert_eq!(window.focused(), window.tr("jobs.choose_project"));
                window.press("jobs.choose_project");
                window.press_named("Website · PJ-1");
            }
            window.press("shell.commit.save");
            let project = (mode == WorkflowMode::Project).then(|| ProjectId(id(2)));
            let sent: Vec<_> = window.world.created.iter().map(|new| new.project).collect();
            assert_eq!(sent, [project], "{mode:?} {language:?}");
        }
    }
}

#[test]
fn shift_tab_goes_back_over_a_scrolled_form_without_nameless_stops() {
    let mut window = Window::open(Language::En, 1.0);
    window.go(Route::Clients);
    window.press("clients.action.new_client");
    let window_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, HEIGHT));
    for _ in 0..80 {
        window.key(egui::Key::Tab, egui::Modifiers::SHIFT);
        let focused = window.ctx.memory(|memory| memory.focused());
        let response = focused.and_then(|id| window.ctx.read_response(id));
        let response = response.expect("a drawn control has the focus");
        assert!(!window.focused().is_empty(), "{:?}", response.rect);
        assert!(
            window_rect
                .expand(1.0)
                .contains_rect(response.interact_rect),
            "{}",
            window.focused()
        );
        assert!(
            response.interact_rect.height() + 1.0 >= response.rect.height(),
            "{} {:?} shows {:?}",
            window.focused(),
            response.rect,
            response.interact_rect
        );
    }
}

/// A new job with a typed name, left unsaved.
fn dirty(language: Language) -> Window {
    let mut window = Window::open(language, 1.0);
    window.go(Route::Jobs);
    window.press("jobs.new");
    let name = window.required("field.job.name");
    window.enter(&name, "Bozza");
    window
}

#[test]
fn a_dirty_form_asks_on_navigation_close_retry_and_restore() {
    type Way = (&'static str, fn(&mut Window));
    let ways: [Way; 5] = [
        ("navigation", |w| {
            w.press("shell.navigation.menu");
            w.press("clients.title");
        }),
        ("back", |w| {
            w.key(egui::Key::ArrowLeft, egui::Modifiers::ALT)
        }),
        ("close", |w| {
            w.frame(Vec::new(), true);
            assert!(
                w.viewport_commands
                    .contains(&egui::ViewportCommand::CancelClose)
            );
            w.settle();
        }),
        // Neither is offered on a form's own page; both go through the window.
        ("retry", |w| {
            w.app.leave(Leave::Retry);
            w.settle();
        }),
        ("restore", |w| {
            w.app.leave(Leave::Restore);
            w.settle();
        }),
    ];
    for language in LANGUAGES {
        for (way, leave) in ways {
            let mut window = dirty(language);
            leave(&mut window);
            let keep = window.tr("shell.unsaved.keep");
            assert_eq!(window.focused(), keep, "{way}");
            assert!(window.unnamed().is_empty(), "{:?}", window.unnamed());
            window.key(egui::Key::Enter, egui::Modifiers::NONE);
            let title = window.tr("shell.unsaved.title");
            let texts = window.texts();
            assert!(!texts.contains(&title), "{way}");
            assert!(texts.iter().any(|shown| shown == "Bozza"), "{way}");
            assert_eq!(window.app.shell.routes.current(), Route::Jobs, "{way}");
            assert!(window.world.created.is_empty(), "{way}");
        }
    }
}

/// The canonical values of the amounts on screen that carry a currency.
fn amounts(window: &Window) -> BTreeSet<String> {
    let format = RegionalFormat::for_language(window.language);
    let mut found = BTreeSet::new();
    for text in window.texts() {
        // Words, without the punctuation that joins the cells of a grid row.
        let words: Vec<&str> = text
            .split_whitespace()
            .map(|word| word.trim_end_matches(','))
            .collect();
        for pair in words.windows(2) {
            if pair[1] == "EUR" {
                let canonical = parse_decimal(format, pair[0]);
                found.insert(canonical.unwrap_or_else(|_| panic!("not an amount: {text:?}")));
            }
        }
    }
    found
}

#[test]
fn italian_and_english_show_identical_amounts() {
    let shown = |language| {
        let mut all = Vec::new();
        for (view, route, _, steps) in views() {
            if matches!(
                view,
                "prices" | "jobs" | "job record" | "quotes" | "quote record"
            ) {
                let mut window = Window::open(language, 1.0);
                window.go(route);
                steps(&mut window);
                let found = amounts(&window);
                assert!(!found.is_empty(), "{view}: {:?}", window.texts());
                all.push((view, found));
            }
        }
        all
    };
    let italian = shown(Language::It);
    assert_eq!(italian.len(), 5);
    assert_eq!(italian, shown(Language::En));
}
