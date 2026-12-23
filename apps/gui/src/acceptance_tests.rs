//! Headless acceptance of the views in the whole window: M3 (FR-41 to FR-43,
//! NFR-05, NFR-06) and M4 (FR-51 to FR-55, EC-45, NFR-07, NFR-08), with the
//! minimum window at 100 % and 200 % OS scaling in Italian and English,
//! keyboard only. Screen-reader and visual sessions (contrast, drawn clipping)
//! are not covered here and are reported as not run (OQ-40).

use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, accesskit};
use wl_backend_api::input::{ForLanguage, RegionalFormat, parse_decimal};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use crate::app::App;
use crate::features::{
    accounts, batch, catalog, clients, credit_notes, documents, invoices, jobs, payments, prices,
    projects, quotes, rates, refunds, settings,
};
/// The window sizes of the layout harness, for the tests that open a [`Window`].
pub(crate) use crate::layout_tests::Size;
use crate::shell::{Leave, Route};
use crate::worker::{Command, Event};

/// OS scaling changes only the pixels per point (canon 2.4).
pub(super) const SCALES: [f32; 2] = [1.0, 2.0];
pub(super) const LANGUAGES: [Language; 2] = [Language::It, Language::En];

pub(super) fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

pub(super) fn coded<T>(value: T, code: &str) -> Coded<T> {
    Coded {
        value: Some(value),
        code: code.to_owned(),
        needs_review: false,
    }
}

pub(super) fn eur(amount: &str) -> Amount {
    Amount {
        currency: "EUR".to_owned(),
        amount: amount.to_owned(),
    }
}

pub(super) fn epoch() -> UtcTimestamp {
    UtcTimestamp::from_unix_millis(0).expect("a time")
}

pub(super) fn page<T>(rows: Vec<T>) -> Page<T> {
    Page {
        rows,
        next: None,
        total: None,
    }
}

pub(super) fn pricing() -> PricingView {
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

pub(super) fn client() -> ClientView {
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

pub(super) fn job() -> JobView {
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
        billing: JobBilling::Unbilled,
    }
}

pub(super) fn project() -> ProjectView {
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

pub(super) fn quote() -> QuoteView {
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

pub(super) fn group() -> ServiceGroupView {
    ServiceGroupView {
        id: ServiceGroupId(id(30)),
        parent: None,
        name: "Editorial".to_owned(),
        archived_at: None,
        revision: 1,
    }
}

pub(super) fn unit() -> UnitView {
    UnitView {
        id: UnitId(id(20)),
        kind: coded(UnitKind::Words, "words"),
        name: "word".to_owned(),
        archived_at: None,
        revision: 1,
    }
}

pub(super) fn service() -> ServiceView {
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

pub(super) fn price() -> prices::model::PriceRow {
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
pub(super) struct World {
    pub(super) mode: WorkflowMode,
    /// What the job form sent.
    pub(super) created: Vec<NewJob>,
    pub(super) finance: Finance,
    /// Leaves the finance reads unanswered.
    pub(super) held: bool,
    /// Answers what is not scripted by running it on the mock backend, so that
    /// no view stays loading (layout harness).
    pub(super) backed: bool,
    /// The writes the window sent, in order (M6 keyboard workflows).
    pub(super) log: Vec<&'static str>,
}

impl World {
    pub(super) fn answer(&mut self, command: Command) -> Option<Event> {
        Some(match command {
            Command::Clients(tag, request) => Event::Clients(tag, Ok(self.clients(request)?)),
            Command::Catalog(tag, request) => Event::Catalog(tag, Ok(self.catalog(request)?)),
            Command::Prices(tag, request) => Event::Prices(tag, Ok(self.prices(request)?)),
            Command::Projects(tag, request) => Event::Projects(tag, Ok(self.projects(request)?)),
            Command::Jobs(tag, request) => Event::Jobs(tag, self.jobs(request)?),
            Command::Quotes(tag, request) => Event::Quotes(tag, Ok(self.quotes(request)?)),
            Command::Settings(tag, request) => Event::Settings(tag, Ok(self.settings(request)?)),
            Command::SetLanguage(language) => {
                self.log.push("set_language");
                Event::Preference(crate::worker::Preference::Language(language, Ok(())))
            }
            command => return self.finance_answer(command),
        })
    }

    pub(super) fn clients(
        &self,
        request: clients::worker::Request,
    ) -> Option<clients::worker::Reply> {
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

    pub(super) fn catalog(
        &mut self,
        request: catalog::worker::Request,
    ) -> Option<catalog::worker::Reply> {
        use catalog::model::{Names, Record};
        use catalog::worker::{Reply, Request};
        Some(match request {
            Request::List { .. } => Reply::Page(page(vec![Record::Unit(unit())])),
            Request::Names => Reply::Names(Names {
                groups: vec![group()],
                units: vec![unit()],
            }),
            Request::Write(_) => {
                self.log.push("catalog_write");
                Reply::Written
            }
            _ => return None,
        })
    }

    pub(super) fn prices(&self, request: prices::worker::Request) -> Option<prices::worker::Reply> {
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

    pub(super) fn projects(
        &self,
        request: projects::worker::Request,
    ) -> Option<projects::worker::Reply> {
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

    pub(super) fn jobs(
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
                    billing: JobBilling::Unbilled,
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
            Request::Write(Write::Update(id, _, _)) => {
                self.log.push("update_job");
                Reply::Saved(id)
            }
            Request::Write(_) => return None,
        }))
    }

    /// The membership rules of the three modes, as the backend applies them.
    pub(super) fn create(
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
        self.log.push("create_job");
        Ok(jobs::worker::Reply::Saved(JobId(id(5))))
    }

    pub(super) fn quotes(&self, request: quotes::worker::Request) -> Option<quotes::worker::Reply> {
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

    pub(super) fn settings(
        &self,
        request: settings::worker::Request,
    ) -> Option<settings::worker::Reply> {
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
pub(super) struct Window {
    pub(super) ctx: egui::Context,
    pub(super) app: App,
    pub(super) commands: Receiver<Command>,
    pub(super) events: Sender<Event>,
    pub(super) world: World,
    pub(super) scale: f32,
    pub(super) language: Language,
    /// The window size in logical points.
    pub(super) canvas: egui::Vec2,
    pub(super) tree: Option<accesskit::TreeUpdate>,
    pub(super) viewport_commands: Vec<egui::ViewportCommand>,
    /// What the last frame painted.
    pub(super) shapes: Vec<egui::epaint::ClippedShape>,
    /// Every stop of Tab must show the focus outline (FR-46, canon 2.2).
    pub(super) ring_required: bool,
    /// The last frame asked to be drawn again at once.
    pub(super) repaint_now: bool,
}

impl Window {
    pub(super) fn open(language: Language, scale: f32, size: Size) -> Self {
        let ready = DatasetState::Ready { schema: 3 };
        Self::open_state(language, scale, size, ready)
    }

    /// The window over a dataset in this state.
    pub(super) fn open_state(
        language: Language,
        scale: f32,
        size: Size,
        state: DatasetState,
    ) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let (command_tx, commands) = mpsc::channel();
        let (events, event_rx) = mpsc::channel();
        let app = App::headless(&ctx, command_tx, event_rx);
        let status = DatasetStatus {
            state,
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
            theme: None,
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
                finance: Finance::new(),
                held: false,
                backed: false,
                log: Vec::new(),
            },
            scale,
            language,
            canvas: size.dims(),
            tree: None,
            viewport_commands: Vec::new(),
            shapes: Vec::new(),
            ring_required: false,
            repaint_now: false,
        };
        window.settle();
        window
    }

    pub(super) fn frame(&mut self, events: Vec<egui::Event>, closing: bool) {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.canvas)),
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
        // The navigation panel has a fixed width: forgetting it each frame
        // leaves a state only when the last frame drew the shell.
        self.ctx.data_mut(|data| {
            for panel in ["modules", "module-rail"] {
                data.remove::<egui::containers::panel::PanelState>(egui::Id::new(panel));
            }
        });
        let app = &mut self.app;
        let mut output = self.ctx.run(input, |ctx| app.draw(ctx));
        self.tree = output.platform_output.accesskit_update.take();
        self.shapes = std::mem::take(&mut output.shapes);
        if let Some(root) = output.viewport_output.remove(&egui::ViewportId::ROOT) {
            self.viewport_commands.extend(root.commands);
            self.repaint_now = root.repaint_delay.is_zero();
        }
    }

    /// Frames until every request is answered and the layout is still.
    pub(super) fn settle(&mut self) {
        self.settle_seen(&mut |_| {});
    }

    /// [Self::settle], showing each request it answers to `seen` first, for a
    /// test that counts what a key caused: a request that leaves while the
    /// window settles is not lost to the count.
    pub(super) fn settle_seen(&mut self, seen: &mut dyn FnMut(&Command)) {
        for _ in 0..20 {
            // As the window does: draw again while a repaint is asked for.
            for drawn in 0..60 {
                if drawn >= 3 && !self.repaint_now {
                    break;
                }
                self.frame(Vec::new(), false);
            }
            self.app.settle_jobs();
            let asked: Vec<_> = self.commands.try_iter().collect();
            let mut answered = false;
            for command in asked {
                seen(&command);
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

    pub(super) fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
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

    pub(super) fn tab(&mut self) {
        self.key(egui::Key::Tab, egui::Modifiers::NONE);
    }

    pub(super) fn tree(&self) -> &accesskit::TreeUpdate {
        self.tree.as_ref().expect("a tree")
    }

    pub(super) fn text_of(&self, node: accesskit::NodeId) -> Option<&str> {
        let (_, node) = self.tree().nodes.iter().find(|(id, _)| *id == node)?;
        node.label().or_else(|| node.value())
    }

    /// The accessible name: the bound label, else the own one.
    pub(super) fn name_of(&self, node: &accesskit::Node) -> String {
        let bound = node.labelled_by().iter().find_map(|&id| self.text_of(id));
        bound
            .or_else(|| node.label())
            .unwrap_or_default()
            .to_owned()
    }

    pub(super) fn focused(&self) -> String {
        let tree = self.tree();
        let found = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        found.map_or_else(String::new, |(_, node)| self.name_of(node))
    }

    pub(super) fn texts(&self) -> Vec<String> {
        let nodes = self.tree().nodes.iter();
        nodes
            .flat_map(|(_, node)| [node.label(), node.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    pub(super) fn tr(&self, context: &'static str) -> String {
        crate::i18n::catalog(self.language).tr(context).to_owned()
    }

    pub(super) fn required(&self, context: &'static str) -> String {
        let label = self.tr(context);
        crate::i18n::catalog(self.language).tr_args("shell.field.required", &[("label", &label)])
    }

    /// Moves the focus by Tab alone to the control with this name.
    pub(super) fn tab_to(&mut self, name: &str) {
        let mut seen = Vec::new();
        for _ in 0..120 {
            let focused = self.focused();
            // A grid row is named by all of its cells.
            if names(&focused, name) {
                self.assert_outline(name);
                return;
            }
            seen.push(focused);
            self.tab();
        }
        panic!("Tab never reaches {name:?}: {seen:?}");
    }

    /// Moves the focus to the grid row with this name, whichever way the list
    /// is built: a legacy row is a Tab stop; a core grid is one Tab stop whose
    /// rows are reached by Home and ArrowDown on its active descendant.
    pub(super) fn tab_to_row(&mut self, name: &str) {
        let mut seen = Vec::new();
        for _ in 0..120 {
            let focused = self.focused();
            if names(&focused, name) {
                self.assert_outline(name);
                return;
            }
            if self.grid_focused() && self.walk_grid_to(name, &mut seen) {
                self.assert_outline(name);
                return;
            }
            seen.push(focused);
            self.tab();
        }
        panic!("Tab never reaches {name:?}: {seen:?}");
    }

    fn grid_focused(&self) -> bool {
        let tree = self.tree();
        let found = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        found.is_some_and(|(_, node)| node.role() == accesskit::Role::Grid)
    }

    /// The row that the focused grid keeps as its active descendant.
    fn grid_cursor(&self) -> Option<String> {
        let tree = self.tree();
        let (_, grid) = tree.nodes.iter().find(|(id, _)| *id == tree.focus)?;
        let cursor = grid.active_descendant()?;
        let (_, row) = tree.nodes.iter().find(|(id, _)| *id == cursor)?;
        Some(self.name_of(row))
    }

    /// Home, then ArrowDown until the cursor row carries the name or stops
    /// moving. The rows met on the way are added to `seen`.
    fn walk_grid_to(&mut self, name: &str, seen: &mut Vec<String>) -> bool {
        self.key(egui::Key::Home, egui::Modifiers::NONE);
        let mut last = None;
        for _ in 0..500 {
            let Some(row) = self.grid_cursor() else {
                return false;
            };
            if names(&row, name) {
                return true;
            }
            if last.as_ref() == Some(&row) {
                return false;
            }
            seen.push(row.clone());
            last = Some(row);
            self.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        }
        false
    }

    fn assert_outline(&mut self, name: &str) {
        if self.ring_required {
            // The outline follows a scroll that the focus asked for.
            self.frame(Vec::new(), false);
        }
        if self.ring_required
            && let Err(why) = self.focus_outline()
        {
            panic!("{name:?} has focus without the outline: {why}");
        }
    }

    /// Whether the control in focus is wrapped by the 2 pt focus stroke of
    /// the canon, as painted by the last frame.
    pub(super) fn focus_outline(&self) -> std::result::Result<(), String> {
        fn rects(shape: &egui::Shape, found: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                egui::Shape::Rect(rect) => found.push(rect.clone()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| rects(shape, found)),
                _ => {}
            }
        }
        let id = self
            .ctx
            .memory(|memory| memory.focused())
            .ok_or("nothing has focus")?;
        let shown = self
            .ctx
            .read_response(id)
            .ok_or("the focused widget was not drawn")?
            .interact_rect;
        let wanted = crate::widgets::palette::focus(self.ctx.style().visuals.dark_mode);
        let mut found = Vec::new();
        for clipped in &self.shapes {
            rects(&clipped.shape, &mut found);
        }
        let ring = found.iter().any(|ring| {
            ring.stroke.width >= crate::widgets::palette::FOCUS_WIDTH
                && ring.stroke.color == wanted
                && ring.rect.contains_rect(shown)
        });
        if ring {
            Ok(())
        } else {
            let thick: Vec<_> = found
                .iter()
                .filter(|ring| ring.stroke.width >= 1.5)
                .map(|ring| (ring.rect, ring.stroke))
                .collect();
            Err(format!(
                "no 2 pt stroke around {shown:?}; strokes {thick:?} wanted {wanted:?}"
            ))
        }
    }

    pub(super) fn press_named(&mut self, name: &str) {
        self.tab_to(name);
        self.key(egui::Key::Space, egui::Modifiers::NONE);
    }

    /// Space on a grid row selects it.
    pub(super) fn select_row(&mut self, row: &str) {
        self.tab_to_row(row);
        self.key(egui::Key::Space, egui::Modifiers::NONE);
    }

    pub(super) fn press(&mut self, context: &'static str) {
        let name = self.tr(context);
        self.press_named(&name);
    }

    pub(super) fn enter(&mut self, name: &str, text: &str) {
        self.tab_to(name);
        self.frame(vec![egui::Event::Text(text.to_owned())], false);
        self.settle();
    }

    /// Straight to a module, at any window size.
    pub(super) fn show(&mut self, route: Route) {
        self.app.leave(Leave::To(route));
        self.settle();
        assert_eq!(self.app.shell.routes.current(), route);
    }

    /// Through the module menu of the narrow window.
    pub(super) fn go(&mut self, route: Route) {
        self.press("shell.navigation.menu");
        self.press(route.title());
        assert_eq!(self.app.shell.routes.current(), route);
    }

    /// Enter on a grid row opens it.
    pub(super) fn open_row(&mut self, row: &str) {
        self.tab_to_row(row);
        self.key(egui::Key::Enter, egui::Modifiers::NONE);
    }

    /// Every focusable control has a role, a name and, where it holds one, a
    /// value or state.
    pub(super) fn unnamed(&self) -> Vec<String> {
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
    pub(super) fn outside(&self, grid: bool) -> Vec<String> {
        let mut problems = Vec::new();
        for (_, node) in &self.tree().nodes {
            // egui places the text runs of a right aligned label after its
            // right edge, although it draws them inside it. The label, which
            // carries the bounds of what is drawn, is checked.
            if node.role() == accesskit::Role::TextRun {
                continue;
            }
            let control = node.supports_action(accesskit::Action::Focus);
            let Some(bounds) = node.bounds().filter(|_| control || !grid) else {
                continue;
            };
            if bounds.x0 < -0.5 || bounds.x1 > f64::from(self.canvas.x) + 0.5 {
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
    pub(super) fn walk(&mut self, modal: bool) -> Vec<String> {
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
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, self.canvas);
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

    pub(super) fn audit(&mut self, view: &str, kind: Kind, report: &mut Report) {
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
pub(super) enum Kind {
    /// A grid may scroll sideways; its controls may not start outside.
    List,
    Page,
    Dialog,
}

/// Each problem once, with the first place it was seen.
pub(super) type Report = std::collections::BTreeMap<String, String>;

pub(super) type Steps = fn(&mut Window);

pub(super) fn views() -> Vec<(&'static str, Route, Kind, Steps)> {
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
                let mut window = Window::open(language, scale, Size::Min);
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
            let mut window = Window::open(language, 1.0, Size::Min);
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
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    window.go(Route::Clients);
    window.press("clients.action.new_client");
    let window_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, window.canvas);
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
pub(super) fn dirty(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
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
pub(super) fn amounts(window: &Window) -> BTreeSet<String> {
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
                let mut window = Window::open(language, 1.0, Size::Min);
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

// ---- M4: the finance views over the scripted mock ----

pub(super) const THOUSAND: &str = "1000.00";
pub(super) const CREDITED: &str = "400.00";

pub(super) fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

pub(super) fn reference(kind: RecordKind, n: u8, number: &str) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(format!("R-{n}")),
        number: Some(number.to_owned()),
    }
}

pub(super) fn known(amount: &str) -> Availability<Amount> {
    Availability::Available(eur(amount))
}

/// How far the documents have got, and the scripted mock that answers for them.
pub(super) struct Finance {
    pub(super) mock: MockBackend,
    pub(super) client: ClientId,
    pub(super) client_code: String,
    pub(super) invoice: Option<DocumentStatus>,
    pub(super) paid: bool,
    pub(super) credit: Option<DocumentStatus>,
    pub(super) refunded: bool,
    /// What the next reads of a list fail with.
    pub(super) fault: Option<BackendError>,
}

impl Finance {
    pub(super) fn new() -> Self {
        let mock = MockBackend::new();
        let client = mock
            .create_client(
                &NewClient {
                    kind: PartyKind::Client,
                    name: "Aster".to_owned(),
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
                    currency: Some("EUR".to_owned()),
                    minimum_fee: None,
                    invoice_threshold: None,
                    invoice_period: None,
                    payment_terms_days: Some(30),
                },
                None,
            )
            .expect("a client");
        Self {
            mock,
            client: client.id,
            client_code: client.code,
            invoice: None,
            paid: false,
            credit: None,
            refunded: false,
            fault: None,
        }
    }

    /// The documents of a finished flow, for the lists that show rows.
    pub(super) fn complete(&mut self) {
        self.invoice = Some(DocumentStatus::Issued);
        self.paid = true;
        self.credit = Some(DocumentStatus::Issued);
        self.refunded = true;
    }

    pub(super) fn outstanding(&self) -> &'static str {
        if self.paid { "0.00" } else { THOUSAND }
    }

    pub(super) fn billable(&self) -> BillableJob {
        BillableJob {
            job: JobId(id(3)),
            code: "JB-3".to_owned(),
            client: self.client,
            client_name: "Aster".to_owned(),
            project: None,
            currency: "EUR".to_owned(),
            amount: Some(eur(THOUSAND)),
            eligible: true,
            reason: None,
            billing: JobBilling::Unbilled,
        }
    }

    pub(super) fn invoice_row(&self) -> InvoiceRow {
        let status = self.invoice.unwrap_or(DocumentStatus::Draft);
        let issued = status == DocumentStatus::Issued;
        InvoiceRow {
            id: reference(RecordKind::Invoice, 5, "2026-0001"),
            client: self.client,
            client_name: "Aster".to_owned(),
            status,
            settlement: None,
            overdue: false,
            currency: "EUR".to_owned(),
            issue_on: issued.then(|| day("2026-03-02")),
            due_on: issued.then(|| day("2026-04-01")),
            total: Some(eur(THOUSAND)),
            outstanding: issued.then(|| eur(self.outstanding())),
            flags: Vec::new(),
            revision: 2,
        }
    }

    pub(super) fn totals(&self, amount: &str) -> InvoiceTotalsView {
        InvoiceTotalsView {
            lines_total: eur(amount),
            components: Vec::new(),
            net: eur(amount),
            tax_basis: eur(amount),
            tax_total: eur("0.00"),
            total: eur(amount),
            calc_policy: "v1".to_owned(),
        }
    }

    pub(super) fn balance(&self, credited: bool) -> BalanceView {
        BalanceView {
            as_of: day("2026-03-02"),
            outstanding: eur(self.outstanding()),
            paid: eur(if self.paid { THOUSAND } else { "0.00" }),
            credited_reduction: eur("0.00"),
            adjusted: eur("0.00"),
            refundable_credit: eur(if credited { CREDITED } else { "0.00" }),
            historical_base_remaining: eur(self.outstanding()),
            cash_received: eur(if self.paid { THOUSAND } else { "0.00" }),
            refundable_capacity: eur(if self.paid { THOUSAND } else { "0.00" }),
        }
    }

    pub(super) fn client_snapshot(&self) -> ClientSnapshot {
        ClientSnapshot {
            name: "Aster".to_owned(),
            company: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            payment_terms_days: Some(30),
        }
    }

    pub(super) fn invoice_detail(&self) -> InvoiceDetail {
        let row = self.invoice_row();
        let issued = row.status == DocumentStatus::Issued;
        InvoiceDetail {
            original: None,
            id: InvoiceId(id(5)),
            code: "R-5".to_owned(),
            number: issued.then(|| "2026-0001".to_owned()),
            client: self.client,
            client_snapshot: issued.then(|| self.client_snapshot()),
            status: row.status,
            settlement: None,
            overdue: false,
            currency: row.currency,
            issue_on: row.issue_on,
            due_on: row.due_on,
            lines: vec![InvoiceLineView {
                id: InvoiceLineId(id(9)),
                position: 1,
                job: JobId(id(3)),
                job_code: "JB-3".to_owned(),
                description: "Manual".to_owned(),
                pricing_mode: None,
                rate: None,
                quantity: "1".to_owned(),
                unit: None,
                price_source: PriceSource::Manual,
                amount: eur(THOUSAND),
                credited: eur("0.00"),
            }],
            totals: self.totals(THOUSAND),
            base_total: issued.then(|| eur(THOUSAND)),
            rate: None,
            balance: issued.then(|| self.balance(false)),
            credit_notes: Vec::new(),
            settlements: Vec::new(),
            void_blockers: Vec::new(),
            void: None,
            corrects: None,
            corrected_by: Vec::new(),
            excluded_jobs: Vec::new(),
            flags: Vec::new(),
            revision: 2,
        }
    }

    pub(super) fn credit_row(&self) -> CreditNoteRow {
        let status = self.credit.unwrap_or(DocumentStatus::Draft);
        let issued = status == DocumentStatus::Issued;
        let left = if self.refunded { "0.00" } else { CREDITED };
        CreditNoteRow {
            id: reference(RecordKind::CreditNote, 6, "CN-0001"),
            invoice: reference(RecordKind::Invoice, 5, "2026-0001"),
            client: self.client,
            status,
            issue_on: issued.then(|| day("2026-03-02")),
            total: Some(eur(CREDITED)),
            reduction: issued.then(|| eur("0.00")),
            refundable: issued.then(|| eur(CREDITED)),
            unrefunded: issued.then(|| eur(left)),
            revision: 4,
        }
    }

    pub(super) fn credit_view(&self) -> CreditNoteView {
        let row = self.credit_row();
        let issued = row.status == DocumentStatus::Issued;
        CreditNoteView {
            original: None,
            code: "R-6".to_owned(),
            number: issued.then(|| "CN-0001".to_owned()),
            scope: CreditScopeView::Remainder,
            lines: Vec::new(),
            totals: self.totals(CREDITED),
            base_total: issued.then(|| eur(CREDITED)),
            rate: None,
            reduction_settlement: None,
            refunds: Vec::new(),
            void: None,
            void_blockers: Vec::new(),
            row,
        }
    }

    pub(super) fn cash_row(&self, kind: CashKind, amount: &str) -> CashRow {
        let record = match kind {
            CashKind::Payment => reference(RecordKind::Payment, 4, "PY-1"),
            CashKind::Refund => reference(RecordKind::Refund, 7, "RF-1"),
        };
        CashRow {
            id: record,
            kind,
            client: self.client,
            currency: "EUR".to_owned(),
            date: day("2026-03-02"),
            gross: known(amount),
            fee: None,
            net: known(amount),
            unallocated: eur("0.00"),
            reversed: false,
            flags: Vec::new(),
            revision: 1,
        }
    }

    /// One allocation of `amount` in the base currency, so without a difference.
    pub(super) fn allocation(&self, kind: CashKind, amount: &str) -> SettlementView {
        let (settlement, target, source) = match kind {
            CashKind::Payment => (
                SettlementKindView::PaymentAllocation,
                reference(RecordKind::Invoice, 5, "2026-0001"),
                reference(RecordKind::Payment, 4, "PY-1"),
            ),
            CashKind::Refund => (
                SettlementKindView::RefundAllocation,
                reference(RecordKind::CreditNote, 6, "CN-0001"),
                reference(RecordKind::Refund, 7, "RF-1"),
            ),
        };
        let leg = |role, record| LegView {
            role,
            record,
            seq: 1,
            amount: eur(amount),
            posted_share: known(amount),
            effective_share: known(amount),
        };
        SettlementView {
            id: Some(SettlementId(id(8))),
            kind: settlement,
            client: self.client,
            effective_on: day("2026-03-02"),
            legs: vec![leg(LegRole::Target, target), leg(LegRole::Source, source)],
            difference_kind: DifferenceKind::NoDifference,
            posted_difference: known("0.00"),
            effective_difference: known("0.00"),
            implied_rate: None,
            rates: Vec::new(),
            policy: "v1".to_owned(),
            reason: None,
            reversal: None,
            adjustments: Vec::new(),
        }
    }

    pub(super) fn cash_view(&self, kind: CashKind, amount: &str) -> CashView {
        let row = self.cash_row(kind, amount);
        CashView {
            code: row.id.number.clone().unwrap_or_default(),
            base_gross: known(amount),
            rate: None,
            fee: None,
            observed_net: Some(eur(amount)),
            method: Some("Bank transfer".to_owned()),
            reference: None,
            notes: None,
            settlements: vec![self.allocation(kind, amount)],
            reversal: None,
            row,
        }
    }

    pub(super) fn plan(&self, operation: OperationId, financial: FinancialPreview) -> Plan {
        Plan {
            operation,
            affected: Vec::new(),
            consequences: Vec::new(),
            financial: Some(Box::new(financial)),
            provisional: Vec::new(),
            token: PlanToken("a".repeat(64)),
        }
    }

    pub(super) fn cash_plan(&self, operation: OperationId, kind: CashKind, amount: &str) -> Plan {
        let preview = CashPreview {
            movement: self.cash_row(kind, amount),
            base_gross: known(amount),
            fee: None,
            settlements: SettlementPreview {
                settlements: vec![self.allocation(kind, amount)],
                adjustments: Vec::new(),
                balances: Vec::new(),
                unallocated_before: None,
                unallocated_after: None,
            },
        };
        self.plan(operation, FinancialPreview::Cash(Box::new(preview)))
    }

    pub(super) fn issue_plan(&self) -> Plan {
        let preview = IssuePreview {
            document: Default::default(),
            totals: self.totals(THOUSAND),
            base_total: eur(THOUSAND),
            rate: None,
            issue_on: day("2026-03-02"),
            due_on: day("2026-04-01"),
            client_snapshot: self.client_snapshot(),
            warnings: Vec::new(),
        };
        self.plan(
            OperationId::InvoiceIssue,
            FinancialPreview::InvoiceIssue(Box::new(preview)),
        )
    }

    pub(super) fn credit_plan(&self) -> Plan {
        let mut reduction = self.allocation(CashKind::Payment, "0.00");
        reduction.id = None;
        reduction.kind = SettlementKindView::CreditReduction;
        reduction.legs = Vec::new();
        let preview = CreditIssuePreview {
            document: Default::default(),
            totals: self.totals(CREDITED),
            base_total: eur(CREDITED),
            reduction: eur("0.00"),
            refundable: eur(CREDITED),
            reduction_settlement: reduction,
            invoice_after: self.balance(true),
        };
        self.plan(
            OperationId::CreditNoteIssue,
            FinancialPreview::CreditIssue(Box::new(preview)),
        )
    }

    /// One page of a list, or the fault the test set.
    pub(super) fn list<R: std::fmt::Debug + Send + 'static>(
        &self,
        method: &'static str,
        rows: Vec<R>,
    ) {
        let result = self.fault.map_or(Ok(page(rows)), Err);
        self.mock.queue(method, result);
    }

    pub(super) fn give<T: std::fmt::Debug + Send + 'static>(&self, method: &'static str, value: T) {
        self.mock.queue(method, Ok::<T, BackendError>(value));
    }

    /// One record, or the fault the test set.
    pub(super) fn read<T: std::fmt::Debug + Send + 'static>(&self, method: &'static str, value: T) {
        self.mock.queue(method, self.fault.map_or(Ok(value), Err));
    }

    pub(super) fn today(&self) {
        self.give("finance_today", day("2026-03-02"));
    }

    pub(super) fn invoices(&mut self, request: &invoices::worker::Request) {
        use invoices::worker::Request;
        match request {
            Request::List { .. } => {
                let rows = self.invoice.map(|_| self.invoice_row());
                self.list("list_invoices", rows.into_iter().collect());
            }
            Request::Today => self.today(),
            Request::Clients { .. } | Request::Currency(_) => {}
            Request::Jobs { .. } => self.give("billable_jobs", page(vec![self.billable()])),
            Request::Create(..) => {
                self.invoice = Some(DocumentStatus::Draft);
                self.give("create_invoice_draft", self.invoice_detail());
            }
            Request::Record(_) => self.read("invoice", self.invoice_detail()),
            other => panic!("unscripted {other:?}"),
        }
    }

    /// The issue runs on the library lane, with the choices of the review.
    pub(super) fn documents(&mut self, request: &documents::worker::Request) {
        use documents::worker::Request;
        match request {
            Request::IssueInvoice {
                execution: Execution::DryRun,
                ..
            } => {
                let outcome = Outcome::<InvoiceDetail>::Planned(self.issue_plan());
                self.give("issue_invoice", outcome);
            }
            Request::IssueInvoice { .. } => {
                self.invoice = Some(DocumentStatus::Issued);
                let outcome = Outcome::Applied(self.invoice_detail());
                self.give("issue_invoice", outcome);
            }
            Request::IssueCreditNote {
                execution: Execution::DryRun,
                ..
            } => {
                let outcome = Outcome::<CreditNoteView>::Planned(self.credit_plan());
                self.give("issue_credit_note", outcome);
            }
            Request::IssueCreditNote { .. } => {
                self.credit = Some(DocumentStatus::Issued);
                self.give("issue_credit_note", Outcome::Applied(self.credit_view()));
            }
            Request::Choices(_) => self.give("template_list", page(Vec::<TemplateRow>::new())),
            other => panic!("unscripted {other:?}"),
        }
    }

    pub(super) fn payments(&mut self, request: &payments::worker::Request) {
        use payments::worker::Request;
        match request {
            Request::List { .. } => {
                let row = self.cash_row(CashKind::Payment, THOUSAND);
                self.list(
                    "list_payments",
                    self.paid.then_some(row).into_iter().collect(),
                );
            }
            Request::Today => self.today(),
            Request::Clients { .. } => {}
            Request::Invoices { .. } => self.list("list_invoices", vec![self.invoice_row()]),
            Request::Pay(_, _, Execution::DryRun) => {
                let plan = self.cash_plan(OperationId::PaymentRecord, CashKind::Payment, THOUSAND);
                self.give("record_payment", Outcome::<CashView>::Planned(plan));
            }
            Request::Pay(..) => {
                self.paid = true;
                let view = self.cash_view(CashKind::Payment, THOUSAND);
                self.give("record_payment", Outcome::Applied(view));
            }
            Request::Record(_) => {
                self.read("payment", self.cash_view(CashKind::Payment, THOUSAND));
            }
            other => panic!("unscripted {other:?}"),
        }
    }

    pub(super) fn credit_notes(&mut self, request: &credit_notes::worker::Request) {
        use credit_notes::worker::Request;
        match request {
            Request::List { .. } => {
                let rows = self.credit.map(|_| self.credit_row());
                self.list("list_credit_notes", rows.into_iter().collect());
            }
            Request::Today => self.today(),
            Request::Invoices { .. } => self.list("list_invoices", vec![self.invoice_row()]),
            Request::Invoice(_) => self.give("invoice", self.invoice_detail()),
            Request::Create(..) => {
                self.credit = Some(DocumentStatus::Draft);
                self.give("create_credit_note_draft", self.credit_view());
            }
            // A first read that fails leaves the ones after it unasked.
            Request::Record(_) => {
                self.read("credit_note", self.credit_view());
                if self.fault.is_none() {
                    self.give("invoice", self.invoice_detail());
                }
            }
            other => panic!("unscripted {other:?}"),
        }
    }

    pub(super) fn refunds(&mut self, request: &refunds::worker::Request) {
        use refunds::worker::Request;
        match request {
            Request::List { .. } => {
                let row = self.cash_row(CashKind::Refund, CREDITED);
                self.list(
                    "list_refunds",
                    self.refunded.then_some(row).into_iter().collect(),
                );
            }
            Request::Today => self.today(),
            Request::Clients { .. } => {}
            Request::Credits { .. } => {
                self.list("list_credit_notes", vec![self.credit_row()]);
            }
            Request::Pay(_, _, Execution::DryRun) => {
                let plan = self.cash_plan(OperationId::RefundRecord, CashKind::Refund, CREDITED);
                self.give("record_refund", Outcome::<CashView>::Planned(plan));
            }
            Request::Pay(..) => {
                self.refunded = true;
                let view = self.cash_view(CashKind::Refund, CREDITED);
                self.give("record_refund", Outcome::Applied(view));
            }
            Request::Record(_) => {
                self.read("refund", self.cash_view(CashKind::Refund, CREDITED));
                if self.fault.is_none() {
                    self.give("credit_note", self.credit_view());
                    self.give("invoice", self.invoice_detail());
                }
            }
            other => panic!("unscripted {other:?}"),
        }
    }

    pub(super) fn accounts(&self, request: &accounts::worker::Request) {
        use accounts::worker::Request;
        match request {
            Request::Today => self.today(),
            Request::Valuation(_) => self.read("valuation", self.no_open_position()),
            other => panic!("unscripted {other:?}"),
        }
    }

    pub(super) fn no_open_position(&self) -> ValuationView {
        ValuationView {
            totals: ValuationTotals {
                as_of: day("2026-03-02"),
                by_currency: Vec::new(),
                potential: known("0.00"),
                valued: 0,
                unavailable: 0,
                complete: true,
            },
            positions: Vec::new(),
            truncated: false,
        }
    }

    pub(super) fn rates(&self, request: &rates::worker::Request) {
        use rates::worker::Request;
        match request {
            Request::List(_) => {
                let rate = self.invoice.map(|_| ExchangeRateView {
                    id: ExchangeRateId(id(11)),
                    currency: "USD".to_owned(),
                    base_currency: "EUR".to_owned(),
                    rate: "0.92".to_owned(),
                    rate_on: day("2026-03-02"),
                    note: None,
                    superseded: None,
                    revision: 1,
                });
                self.list("list_rates", rate.into_iter().collect());
            }
            Request::Today => self.today(),
            other => panic!("unscripted {other:?}"),
        }
    }

    pub(super) fn numbering(&self) {
        let result = self.fault.map_or(
            Ok(vec![NumberingView {
                id: None,
                state: NumberingState::DefaultNotCreated,
                kind: DocumentKind::Invoice,
                client: None,
                prefix: String::new(),
                suffix: String::new(),
                min_digits: 4,
                reset: ResetPeriod::Yearly,
                counters: Vec::new(),
                example: "2026-0001".to_owned(),
                revision: None,
            }]),
            Err,
        );
        self.mock.queue("list_numbering", result);
    }

    pub(super) fn base_currency(&self) {
        let result = self.fault.map_or(
            Ok(BaseCurrencyView {
                currency: "EUR".to_owned(),
                locked: true,
                revision: 1,
            }),
            Err,
        );
        self.mock.queue("base_currency", result);
    }
}

impl World {
    /// Scripts what the request returns, then runs it through the worker code
    /// of its feature.
    pub(super) fn finance_answer(&mut self, command: Command) -> Option<Event> {
        if self.held {
            return None;
        }
        let finance = &mut self.finance;
        Some(match command {
            Command::Invoices(tag, request) => {
                finance.invoices(&request);
                Event::Invoices(tag, invoices::worker::handle(&finance.mock, request))
            }
            Command::Documents(tag, request) => {
                finance.documents(&request);
                let mock = &finance.mock;
                Event::Documents(tag, documents::worker::handle(mock, mock, request))
            }
            Command::Payments(tag, request) => {
                finance.payments(&request);
                Event::Payments(tag, payments::worker::handle(&finance.mock, request))
            }
            Command::CreditNotes(tag, request) => {
                finance.credit_notes(&request);
                Event::CreditNotes(tag, credit_notes::worker::handle(&finance.mock, request))
            }
            Command::Refunds(tag, request) => {
                finance.refunds(&request);
                Event::Refunds(tag, refunds::worker::handle(&finance.mock, request))
            }
            Command::Rates(tag, request) => {
                finance.rates(&request);
                Event::Rates(tag, rates::worker::handle(&finance.mock, request))
            }
            Command::Batch(tag, request) => {
                match request {
                    batch::worker::Request::Today => finance.today(),
                    // A picker that opens asks for its first page; the mock
                    // finance backend holds no clients, so the page is empty.
                    batch::worker::Request::Choices { .. } => {}
                    ref other => panic!("unscripted {other:?}"),
                }
                Event::Batch(tag, batch::worker::handle(&finance.mock, request))
            }
            Command::Accounts(tag, request) => {
                finance.accounts(&request);
                let mock = &finance.mock;
                Event::Accounts(tag, accounts::worker::handle(mock, mock, request))
            }
            Command::Numbering(tag, request) => {
                finance.numbering();
                let mock = &finance.mock;
                let reply = settings::numbering::handle(mock, mock, request);
                Event::Numbering(tag, reply)
            }
            Command::BaseCurrency(tag, request) => {
                finance.base_currency();
                let reply = settings::base_currency::handle(&finance.mock, request);
                Event::BaseCurrency(tag, reply)
            }
            other if self.backed => return finance.run(other),
            _ => return None,
        })
    }
}

/// The amount of an invoice, credit or refund as the language writes it.
pub(super) fn written(language: Language, canonical: &str) -> String {
    let italian = canonical == THOUSAND;
    match (language, italian) {
        (Language::It, true) => "1.000,00 EUR".to_owned(),
        (Language::En, true) => "1,000.00 EUR".to_owned(),
        (Language::It, false) => format!("{} EUR", canonical.replace('.', ",")),
        (Language::En, false) => format!("{canonical} EUR"),
    }
}

/// What one step of the flow showed.
pub(super) type Shown = Vec<(&'static str, BTreeSet<String>)>;

pub(super) fn checkpoint(
    window: &mut Window,
    step: &'static str,
    report: &mut Report,
    shown: &mut Shown,
) {
    let failed = window.tr("shell.state.retry");
    assert!(
        !window.texts().contains(&failed),
        "{step}: {:?}",
        window.texts()
    );
    shown.push((step, amounts(window)));
    window.audit(step, Kind::Page, report);
}

/// Draft, issue, pay, credit and refund, by keyboard alone.
pub(super) fn finance_flow(window: &mut Window, report: &mut Report) -> Shown {
    let mut shown = Shown::new();
    invoice_and_payment(window, report, &mut shown);
    credit_and_refund(window, report, &mut shown);
    shown
}

/// Draft and issue an invoice, then record the payment of it.
pub(super) fn invoice_and_payment(window: &mut Window, report: &mut Report, shown: &mut Shown) {
    let language = window.language;
    let client = format!("Aster · {}", window.world.finance.client_code);
    let total = written(language, THOUSAND);

    window.go(Route::Invoices);
    window.press("invoices.new");
    window.press("invoices.client.choose");
    window.press_named(&client);
    window.press_named(&format!("JB-3 · {total}"));
    checkpoint(window, "invoice form", report, shown);
    window.press("shell.commit.save");
    checkpoint(window, "invoice draft", report, shown);
    window.press("invoices.review");
    window.press("invoices.review.plan");
    checkpoint(window, "invoice review", report, shown);
    window.press("invoices.issue");
    checkpoint(window, "invoice issued", report, shown);

    window.go(Route::Payments);
    window.press("payments.record");
    window.press("payments.client.choose");
    window.press_named(&client);
    let name = window.required("payments.field.currency");
    window.enter(&name, "EUR");
    let name = window.required("payments.field.amount");
    window.enter(&name, "1000");
    window.press("payments.allocation.add");
    window.press_named(&format!("2026-0001 · {total}"));
    let name = window.required("payments.field.allocation_amount");
    window.enter(&name, "1000");
    window.press("payments.review");
    checkpoint(window, "payment review", report, shown);
    window.press("payments.record.confirm");
    checkpoint(window, "payment record", report, shown);
}

fn credit_and_refund(window: &mut Window, report: &mut Report, shown: &mut Shown) {
    window.go(Route::CreditNotes);
    window.press("credit_notes.new");
    window.press("credit_notes.invoice.choose");
    window.press_named("2026-0001 · Aster");
    checkpoint(window, "credit form", report, shown);
    window.press("credit_notes.review");
    window.press("credit_notes.review.plan");
    checkpoint(window, "credit review", report, shown);
    window.press("credit_notes.issue");
    checkpoint(window, "credit record", report, shown);

    window.press("refunds.from_credit_note");
    let name = window.required("refunds.field.amount");
    window.enter(&name, "400");
    let name = window.required("refunds.field.allocation_amount");
    window.enter(&name, "400");
    window.press("refunds.review");
    checkpoint(window, "refund review", report, shown);
    window.press("refunds.record.confirm");
    checkpoint(window, "refund record", report, shown);
}

/// The definitive writes the flow makes, each as a dry run and then a confirm.
pub(super) const WRITES: [&str; 4] = [
    "issue_invoice",
    "record_payment",
    "issue_credit_note",
    "record_refund",
];

#[test]
fn draft_issue_pay_credit_and_refund_complete_by_keyboard_with_identical_amounts() {
    let mut report = Report::new();
    let mut per_language = Vec::new();
    for language in LANGUAGES {
        for scale in SCALES {
            let mut window = Window::open(language, scale, Size::Min);
            per_language.push(finance_flow(&mut window, &mut report));

            let finance = &window.world.finance;
            assert!(finance.refunded, "the refund was confirmed");
            let calls = finance.mock.calls();
            assert!(
                calls.iter().all(|call| !call.arguments.contains("Owner")),
                "{calls:?}"
            );
            for write in WRITES {
                let sent: Vec<_> = calls.iter().filter(|call| call.method == write).collect();
                assert_eq!(sent.len(), 2, "{write}: {sent:?}");
                assert!(sent[0].arguments.ends_with("DryRun)"), "{sent:?}");
                assert!(sent[1].arguments.contains("Confirm(PlanToken("), "{sent:?}");
            }
        }
    }
    assert!(report.is_empty(), "{report:#?}");
    let first = &per_language[0];
    assert!(
        first.iter().all(|(_, found)| !found.is_empty()),
        "{first:?}"
    );
    assert!(first.iter().any(|(_, found)| found.contains("1000")));
    for other in &per_language[1..] {
        assert_eq!(first, other);
    }
}

/// The M4 views reached without a write, over finished documents.
pub(super) fn m4_views() -> Vec<(&'static str, Route, Kind, Steps)> {
    use Kind::{List, Page};
    vec![
        ("invoices", Route::Invoices, List, |_| {}),
        ("credit notes", Route::CreditNotes, List, |_| {}),
        ("payments", Route::Payments, List, |_| {}),
        ("refunds", Route::Refunds, List, |_| {}),
        ("batch", Route::Batch, Page, |_| {}),
        ("accounts", Route::Accounts, Page, |_| {}),
        ("rates", Route::Rates, List, |_| {}),
        ("finance settings", Route::Settings, List, |_| {}),
    ]
}

#[test]
fn every_m4_module_is_named_unclipped_and_walked_by_tab_at_the_minimum_window() {
    let mut report = Report::new();
    for language in LANGUAGES {
        for scale in SCALES {
            for (view, route, kind, steps) in m4_views() {
                let mut window = Window::open(language, scale, Size::Min);
                window.world.finance.complete();
                window.go(route);
                steps(&mut window);
                window.audit(view, kind, &mut report);
            }
        }
    }
    assert!(report.is_empty(), "{report:#?}");
}

pub(super) const M4_LISTS: [(Route, &str); 5] = [
    (Route::Invoices, "2026-0001"),
    (Route::CreditNotes, "CN-0001"),
    (Route::Payments, "PY-1"),
    (Route::Refunds, "RF-1"),
    (Route::Rates, "USD"),
];

pub(super) fn shows(window: &Window, context: &'static str) -> bool {
    let text = window.tr(context);
    window.texts().iter().any(|shown| shown.contains(&text))
}

#[test]
fn every_m4_list_tells_loading_and_no_data_apart() {
    for language in LANGUAGES {
        for (route, _) in M4_LISTS {
            let mut window = Window::open(language, 1.0, Size::Min);
            window.world.held = true;
            window.go(route);
            assert!(shows(&window, "shell.state.loading"), "{route:?}");
            assert!(!shows(&window, "shell.state.no_data"), "{route:?}");
            let mut window = Window::open(language, 1.0, Size::Min);
            window.go(route);
            assert!(shows(&window, "shell.state.no_data"), "{route:?}");
            assert!(!shows(&window, "shell.state.loading"), "{route:?}");
        }
    }
}

#[test]
fn every_m4_list_tells_a_load_error_and_a_refusal_apart_from_no_data_and_retries() {
    for language in LANGUAGES {
        for (route, row) in M4_LISTS {
            for (fault, message) in [
                (BackendError::Busy, "failure.busy"),
                (BackendError::AccessDenied, "failure.access_denied"),
            ] {
                let mut window = Window::open(language, 1.0, Size::Min);
                window.world.finance.complete();
                window.world.finance.fault = Some(fault);
                window.go(route);
                assert!(shows(&window, message), "{route:?}: {:?}", window.texts());
                assert!(!shows(&window, "shell.state.no_data"), "{route:?}");
                assert!(!shows(&window, "shell.state.loading"), "{route:?}");

                window.world.finance.fault = None;
                window.press("shell.state.retry");
                let texts = window.texts();
                assert!(
                    texts.iter().any(|shown| shown.contains(row)),
                    "{route:?}: {texts:?}"
                );
            }
        }
    }
}

/// The record of each list, and a text only its record shows.
pub(super) const M4_RECORDS: [(Route, &str, &str); 4] = [
    (Route::Invoices, "2026-0001", "JB-3"),
    (Route::CreditNotes, "CN-0001", "R-6"),
    (Route::Payments, "PY-1", "Bank transfer"),
    (Route::Refunds, "RF-1", "Bank transfer"),
];

pub(super) const FAULTS: [(BackendError, &str); 2] = [
    (BackendError::Busy, "failure.busy"),
    (BackendError::AccessDenied, "failure.access_denied"),
];

#[test]
fn every_m4_record_that_fails_to_load_says_why_and_retries() {
    for language in LANGUAGES {
        for (route, row, detail) in M4_RECORDS {
            for (fault, message) in FAULTS {
                let mut window = Window::open(language, 1.0, Size::Min);
                window.world.finance.complete();
                window.go(route);
                window.world.finance.fault = Some(fault);
                window.open_row(row);
                assert!(shows(&window, message), "{route:?}: {:?}", window.texts());

                window.world.finance.fault = None;
                window.press("shell.state.retry");
                let texts = window.texts();
                assert!(
                    texts.iter().any(|shown| shown.contains(detail)),
                    "{route:?}: {texts:?}"
                );
            }
        }
    }
}

/// The valuation of the accounts, with the tab chosen and nothing asked yet.
pub(super) fn valuation_tab(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.go(Route::Accounts);
    window.press("accounts.tab.valuation");
    window
}

#[test]
fn the_valuation_tells_loading_errors_and_no_position_apart() {
    for language in LANGUAGES {
        let mut window = valuation_tab(language);
        window.world.held = true;
        window.press("accounts.refresh");
        assert!(shows(&window, "shell.state.loading"));
        assert!(!shows(&window, "accounts.valuation.none"));

        for (fault, message) in FAULTS {
            let mut window = valuation_tab(language);
            window.world.finance.fault = Some(fault);
            window.press("accounts.refresh");
            assert!(shows(&window, message), "{:?}", window.texts());
            assert!(!shows(&window, "accounts.valuation.none"));

            window.world.finance.fault = None;
            window.press("shell.state.retry");
            assert!(shows(&window, "accounts.valuation.none"));
        }
    }
}

#[test]
fn the_finance_settings_tell_loading_and_errors_apart() {
    for language in LANGUAGES {
        let mut window = Window::open(language, 1.0, Size::Min);
        window.world.held = true;
        window.go(Route::Settings);
        assert!(shows(&window, "shell.state.loading"));

        for (fault, message) in FAULTS {
            let mut window = Window::open(language, 1.0, Size::Min);
            window.world.finance.fault = Some(fault);
            window.go(Route::Settings);
            let text = window.tr(message);
            let failed = window.texts();
            let failed = failed.iter().filter(|shown| shown.contains(&text));
            // Numbering and base currency each say why.
            assert!(failed.count() >= 2, "{:?}", window.texts());
        }
    }
}

#[test]
fn fr_ux_01_no_demo() {
    for language in LANGUAGES {
        let window = Window::open(language, 1.0, Size::Min);
        let texts = window.texts();
        let lower: Vec<String> = texts.iter().map(|text| text.to_lowercase()).collect();
        for banned in ["demo", "prototype", "prototipo", "counter", "contatore"] {
            let found: Vec<_> = lower.iter().filter(|text| text.contains(banned)).collect();
            assert!(found.is_empty(), "{language:?}: {banned} in {found:?}");
        }
        assert!(
            texts.iter().any(|text| text.contains("WordLedger")),
            "{language:?}: the product name is shown"
        );
    }
}

/// Whether a focused name is this one: a grid row is named by all its cells.
fn names(focused: &str, name: &str) -> bool {
    focused == name || focused.starts_with(&format!("{name}, "))
}
