//! V35 folders and the Issuer and Documents groups of V32: one action without a
//! root, raw drafts kept on refusal, and Italian and English alike.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::{Model, documents, folders, issuer};
use crate::features::Feature;
use crate::features::catalog::harness::Screen;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

const LANGUAGES: [Language; 2] = [Language::It, Language::En];

fn template(kind: FolderKind, pattern: &str, subfolders: &[&str]) -> FolderTemplateView {
    FolderTemplateView {
        kind,
        state: SettingState::NotYetCreated,
        name_pattern: pattern.to_owned(),
        subfolders: subfolders.iter().map(|&name| name.to_owned()).collect(),
        revision: None,
    }
}

fn templates() -> Vec<FolderTemplateView> {
    vec![
        template(FolderKind::Client, "{code} client", &["Offers"]),
        template(FolderKind::Project, "{code} project", &["Incoming"]),
        template(FolderKind::Job, "{code} job", &["Work"]),
        template(FolderKind::Root, "", &["Expenses"]),
    ]
}

fn settings(root: bool) -> FolderSettingsView {
    FolderSettingsView {
        root: root.then(|| RootView {
            path_display: "/synthetic/business".to_owned(),
            available: true,
        }),
        create_on_record_creation: false,
    }
}

/// The folder requests queued since the last call.
fn folder_requests(screen: &mut Screen) -> Vec<(RequestTag, folders::Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Folders(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

/// The settings page with its folder reads answered.
fn with_folders(language: Language, root: bool) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    for (tag, request) in folder_requests(&mut screen) {
        let reply = match request {
            folders::Request::Settings => folders::Reply::Settings(settings(root)),
            folders::Request::Templates => folders::Reply::Templates(templates()),
            other => panic!("not a read: {other:?}"),
        };
        model.folders.apply(tag, Ok(reply));
    }
    screen.settle(&mut model);
    (screen, model)
}

fn one_folder_request(screen: &mut Screen) -> (RequestTag, folders::Request) {
    let mut queued = folder_requests(screen);
    assert_eq!(queued.len(), 1, "exactly one request: {queued:?}");
    queued.remove(0)
}

#[test]
fn fr_file_01_v35_without_a_root_there_is_one_action() {
    for language in LANGUAGES {
        let (mut screen, mut model) = with_folders(language, false);
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&screen.tr("settings.folders.no_root")));
        for absent in [
            "settings.folders.create_automatically",
            "settings.folders.edit_names",
            "settings.folders.relocate",
        ] {
            assert!(!shown.shows(&screen.tr(absent)), "{absent}");
        }

        screen.press(&mut model, &screen.tr("settings.folders.choose_root"));
        assert!(folder_requests(&mut screen).is_empty(), "nothing yet");
        screen.enter(
            &mut model,
            &screen.tr("settings.folders.root_path"),
            "/synthetic/business",
        );
        screen.press(&mut model, &screen.tr("settings.folders.use_folder"));

        let (_, request) = one_folder_request(&mut screen);
        let folders::Request::SetRoot(path) = request else {
            panic!("not the root: {request:?}");
        };
        assert_eq!(path.path(), std::path::Path::new("/synthetic/business"));
    }
}

#[test]
fn fr_file_01_v35_creating_automatically_applies_at_once() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    let shown = screen.settle(&mut model);
    assert!(shown.shows("/synthetic/business"));

    screen.press(
        &mut model,
        &screen.tr("settings.folders.create_automatically"),
    );

    let (_, request) = one_folder_request(&mut screen);
    assert!(
        matches!(request, folders::Request::SetCreate(true)),
        "{request:?}"
    );
}

#[test]
fn fr_file_01_v35_an_invalid_pattern_stays_as_typed_and_takes_the_focus() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
    let label = screen.required("settings.folders.client_pattern");
    screen.enter(&mut model, &label, "a/b");
    assert!(model.is_dirty());

    screen.press(&mut model, &screen.tr("settings.folders.review"));
    assert!(folder_requests(&mut screen).is_empty(), "a review first");
    screen.press(&mut model, &screen.tr("settings.folders.save_names"));
    let (tag, request) = one_folder_request(&mut screen);
    let folders::Request::Save(changes) = request else {
        panic!("not a save: {request:?}");
    };
    assert_eq!(changes.len(), 1, "only what changed: {changes:?}");
    assert_eq!(changes[0].kind, FolderKind::Client);
    assert_eq!(changes[0].revision, None);
    let typed = changes[0].input.name_pattern.clone();
    assert!(typed.contains("a/b"));

    let refusal = BackendError::PathUnsafe(UnsafePathReason::Character);
    let failed = Some((FolderKind::Client, Failure::from(refusal)));
    model
        .folders
        .apply(tag, Ok(folders::Reply::Saved(Vec::new(), failed)));
    let shown = screen.settle(&mut model);

    assert!(model.is_dirty(), "the draft stays");
    assert!(shown.shows(&typed));
    assert_eq!(shown.focused, label);
    assert!(shown.shows(Failure::from(refusal).message(crate::i18n::catalog(Language::En))));
}

#[test]
fn fr_file_01_v35_a_blank_name_is_refused_beside_it_and_nothing_is_sent() {
    for language in LANGUAGES {
        let (mut screen, mut model) = with_folders(language, true);
        screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
        model
            .folders
            .editor_mut()
            .expect("an editor")
            .set_pattern(FolderKind::Project, "");
        screen.press(&mut model, &screen.tr("settings.folders.review"));
        let shown = screen.settle(&mut model);

        assert!(folder_requests(&mut screen).is_empty());
        assert_eq!(
            shown.focused,
            screen.required("settings.folders.project_pattern")
        );
        assert!(shown.shows(&screen.tr("field_reason.required")));
    }
}

#[test]
fn fr_file_01_v35_the_preview_of_folder_changes_is_a_dry_run() {
    let backend = MockBackend::new();
    let plan = Plan {
        operation: OperationId::FoldersBulkRename,
        affected: Vec::new(),
        consequences: vec![Consequence {
            code: ConsequenceCode::FoldersRenamed,
            count: 3,
        }],
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("a".repeat(64)),
    };
    backend.queue::<Outcome<FsOperationReport>>("folders_bulk_rename", Ok(Outcome::Planned(plan)));
    let rename = BulkRename {
        kind: FolderKind::Client,
        name_pattern: "{name}".to_owned(),
    };

    let reply = folders::handle(&backend, folders::Request::Preview(vec![rename]));

    let Ok(folders::Reply::Preview(counts)) = reply else {
        panic!("not a preview");
    };
    assert_eq!(counts, [(FolderKind::Client, 3)]);
    let calls = backend.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].arguments.contains("DryRun"),
        "{}",
        calls[0].arguments
    );
}

fn no_issuer() -> IssuerView {
    IssuerView {
        state: SettingState::NotYetCreated,
        legal_name: None,
        address: None,
        country: None,
        vat_id: None,
        tax_code: None,
        email: None,
        phone: None,
        payment_details: None,
        logo_sha256: None,
        revision: None,
    }
}

fn issuer_requests(screen: &mut Screen) -> Vec<(RequestTag, issuer::Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Issuer(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

fn with_issuer(language: Language) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    for (tag, _) in issuer_requests(&mut screen) {
        model
            .issuer
            .apply(tag, Ok(issuer::Reply::Issuer(no_issuer())));
    }
    screen.settle(&mut model);
    (screen, model)
}

#[test]
fn fr_file_01_v35_a_conflict_keeps_what_was_typed_and_takes_the_rest_from_the_store() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
    model
        .folders
        .editor_mut()
        .expect("the editor")
        .set_pattern(FolderKind::Client, "{name}");
    screen.press(&mut model, &screen.tr("settings.folders.review"));
    screen.press(&mut model, &screen.tr("settings.folders.save_names"));
    let (tag, _) = one_folder_request(&mut screen);
    let refused = Some((FolderKind::Client, Failure::Backend(BackendError::Conflict)));
    let saved = folders::Reply::Saved(Vec::new(), refused);
    model.folders.apply(tag, Ok(saved));
    screen.settle(&mut model);

    // Someone else changed the subfolders meanwhile.
    let (tag, request) = one_folder_request(&mut screen);
    assert!(
        matches!(request, folders::Request::Templates),
        "{request:?}"
    );
    let mut stored = templates();
    for template in &mut stored {
        if template.kind == FolderKind::Client {
            template.subfolders = vec!["Elsewhere".to_owned()];
            template.revision = Some(7);
        }
    }
    let reply = folders::Reply::Templates(stored);
    model.folders.apply(tag, Ok(reply));
    screen.settle(&mut model);

    screen.press(&mut model, &screen.tr("settings.folders.review"));
    screen.press(&mut model, &screen.tr("settings.folders.save_names"));
    let (_, request) = one_folder_request(&mut screen);
    let folders::Request::Save(changes) = request else {
        panic!("a save: {request:?}");
    };
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].revision, Some(7));
    assert_eq!(changes[0].input.name_pattern, "{name}");
    assert_eq!(changes[0].input.subfolders, ["Elsewhere"]);
}

#[test]
fn fr_file_01_v35_preview_counts_leave_with_the_pattern_they_were_read_for() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
    let pattern = |model: &mut Model, typed: &str| {
        let editor = model.folders.editor_mut().expect("the editor");
        editor.set_pattern(FolderKind::Client, typed);
    };
    pattern(&mut model, "{name}");
    screen.press(&mut model, &screen.tr("settings.folders.preview"));
    let (tag, _) = one_folder_request(&mut screen);
    let counts = folders::Reply::Preview(vec![(FolderKind::Client, 3)]);
    model.folders.apply(tag, Ok(counts));
    let folder = screen.tr("settings.folders.client");
    let line = crate::i18n::catalog(Language::En).tr_args(
        "settings.folders.would_rename",
        &[("folder", &folder), ("count", "3")],
    );
    assert!(screen.settle(&mut model).shows(&line));

    pattern(&mut model, "{code}");
    assert!(!screen.settle(&mut model).shows(&line));
}

#[test]
fn fr_tpl_04_issuer_group_names_each_missing_field() {
    for language in LANGUAGES {
        let (mut screen, mut model) = with_issuer(language);
        let shown = screen.settle(&mut model);
        let missing = |screen: &Screen, field: &'static str| {
            let texts = crate::i18n::catalog(screen.language);
            texts.tr_args("settings.issuer.missing", &[("field", texts.tr(field))])
        };
        for field in ["settings.issuer.legal_name", "settings.issuer.address"] {
            assert!(shown.shows(&missing(&screen, field)), "{field}");
        }

        screen.press(&mut model, &screen.tr("settings.issuer.edit"));
        screen.press(&mut model, &screen.tr("shell.commit.save"));
        let shown = screen.settle(&mut model);

        assert!(issuer_requests(&mut screen).is_empty(), "nothing is sent");
        for field in ["settings.issuer.legal_name", "settings.issuer.address"] {
            assert!(shown.shows(&missing(&screen, field)), "{field}");
        }
        assert_eq!(shown.focused, screen.required("settings.issuer.legal_name"));
    }
}

#[test]
fn fr_tpl_04_a_complete_issuer_is_saved_as_typed() {
    let (mut screen, mut model) = with_issuer(Language::En);
    screen.press(&mut model, &screen.tr("settings.issuer.edit"));
    let name = screen.required("settings.issuer.legal_name");
    screen.enter(&mut model, &name, "Synthetic Studio");
    let address = screen.required("settings.issuer.address");
    screen.enter(&mut model, &address, "1 Example Street");
    screen.press(&mut model, &screen.tr("shell.commit.save"));

    let mut queued = issuer_requests(&mut screen);
    assert_eq!(queued.len(), 1);
    let (_, issuer::Request::Save { revision, input }) = queued.remove(0) else {
        panic!("not a save");
    };
    assert_eq!(revision, None);
    assert_eq!(input.legal_name, "Synthetic Studio");
    assert_eq!(input.address, "1 Example Street");
    assert_eq!(input.vat_id, None, "a blank entry is absent");
    assert_eq!(input.logo, Patch::Keep);
}

#[test]
fn fr_tpl_11_the_documents_group_sets_the_validator_on_request_only() {
    for language in LANGUAGES {
        let (mut screen, mut model) = (Screen::new(language), Model::default());
        screen.settle(&mut model);
        let mut reads = 0;
        for command in std::mem::take(&mut screen.commands) {
            if let Command::DocumentSettings(tag, documents::Request::Status) = command {
                reads += 1;
                let status = ValidatorStatus {
                    state: ValidatorState::Unavailable(UnavailableValidator::NotConfigured),
                    executable_display: None,
                    version: None,
                };
                model
                    .documents
                    .apply(tag, Ok(documents::Reply::Status(status)));
            }
        }
        assert_eq!(reads, 1);
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&screen.tr("settings.validator.not_configured")));
        assert!(!shown.shows(&screen.tr("settings.validator.remove")));

        screen.press(&mut model, &screen.tr("settings.validator.change"));
        screen.enter(
            &mut model,
            &screen.tr("settings.validator.path"),
            "/synthetic/verapdf",
        );
        screen.press(&mut model, &screen.tr("shell.commit.save"));

        let queued = std::mem::take(&mut screen.commands);
        let set: Vec<_> = queued
            .iter()
            .filter_map(|command| match command {
                Command::DocumentSettings(_, documents::Request::Set(path)) => path.as_ref(),
                _ => None,
            })
            .collect();
        assert_eq!(set.len(), 1);
        assert_eq!(set[0].path(), std::path::Path::new("/synthetic/verapdf"));
    }
}

/// The editors of the settings page in a window of fixed size, laid out as the
/// shell lays out a page (FR-17, FR-18, NFR-08).
pub(super) mod layout {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::*;

    use super::super::worker::{Reply, Request};
    use super::super::{Model, documents, folders, issuer, numbering};
    use crate::features::{Context, Feature, PageLayout};
    use crate::widgets::form::BAR_HEIGHT;
    use crate::widgets::scroll;
    use crate::worker::{Command, Tags};

    pub const WINDOWS: [(f32, f32); 2] = [(900.0, 640.0), (1440.0, 900.0)];
    /// What egui draws around the focused control.
    pub const OUTLINE: f32 = 3.0;
    /// The margin of the central panel around the page.
    const PANEL_MARGIN: f32 = 16.0;

    /// What a frame showed: the focus and the box of every named node.
    pub struct Seen {
        pub focused: String,
        nodes: Vec<(String, egui::Rect)>,
    }

    impl Seen {
        pub fn bounds(&self, name: &str) -> egui::Rect {
            let found = self.nodes.iter().find(|(node, _)| node == name);
            found.map(|(_, rect)| *rect).unwrap_or_else(|| {
                let names: Vec<_> = self.nodes.iter().map(|(name, _)| name).collect();
                panic!("no node named {name:?}: {names:?}")
            })
        }
    }

    fn name_of(update: &accesskit::TreeUpdate, node: &accesskit::Node) -> String {
        let labelled = node.labelled_by().iter().find_map(|id| {
            let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
            label.label().or_else(|| label.value())
        });
        let own = node.label().or_else(|| node.value());
        labelled.or(own).unwrap_or_default().to_owned()
    }

    pub struct Desk {
        ctx: egui::Context,
        tags: Tags,
        commands: Vec<Command>,
        pub size: egui::Vec2,
        pub language: Language,
    }

    fn workflow() -> WorkflowView {
        let mode = Coded {
            value: Some(WorkflowMode::Mixed),
            code: "mixed".to_owned(),
            needs_review: false,
        };
        WorkflowView {
            mode,
            revision: 4,
            projects: 7,
            jobs: 41,
        }
    }

    fn sequence() -> NumberingView {
        NumberingView {
            id: Some(NumberingId(RecordId::from_bytes([1; 16]))),
            state: NumberingState::Active,
            kind: DocumentKind::Invoice,
            client: None,
            prefix: String::new(),
            suffix: String::new(),
            min_digits: 4,
            reset: ResetPeriod::Yearly,
            counters: vec![NumberCounter {
                period: "2026".to_owned(),
                next_value: 8,
                last_number: Some("2026-0007".to_owned()),
            }],
            example: "2026-0008".to_owned(),
            revision: Some(3),
        }
    }

    fn template(kind: FolderKind, subfolders: &[&str]) -> FolderTemplateView {
        FolderTemplateView {
            kind,
            state: SettingState::NotYetCreated,
            name_pattern: format!("{{code}} {kind:?}"),
            subfolders: subfolders.iter().map(|&name| name.to_owned()).collect(),
            revision: None,
        }
    }

    fn issuer_view() -> IssuerView {
        IssuerView {
            state: SettingState::NotYetCreated,
            legal_name: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            email: None,
            phone: None,
            payment_details: None,
            logo_sha256: None,
            revision: None,
        }
    }

    impl Desk {
        pub fn new(width: f32, height: f32) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Self {
                ctx,
                tags: Tags::default(),
                commands: Vec::new(),
                size: egui::vec2(width, height),
                language: Language::En,
            }
        }

        pub fn tr(&self, context: &'static str) -> String {
            crate::i18n::catalog(self.language).tr(context).to_owned()
        }

        pub fn viewport(&self) -> egui::Rect {
            egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)
        }

        /// One frame, drawn as the shell draws a page of this layout.
        pub fn frame(&mut self, model: &mut Model, events: Vec<egui::Event>) -> Seen {
            let input = egui::RawInput {
                screen_rect: Some(self.viewport()),
                events,
                ..Default::default()
            };
            let layout = model.page_layout();
            let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
            let output = self.ctx.run(input, |ctx| {
                scroll::pass_over(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, tags, commands);
                    match layout {
                        PageLayout::ShellScroll => {
                            let area = egui::ScrollArea::vertical();
                            scroll::show(ui, area, |ui| model.show(ui, &mut cx));
                        }
                        PageLayout::OwnScroll => model.show(ui, &mut cx),
                    }
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
            let nodes = update.nodes.iter().filter_map(|(_, node)| {
                let rect = node.bounds()?;
                let (min, max) = (
                    egui::pos2(rect.x0 as f32, rect.y0 as f32),
                    egui::pos2(rect.x1 as f32, rect.y1 as f32),
                );
                Some((name_of(&update, node), egui::Rect::from_min_max(min, max)))
            });
            Seen {
                focused: focused.map_or_else(String::new, |(_, node)| name_of(&update, node)),
                nodes: nodes.collect(),
            }
        }

        fn settle(&mut self, model: &mut Model) -> Seen {
            self.frame(model, Vec::new());
            self.frame(model, Vec::new())
        }

        /// Answers every read the page asks for until it asks for no more.
        pub fn sync(&mut self, model: &mut Model) -> Seen {
            loop {
                let seen = self.settle(model);
                let commands = std::mem::take(&mut self.commands);
                if commands.is_empty() {
                    return seen;
                }
                for command in commands {
                    answer(model, command);
                }
            }
        }

        /// The commands sent since the last call, after the page settled.
        pub fn sent(&mut self, model: &mut Model) -> Vec<Command> {
            self.settle(model);
            std::mem::take(&mut self.commands)
        }

        fn key(&mut self, model: &mut Model, key: egui::Key, modifiers: egui::Modifiers) -> Seen {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            self.frame(model, vec![event]);
            self.settle(model)
        }

        pub fn tab(&mut self, model: &mut Model) -> Seen {
            self.key(model, egui::Key::Tab, egui::Modifiers::default())
        }

        pub fn ctrl_s(&mut self, model: &mut Model) -> Seen {
            self.key(model, egui::Key::S, egui::Modifiers::COMMAND)
        }

        /// Frames until nothing moves: the scroll that follows the focus
        /// takes a few of them.
        fn steady(&mut self, model: &mut Model) -> Seen {
            let mut seen = self.sync(model);
            for _ in 0..60 {
                let next = self.frame(model, Vec::new());
                if next.nodes == seen.nodes {
                    return next;
                }
                seen = next;
            }
            panic!("the page never comes to rest");
        }

        pub fn tab_to(&mut self, model: &mut Model, name: &str) -> Seen {
            let mut seen = self.sync(model);
            let mut visited = Vec::new();
            for _ in 0..250 {
                if seen.focused == name {
                    return self.steady(model);
                }
                visited.push(seen.focused.clone());
                seen = self.tab(model);
            }
            panic!("Tab never reaches {name:?}: {visited:?}");
        }

        pub fn press(&mut self, model: &mut Model, name: &str) {
            self.tab_to(model, name);
            self.key(model, egui::Key::Space, egui::Modifiers::default());
        }

        pub fn enter(&mut self, model: &mut Model, name: &str, text: &str) {
            self.tab_to(model, name);
            self.frame(model, vec![egui::Event::Text(text.to_owned())]);
            self.sync(model);
        }

        /// The wheel over the body, in points; negative scrolls towards the end.
        pub fn wheel(&mut self, model: &mut Model, points: f32) -> Seen {
            let over = egui::pos2(self.size.x / 2.0, 120.0);
            let moved = egui::Event::PointerMoved(over);
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, points),
                modifiers: egui::Modifiers::default(),
            };
            self.frame(model, vec![moved, wheel]);
            self.steady(model)
        }

        /// The stops of Tab from the focus of now until it comes round.
        pub fn tab_cycle(&mut self, model: &mut Model) -> Vec<String> {
            let mut first = self.sync(model).focused;
            if first.is_empty() {
                first = self.tab(model).focused;
            }
            let mut stops = vec![first.clone()];
            for _ in 0..250 {
                let next = self.tab(model).focused;
                if next == first {
                    return stops;
                }
                stops.push(next);
            }
            panic!("Tab never comes round: {stops:?}");
        }
    }

    /// The answer of a backend that has synthetic data.
    fn answer(model: &mut Model, command: Command) {
        match command {
            Command::Settings(tag, Request::Workflow) => {
                model.apply(tag, Ok(Reply::Workflow(workflow())));
            }
            Command::Settings(tag, Request::Statuses(_)) => {
                model.apply(tag, Ok(Reply::Statuses(Vec::new())));
            }
            Command::Numbering(tag, numbering::Request::List) => {
                let rows = vec![numbering::Listed {
                    view: sequence(),
                    client: None,
                }];
                model.numbering.apply(tag, Ok(numbering::Reply::List(rows)));
            }
            Command::Folders(tag, folders::Request::Settings) => {
                let root = RootView {
                    path_display: "/synthetic/business".to_owned(),
                    available: true,
                };
                let view = FolderSettingsView {
                    root: Some(root),
                    create_on_record_creation: false,
                };
                model.folders.apply(tag, Ok(folders::Reply::Settings(view)));
            }
            Command::Folders(tag, folders::Request::Templates) => {
                let templates = vec![
                    template(FolderKind::Client, &["Offers", "Contracts", "Invoices"]),
                    template(FolderKind::Project, &["Incoming", "Outgoing", "Notes"]),
                    template(FolderKind::Job, &["Work", "Review", "Delivery"]),
                    template(FolderKind::Root, &["Expenses", "Tax", "Bank"]),
                ];
                let reply = folders::Reply::Templates(templates);
                model.folders.apply(tag, Ok(reply));
            }
            Command::Issuer(tag, issuer::Request::Get) => {
                let reply = issuer::Reply::Issuer(issuer_view());
                model.issuer.apply(tag, Ok(reply));
            }
            Command::DocumentSettings(tag, documents::Request::Status) => {
                let status = ValidatorStatus {
                    state: ValidatorState::Unavailable(UnavailableValidator::NotConfigured),
                    executable_display: None,
                    version: None,
                };
                model
                    .documents
                    .apply(tag, Ok(documents::Reply::Status(status)));
            }
            _ => {}
        }
    }

    /// An editor of the settings page: how it opens and what its action is called.
    pub struct Case {
        pub name: &'static str,
        pub open: &'static [Step],
        pub action: &'static str,
    }

    #[derive(Clone, Copy)]
    pub enum Step {
        Press(&'static str),
    }

    pub const CASES: [Case; 6] = [
        Case {
            name: "issuer",
            open: &[Step::Press("settings.issuer.edit")],
            action: "shell.commit.save",
        },
        Case {
            name: "documents",
            open: &[Step::Press("settings.validator.change")],
            action: "shell.commit.save",
        },
        Case {
            name: "numbering",
            open: &[Step::Press("settings.numbering.new")],
            action: "settings.numbering.save",
        },
        Case {
            name: "folders",
            open: &[Step::Press("settings.folders.edit_names")],
            action: "settings.folders.review",
        },
        Case {
            name: "mode",
            open: &[
                Step::Press("settings.mode.change"),
                Step::Press("shell.mode.project"),
            ],
            action: "settings.mode.apply",
        },
        Case {
            name: "status",
            open: &[Step::Press("settings.status.new")],
            action: "shell.commit.save",
        },
    ];

    /// The page of the case, read and with its editor open.
    pub fn opened(case: &Case, width: f32, height: f32) -> (Desk, Model) {
        let (mut desk, mut model) = (Desk::new(width, height), Model::default());
        desk.sync(&mut model);
        assert_eq!(
            model.page_layout(),
            PageLayout::ShellScroll,
            "{}",
            case.name
        );
        for Step::Press(context) in case.open {
            let name = desk.tr(context);
            desk.press(&mut model, &name);
        }
        desk.sync(&mut model);
        (desk, model)
    }

    #[test]
    fn the_commit_actions_stay_inside_the_window_at_every_scroll() {
        for (width, height) in WINDOWS {
            for case in &CASES {
                let (mut desk, mut model) = opened(case, width, height);
                for points in [0.0, -300.0, -100_000.0] {
                    let seen = desk.wheel(&mut model, points);
                    for context in [case.action, "shell.commit.cancel"] {
                        let rect = seen.bounds(&desk.tr(context));
                        let place = format!("{} {width}x{height} at {points}: {rect:?}", case.name);
                        assert!(desk.viewport().expand(0.5).contains_rect(rect), "{place}");
                        let bar_top = height - BAR_HEIGHT - PANEL_MARGIN;
                        assert!(rect.top() >= bar_top, "in the bar: {place}");
                    }
                }
            }
        }
    }

    #[test]
    fn tab_visits_the_fields_then_the_action_then_cancel() {
        for (width, height) in WINDOWS {
            for case in &CASES {
                let (mut desk, mut model) = opened(case, width, height);
                let stops = desk.tab_cycle(&mut model);
                let (action, cancel) = (desk.tr(case.action), desk.tr("shell.commit.cancel"));
                let at = |name: &String| stops.iter().position(|stop| stop == name);
                let (action, cancel) = (at(&action), at(&cancel));
                let (action, cancel) = (action.expect("the action"), cancel.expect("Cancel"));
                let place = format!("{}: {stops:?}", case.name);
                let count = stops.len();
                assert_eq!(
                    (action + 1) % count,
                    cancel,
                    "Cancel follows the action: {place}"
                );
                assert_ne!((action + count - 1) % count, cancel, "{place}");
                assert!(count > 2, "there are fields: {place}");
                assert!(
                    stops.iter().all(|stop| !stop.is_empty()),
                    "no nameless stop: {place}"
                );
            }
        }
    }

    #[test]
    fn the_last_field_and_its_outline_lie_above_the_bar() {
        for (width, height) in WINDOWS {
            for case in &CASES {
                let (mut desk, mut model) = opened(case, width, height);
                let stops = desk.tab_cycle(&mut model);
                let action = stops.iter().position(|stop| *stop == desk.tr(case.action));
                let last = &stops[(action.expect("the action") + stops.len() - 1) % stops.len()];
                let seen = desk.tab_to(&mut model, last);
                let (field, action) = (seen.bounds(last), seen.bounds(&desk.tr(case.action)));
                let place = format!(
                    "{} {width}x{height}: {last:?} {field:?} {action:?}",
                    case.name
                );
                assert!(field.bottom() + OUTLINE <= action.top(), "{place}");
                assert!(field.top() >= 0.0, "{place}");
            }
        }
    }

    #[test]
    fn the_page_scrolls_itself_only_while_an_editor_is_open() {
        for case in &CASES {
            let (_, mut model) = opened(case, 900.0, 640.0);
            assert_eq!(model.page_layout(), PageLayout::OwnScroll, "{}", case.name);
            model.discard();
            model.close_editor();
            assert_eq!(
                model.page_layout(),
                PageLayout::ShellScroll,
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn a_numbering_editor_keeps_its_values_after_an_issue_event() {
        let case = &CASES[2];
        let (mut desk, mut model) = opened(case, 900.0, 640.0);
        let prefix = desk.tr("settings.numbering.field.prefix");
        desk.enter(&mut model, &prefix, "X-");
        assert!(model.is_dirty());

        model.numbering.refresh();
        desk.sync(&mut model);

        assert_eq!(model.page_layout(), PageLayout::OwnScroll);
        assert!(model.is_dirty());
        let editor = model.numbering.editor.as_ref().expect("the editor stays");
        let numbering::Form::Format { prefix, .. } = &editor.form else {
            panic!("a format editor");
        };
        assert_eq!(prefix, "X-");
    }

    #[test]
    fn the_body_of_a_long_editor_scrolls_above_the_bar() {
        // The folders editor lists four folders with their subfolders.
        let case = &CASES[3];
        let (mut desk, mut model) = opened(case, 900.0, 640.0);
        let stops = desk.tab_cycle(&mut model);
        let action = stops.iter().position(|stop| *stop == desk.tr(case.action));
        let last = &stops[(action.expect("the action") + stops.len() - 1) % stops.len()];
        let bar_top = 640.0 - BAR_HEIGHT - PANEL_MARGIN;
        let top = desk.wheel(&mut model, 100_000.0).bounds(last);
        assert!(top.top() > bar_top, "the body is taller: {top:?} {bar_top}");
        let bottom = desk.wheel(&mut model, -100_000.0).bounds(last);
        assert!(
            bottom.bottom() + OUTLINE <= bar_top + PANEL_MARGIN,
            "{bottom:?}"
        );
    }

    /// The writes of one section among the commands sent.
    fn count(commands: &[Command], is_write: fn(&Command) -> bool) -> usize {
        commands.iter().filter(|command| is_write(command)).count()
    }

    #[test]
    fn ctrl_s_saves_once_with_one_bar_in_the_frame() {
        let case = &CASES[1];
        let (mut desk, mut model) = opened(case, 900.0, 640.0);
        let path = desk.tr("settings.validator.path");
        desk.enter(&mut model, &path, "/synthetic/verapdf");
        desk.sent(&mut model);

        desk.ctrl_s(&mut model);

        let commands = desk.sent(&mut model);
        let sets = count(&commands, |command| {
            matches!(
                command,
                Command::DocumentSettings(_, documents::Request::Set(_))
            )
        });
        assert_eq!(sets, 1);
    }
}

// --- TASK-20: the destructive role of record rows (FR-27) and the role of each C51 write (FR-28) ---

/// C11 and C12 as a test sees them: which buttons a feature paints with the
/// primary or the destructive fill, found where their accessible nodes are.
/// A disabled button is drawn faded, so only enabled ones are recognised.
mod roles {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature};
    use crate::widgets::button::ActionRole;
    use crate::widgets::palette::{ColorRole, Role};
    use crate::worker::{Command, Tags};

    /// Light, then dark.
    pub const THEMES: [bool; 2] = [false, true];

    pub struct Drawn {
        pub name: String,
        pub rect: egui::Rect,
        pub role: Option<ActionRole>,
    }

    fn filled(shape: &egui::Shape, wanted: egui::Color32, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == wanted => found.push(rect.rect),
            egui::Shape::Vec(inner) => inner.iter().for_each(|shape| filled(shape, wanted, found)),
            _ => {}
        }
    }

    /// Every button of `feature` in the light or the dark theme, with the role
    /// it is drawn in.
    pub fn buttons(
        feature: &mut impl Feature,
        (tags, commands): (&mut Tags, &mut Vec<Command>),
        language: Language,
        dark: bool,
    ) -> Vec<Drawn> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut output = None;
        // Dialogs are measured in their first frames.
        for _ in 0..40 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 4000.0),
                )),
                ..Default::default()
            };
            output = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, &mut *tags, &mut *commands);
                    feature.show(ui, &mut cx);
                });
            }));
        }
        let output = output.expect("a frame");
        let fills = [
            (ActionRole::Primary, ColorRole::Accent),
            (ActionRole::Destructive, ColorRole::DangerBg),
        ]
        .map(|(role, colour)| {
            let wanted = Role::of_role(colour).of(dark);
            let mut found = Vec::new();
            for clipped in &output.shapes {
                filled(&clipped.shape, wanted, &mut found);
            }
            (role, found)
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let point = |x: f64, y: f64| egui::pos2(x as f32, y as f32);
        update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::Button)
            .filter_map(|(_, node)| {
                let bounds = node.bounds()?;
                let rect = egui::Rect::from_min_max(
                    point(bounds.x0, bounds.y0),
                    point(bounds.x1, bounds.y1),
                );
                let role = fills
                    .iter()
                    .find(|(_, found)| found.iter().any(|fill| fill.contains(rect.center())))
                    .map(|(role, _)| *role);
                Some(Drawn {
                    name: node.label()?.to_owned(),
                    rect,
                    role,
                })
            })
            .collect()
    }

    /// The names of the buttons in the destructive role.
    pub fn destructive(drawn: &[Drawn]) -> Vec<&str> {
        let found = drawn
            .iter()
            .filter(|button| button.role == Some(ActionRole::Destructive));
        found.map(|button| button.name.as_str()).collect()
    }

    /// The role of the button named `name`, which must be drawn.
    pub fn role_of(drawn: &[Drawn], name: &str) -> Option<ActionRole> {
        let found = drawn.iter().find(|button| button.name == name);
        found.unwrap_or_else(|| panic!("no button {name:?}")).role
    }

    /// The role of the accept button of the dialog that is open: the button on
    /// the row of Cancel, not a button of the page that has the same name.
    pub fn accept_role(drawn: &[Drawn], accept: &str, cancel: &str) -> Option<ActionRole> {
        let cancel = drawn.iter().find(|button| button.name == cancel);
        let cancel = cancel.expect("the dialog is open");
        let beside = |button: &&Drawn| {
            button.name == accept && (button.rect.center().y - cancel.rect.center().y).abs() < 1.0
        };
        drawn.iter().find(beside).expect("an accept").role
    }
}

use crate::widgets::button::ActionRole;

/// The settings page with its mode and statuses answered.
fn with_statuses(language: Language, rows: Vec<SpecialStatusView>) -> (Screen, Model) {
    use super::worker::{Reply, Request};
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    let queued = std::mem::take(&mut screen.commands);
    for command in queued {
        let Command::Settings(tag, request) = command else {
            continue;
        };
        let reply = match request {
            Request::Workflow => Reply::Workflow(WorkflowView {
                mode: Coded {
                    value: Some(WorkflowMode::Mixed),
                    code: "mixed".to_owned(),
                    needs_review: false,
                },
                revision: 4,
                projects: 0,
                jobs: 0,
            }),
            Request::Statuses(_) => Reply::Statuses(rows.clone()),
            other => panic!("not a read: {other:?}"),
        };
        model.apply(tag, Ok(reply));
    }
    screen.settle(&mut model);
    (screen, model)
}

fn waiting(archived: bool) -> SpecialStatusView {
    SpecialStatusView {
        id: SpecialStatusId(RecordId::from_bytes([1; 16])),
        name: "Waiting".to_owned(),
        colour: Coded {
            value: Some(StatusColour::Amber),
            code: "amber".to_owned(),
            needs_review: false,
        },
        applies_to: Coded {
            value: Some(AppliesTo::Both),
            code: "both".to_owned(),
            needs_review: false,
        },
        archived_at: archived.then(|| UtcTimestamp::from_unix_millis(0).expect("a time")),
        revision: 3,
    }
}

fn buttons(screen: &mut Screen, model: &mut Model, dark: bool) -> Vec<roles::Drawn> {
    let language = screen.language;
    roles::buttons(
        model,
        (&mut screen.tags, &mut screen.commands),
        language,
        dark,
    )
}

/// FR-27, FR-28: archiving a status and the accept of its dialog are
/// destructive; new and edit are not.
#[test]
fn archiving_a_status_is_destructive_in_the_row_and_in_its_dialog() {
    for dark in roles::THEMES {
        let (mut screen, mut model) = with_statuses(Language::En, vec![waiting(false)]);
        screen.press(&mut model, "Waiting");
        let page = buttons(&mut screen, &mut model, dark);
        let archive = screen.tr("settings.status.archive");
        let destructive = roles::destructive(&page);
        assert!(destructive.contains(&archive.as_str()), "dark: {dark}");
        for neighbour in ["settings.status.new", "settings.status.edit"] {
            let name = screen.tr(neighbour);
            assert!(!destructive.contains(&name.as_str()), "{neighbour}");
            assert_eq!(roles::role_of(&page, &name), None, "{neighbour}");
        }

        screen.press(&mut model, &archive);
        let dialog = buttons(&mut screen, &mut model, dark);
        let accept = screen.tr("settings.status.archive_accept");
        let cancel = screen.tr("policy.confirm.cancel");
        assert_eq!(
            roles::accept_role(&dialog, &accept, &cancel),
            Some(ActionRole::Destructive),
            "dark: {dark}"
        );
    }
}

/// TASK-29: the numbering sequences and the special statuses on the grid core,
/// drawn at the wide window size inside a scrolling page as the shell does.
mod lists {
    use eframe::egui::{
        self,
        accesskit::{Node, NodeId, Role},
    };
    use wl_backend_api::*;

    use super::super::numbering::{self, Key};
    use super::super::worker::{Reply, Request};
    use super::super::{Model, model::Intent};
    use crate::features::{Context, Feature};
    use crate::layout_tests::Size;
    use crate::messages::Failure;
    use crate::widgets::grid::SelectionMode;
    use crate::widgets::grid::view::row_id;
    use crate::worker::{Command, Tags};

    const STATUSES: &str = "special-statuses";
    const SEQUENCES: &str = "numbering-sequences";

    fn status_id(n: u8) -> SpecialStatusId {
        SpecialStatusId(RecordId::from_bytes([n; 16]))
    }

    fn sequence_id(n: u8) -> NumberingId {
        NumberingId(RecordId::from_bytes([n; 16]))
    }

    fn status(n: u8, archived: bool) -> SpecialStatusView {
        SpecialStatusView {
            id: status_id(n),
            name: format!("Status {n:02}"),
            ..super::waiting(archived)
        }
    }

    /// Sequence 1 is an invoice one, sequence 2 a credit note one.
    fn sequence(n: u8) -> NumberingView {
        let credit = n.is_multiple_of(2);
        NumberingView {
            id: Some(sequence_id(n)),
            state: NumberingState::Active,
            kind: if credit {
                DocumentKind::CreditNote
            } else {
                DocumentKind::Invoice
            },
            client: None,
            prefix: if credit { "NC-" } else { "" }.to_owned(),
            suffix: String::new(),
            min_digits: 4,
            reset: ResetPeriod::Yearly,
            counters: vec![NumberCounter {
                period: "2026".to_owned(),
                next_value: u64::from(n) + 7,
                last_number: Some(format!("2026-{n:04}")),
            }],
            example: format!("{}2026-{:04}", if credit { "NC-" } else { "" }, n + 7),
            revision: Some(3),
        }
    }

    fn default_credit() -> NumberingView {
        NumberingView {
            id: None,
            state: NumberingState::DefaultNotCreated,
            counters: Vec::new(),
            revision: None,
            ..sequence(2)
        }
    }

    fn tr(context: &'static str) -> String {
        crate::i18n::catalog(Language::En).tr(context).to_owned()
    }

    fn loaded(n: u64) -> String {
        let count = n.to_string();
        crate::i18n::catalog(Language::En).tr_plural("grid.footer.loaded", n, &[("n", &count)])
    }

    struct Bench {
        model: Model,
        ctx: egui::Context,
        tags: Tags,
        commands: Vec<Command>,
        nodes: Vec<(NodeId, Node)>,
        focus: NodeId,
        time: f64,
        statuses: std::result::Result<Vec<SpecialStatusView>, Failure>,
        sequences: std::result::Result<Vec<NumberingView>, Failure>,
        /// The two lists stay unanswered while set.
        held: bool,
        status_reads: usize,
        writes: usize,
    }

    impl Bench {
        fn with(statuses: Vec<SpecialStatusView>, sequences: Vec<NumberingView>) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut bench = Self {
                model: Model::default(),
                ctx,
                tags: Tags::default(),
                commands: Vec::new(),
                nodes: Vec::new(),
                focus: NodeId(0),
                time: 0.0,
                statuses: Ok(statuses),
                sequences: Ok(sequences),
                held: false,
                status_reads: 0,
                writes: 0,
            };
            bench.settle();
            bench
        }

        fn new() -> Self {
            Self::with(
                vec![status(1, false), status(2, false), status(3, false)],
                vec![sequence(1), sequence(2), default_credit()],
            )
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Size::Wide.dims(),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let (model, tags, commands) = (&mut self.model, &mut self.tags, &mut self.commands);
            let output = self.ctx.run(input, |ctx| {
                crate::widgets::scroll::pass_over(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(Language::En, tags, commands);
                    let area = egui::ScrollArea::vertical();
                    crate::widgets::scroll::show(ui, area, |ui| model.show(ui, &mut cx));
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            self.focus = update.focus;
            self.nodes = update.nodes;
        }

        fn answer(&mut self) {
            for command in std::mem::take(&mut self.commands) {
                match command {
                    Command::Settings(tag, Request::Workflow) => {
                        let view = WorkflowView {
                            mode: Coded {
                                value: Some(WorkflowMode::Mixed),
                                code: "mixed".to_owned(),
                                needs_review: false,
                            },
                            revision: 4,
                            projects: 0,
                            jobs: 0,
                        };
                        self.model.apply(tag, Ok(Reply::Workflow(view)));
                    }
                    Command::Settings(tag, Request::Statuses(_)) => {
                        self.status_reads += 1;
                        if !self.held {
                            let rows = self.statuses.clone().map(Reply::Statuses);
                            self.model.apply(tag, rows);
                        }
                    }
                    Command::Numbering(tag, numbering::Request::List) if !self.held => {
                        let rows = self.sequences.clone().map(|views| {
                            let listed = views
                                .into_iter()
                                .map(|view| numbering::Listed { view, client: None });
                            numbering::Reply::List(listed.collect())
                        });
                        self.model.numbering.apply(tag, rows);
                    }
                    Command::Numbering(_, numbering::Request::Write(_)) => self.writes += 1,
                    _ => {}
                }
            }
        }

        fn settle(&mut self) {
            // A later click is never the second of a double click.
            self.time += 1.0;
            for _ in 0..4 {
                self.frame(Vec::new());
                self.answer();
            }
            for _ in 0..3 {
                self.frame(Vec::new());
            }
        }

        fn act(&mut self, intent: Intent) {
            let mut cx = Context::new(Language::En, &mut self.tags, &mut self.commands);
            self.model.act(intent, &mut cx);
            self.settle();
        }

        fn texts(&self) -> Vec<String> {
            let texts = self.nodes.iter();
            let texts = texts.filter_map(|(_, node)| node.label().or_else(|| node.value()));
            texts.map(str::to_owned).collect()
        }

        fn contains(&self, part: &str) -> bool {
            self.texts().iter().any(|text| text.contains(part))
        }

        fn count(&self, text: &str) -> usize {
            let nodes = self
                .nodes
                .iter()
                .filter(|(_, node)| node.role() != Role::TextRun);
            let named =
                nodes.filter(|(_, node)| node.label().or_else(|| node.value()) == Some(text));
            named.count()
        }

        fn shows(&self, context: &'static str) -> bool {
            self.count(&tr(context)) > 0
        }

        fn rows(&self) -> Vec<&Node> {
            let nodes = self.nodes.iter().map(|(_, node)| node);
            nodes.filter(|node| node.role() == Role::Row).collect()
        }

        fn selected(&self) -> Vec<String> {
            let rows = self.rows().into_iter();
            rows.filter(|node| node.is_selected() == Some(true))
                .filter_map(|node| node.label().map(str::to_owned))
                .collect()
        }

        fn only_selected(&self, part: &str) {
            let selected = self.selected();
            assert!(
                selected.len() == 1 && selected[0].contains(part),
                "{part}: {selected:?}"
            );
        }

        fn rect(node: &Node) -> egui::Rect {
            let bounds = node.bounds().expect("bounds");
            egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            )
        }

        fn button(&self, context: &'static str) -> &Node {
            let name = tr(context);
            let found =
                self.nodes.iter().map(|(_, node)| node).find(|node| {
                    node.role() == Role::Button && node.label() == Some(name.as_str())
                });
            found.unwrap_or_else(|| panic!("no button {name:?}"))
        }

        fn enabled(&self, context: &'static str) -> bool {
            !self.button(context).is_disabled()
        }

        fn click_at(&mut self, at: egui::Pos2) {
            for pressed in [true, false] {
                let button = egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                self.frame(vec![egui::Event::PointerMoved(at), button]);
            }
        }

        fn row_rect(&self, salt: &str, id: &impl std::hash::Hash) -> egui::Rect {
            self.ctx
                .read_response(row_id(salt, id))
                .expect("a row")
                .rect
        }

        fn click_row(&mut self, salt: &str, id: &impl std::hash::Hash) {
            let at = self.row_rect(salt, id).center();
            self.click_at(at);
            self.settle();
        }

        fn double_click_row(&mut self, salt: &str, id: &impl std::hash::Hash) {
            let at = self.row_rect(salt, id).center();
            self.click_at(at);
            self.click_at(at);
            self.settle();
        }

        fn click(&mut self, context: &'static str) {
            let at = Self::rect(self.button(context)).center();
            self.click_at(at);
            self.settle();
        }

        fn key_with(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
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

        fn key(&mut self, key: egui::Key) {
            self.key_with(key, egui::Modifiers::NONE);
        }

        fn body(salt: &str) -> egui::Id {
            egui::Id::new((salt, "body"))
        }

        fn focus_body(&mut self, salt: &str) {
            let body = Self::body(salt);
            self.ctx.memory_mut(|memory| memory.request_focus(body));
            self.settle();
        }

        fn has_focus(&self, salt: &str) -> bool {
            self.ctx.memory(|memory| memory.has_focus(Self::body(salt)))
        }

        fn status_cursor(&self) -> Option<SpecialStatusId> {
            self.model.core.0.cursor().copied()
        }

        fn sequence_cursor(&self) -> Option<Key> {
            self.model.numbering.core.0.cursor().copied()
        }

        /// The shell's answer to the Cancel of an editor.
        fn close_editor(&mut self) {
            Feature::close_editor(&mut self.model);
            self.settle();
        }
    }

    #[test]
    fn fr_05_both_lists_are_grids_with_one_line_rows_a_header_and_a_loaded_count() {
        let mut bench = Bench::new();

        assert_eq!(bench.rows().len(), 6);
        for n in 1..=3 {
            assert_eq!(bench.row_rect(STATUSES, &status_id(n)).height(), 36.0);
        }
        for key in [
            Key::Sequence(sequence_id(1)),
            Key::Sequence(sequence_id(2)),
            Key::Default(1),
        ] {
            assert_eq!(bench.row_rect(SEQUENCES, &key).height(), 36.0);
        }
        assert!(bench.shows("field.special_status.name"));
        assert!(bench.shows("settings.numbering.column.document"));
        assert!(bench.contains(&loaded(3)));

        bench.click_row(SEQUENCES, &Key::Sequence(sequence_id(2)));

        bench.only_selected("NC-2026-0009");
        assert!(
            bench.model.numbering.editor.is_none(),
            "a click opens nothing"
        );
        assert!(bench.enabled("settings.numbering.edit"));
    }

    #[test]
    fn fr_05_a_click_on_a_status_selects_exactly_that_status() {
        let mut bench = Bench::new();

        bench.click_row(STATUSES, &status_id(2));

        bench.only_selected("Status 02");
        assert!(bench.model.edit.open.is_none(), "a click opens nothing");
        assert!(bench.enabled("settings.status.edit"));
    }

    #[test]
    fn fr_06_a_sequence_follows_a_refresh_and_leaves_with_its_record() {
        let mut bench = Bench::new();
        bench.click_row(SEQUENCES, &Key::Sequence(sequence_id(2)));

        bench.sequences = Ok(vec![sequence(2), sequence(1)]);
        bench.model.numbering.refresh();
        bench.settle();
        bench.only_selected("NC-2026-0009");
        assert!(bench.enabled("settings.numbering.edit"));

        bench.sequences = Ok(vec![sequence(1), default_credit()]);
        bench.model.numbering.refresh();
        bench.settle();

        assert_eq!(bench.selected(), Vec::<String>::new());
        assert!(bench.model.numbering.core.0.selection().is_empty());
        assert_eq!(bench.sequence_cursor(), None);
        for single in [
            "settings.numbering.edit",
            "settings.numbering.set_next",
            "settings.numbering.archive",
        ] {
            assert!(!bench.enabled(single), "{single}");
        }
    }

    #[test]
    fn fr_06_a_status_follows_a_refresh_and_leaves_with_its_record() {
        let mut bench = Bench::new();
        bench.click_row(STATUSES, &status_id(2));

        bench.statuses = Ok(vec![status(3, false), status(2, false), status(1, false)]);
        bench.act(Intent::Retry);
        bench.only_selected("Status 02");

        bench.statuses = Ok(vec![status(3, false), status(1, false)]);
        bench.act(Intent::Retry);

        assert_eq!(bench.selected(), Vec::<String>::new());
        assert!(bench.model.core.0.selection().is_empty());
        assert_eq!(bench.status_cursor(), None);
        assert!(!bench.enabled("settings.status.edit"));
        assert!(!bench.enabled("settings.status.archive"));
    }

    #[test]
    fn fr_07_the_statuses_are_one_tab_stop_and_enter_and_a_double_click_edit() {
        let mut bench = Bench::new();
        bench.focus_body(STATUSES);

        bench.key(egui::Key::ArrowDown);
        bench.key(egui::Key::ArrowDown);
        assert_eq!(bench.status_cursor(), Some(status_id(2)));
        bench.key(egui::Key::End);
        assert_eq!(bench.status_cursor(), Some(status_id(3)));
        bench.key(egui::Key::Home);
        assert_eq!(bench.status_cursor(), Some(status_id(1)));
        assert!(bench.selected().is_empty(), "moving selects nothing");

        bench.key(egui::Key::Tab);
        assert!(!bench.has_focus(STATUSES), "one Tab press leaves the grid");

        bench.focus_body(STATUSES);
        bench.key(egui::Key::Enter);
        let open = bench.model.edit.open.as_ref().expect("Enter edits");
        assert_eq!(open.draft.value().name, "Status 01");

        bench.close_editor();
        bench.double_click_row(STATUSES, &status_id(3));
        let open = bench
            .model
            .edit
            .open
            .as_ref()
            .expect("a double click edits");
        assert_eq!(open.draft.value().name, "Status 03");
    }

    #[test]
    fn fr_07_enter_and_a_double_click_edit_the_format_of_a_sequence() {
        let mut bench = Bench::new();
        bench.focus_body(SEQUENCES);

        bench.key(egui::Key::End);
        assert_eq!(bench.sequence_cursor(), Some(Key::Default(1)));
        bench.key(egui::Key::Home);
        bench.key(egui::Key::ArrowDown);
        assert_eq!(bench.sequence_cursor(), Some(Key::Sequence(sequence_id(2))));
        bench.key(egui::Key::Enter);
        let editor = bench.model.numbering.editor.as_ref().expect("Enter edits");
        assert!(matches!(
            editor.form,
            numbering::Form::Format { target: Some((id, 3)), .. } if id == sequence_id(2)
        ));

        bench.close_editor();
        bench.double_click_row(SEQUENCES, &Key::Sequence(sequence_id(1)));
        let editor = bench
            .model
            .numbering
            .editor
            .as_ref()
            .expect("a double click edits");
        assert!(matches!(
            editor.form,
            numbering::Form::Format { target: Some((id, 3)), .. } if id == sequence_id(1)
        ));
    }

    #[test]
    fn fr_14_an_empty_statuses_list_shows_its_text_and_no_grid() {
        let bench = Bench::with(Vec::new(), vec![sequence(1)]);

        assert!(bench.shows("shell.state.no_data"));
        assert!(!bench.shows("field.special_status.name"));
        assert!(!bench.contains(&loaded(0)));
        assert!(bench.shows("settings.numbering.column.document"));
    }

    #[test]
    fn fr_14_no_match_offers_to_clear_the_filter() {
        let mut bench = Bench::with(Vec::new(), vec![sequence(1)]);
        bench.statuses = Ok(Vec::new());
        bench.act(Intent::Filter(ArchivedFilter::Archived));

        assert!(bench.shows("shell.state.no_matches"));
        assert!(!bench.shows("shell.state.no_data"));

        bench.statuses = Ok(vec![status(1, false)]);
        bench.click("invoices.filter.clear");

        assert_eq!(bench.model.filter, ArchivedFilter::Active);
        assert_eq!(bench.rows().len(), 2);
    }

    #[test]
    fn fr_14_a_failed_first_page_is_an_error_with_retry_and_not_the_empty_text() {
        let mut bench = Bench::new();
        bench.statuses = Err(Failure::from(BackendError::Busy));
        bench.act(Intent::Retry);

        let message = Failure::from(BackendError::Busy).message(crate::i18n::catalog(Language::En));
        assert!(bench.contains(message));
        assert!(!bench.shows("shell.state.no_data"));
        assert!(!bench.shows("field.special_status.name"));

        bench.statuses = Ok(vec![status(1, false)]);
        bench.click("shell.state.retry");

        assert_eq!(bench.rows().len(), 4);
    }

    #[test]
    fn fr_14_a_failed_numbering_read_is_an_error_with_retry() {
        let mut bench = Bench::new();
        bench.sequences = Err(Failure::from(BackendError::Busy));
        bench.model.numbering.refresh();
        bench.settle();

        let message = Failure::from(BackendError::Busy).message(crate::i18n::catalog(Language::En));
        assert!(bench.contains(message));
        assert!(!bench.shows("settings.numbering.column.document"));
    }

    #[test]
    fn fr_14_a_pending_first_page_shows_one_loading_state_for_each_list() {
        let answered = Bench::new();
        let mut held = Bench::new();
        held.held = true;
        held.model.invalidate();
        held.settle();

        let loading = tr("shell.state.loading");
        assert_eq!(held.count(&loading), answered.count(&loading) + 2);
        assert!(!held.shows("grid.loading"));
        assert!(held.rows().is_empty());
    }

    #[test]
    fn fr_13_back_from_a_status_restores_selection_filter_and_position() {
        let mut bench = Bench::new();
        bench.statuses = Ok(vec![status(1, false), status(2, true), status(3, false)]);
        bench.act(Intent::Filter(ArchivedFilter::All));
        bench.click_row(STATUSES, &status_id(3));
        let before = bench.row_rect(STATUSES, &status_id(3));

        bench.click("settings.status.edit");
        assert!(bench.model.edit.open.is_some());
        bench.model.edit.discard();
        bench.close_editor();

        bench.only_selected("Status 03");
        assert_eq!(bench.row_rect(STATUSES, &status_id(3)), before);
        assert_eq!(bench.model.filter, ArchivedFilter::All);
    }

    #[test]
    fn fr_13_back_after_the_status_left_selects_nothing_and_says_no_error() {
        let mut bench = Bench::new();
        bench.click_row(STATUSES, &status_id(2));
        bench.click("settings.status.edit");

        bench.statuses = Ok(vec![status(1, false), status(3, false)]);
        bench.model.act(
            Intent::Retry,
            &mut Context::new(Language::En, &mut bench.tags, &mut bench.commands),
        );
        bench.model.edit.discard();
        bench.close_editor();

        assert_eq!(bench.rows().len(), 5);
        assert_eq!(bench.selected(), Vec::<String>::new());
        assert!(!bench.shows("shell.state.retry"));
    }

    #[test]
    fn fr_13_back_from_a_sequence_restores_the_selection() {
        let mut bench = Bench::new();
        bench.click_row(SEQUENCES, &Key::Sequence(sequence_id(2)));
        let before = bench.row_rect(SEQUENCES, &Key::Sequence(sequence_id(2)));

        bench.click("settings.numbering.edit");
        assert!(bench.model.numbering.editor.is_some());
        bench.close_editor();

        bench.only_selected("NC-2026-0009");
        assert_eq!(
            bench.row_rect(SEQUENCES, &Key::Sequence(sequence_id(2))),
            before
        );
    }

    #[test]
    fn fr_11_a_header_click_asks_for_nothing_and_offers_no_sort() {
        let mut bench = Bench::new();
        let title = tr("field.special_status.name");
        let header = bench.nodes.iter().map(|(_, node)| node);
        let at = header
            .filter(|node| node.label().or_else(|| node.value()) == Some(title.as_str()))
            .map(|node| Bench::rect(node).center())
            .next()
            .expect("a header");

        bench.click_at(at);
        bench.settle();

        assert_eq!(bench.status_reads, 1);
        let first = bench.row_rect(STATUSES, &status_id(1)).top();
        assert!(first < bench.row_rect(STATUSES, &status_id(2)).top());
        assert!(!bench.contains("Sort"));
    }

    /// FR-12: every settings list has a backend key, so none is read only. The
    /// defaults not yet created carry no identifier; their key is their
    /// document kind, which is unique among them.
    #[test]
    fn fr_12_every_settings_list_has_a_key_and_is_single_selection() {
        let bench = Bench::new();

        // settings/numbering.rs table (NumberingView.id, else the kind) and
        // settings/view.rs table (SpecialStatusView.id).
        assert_eq!(bench.model.numbering.core.0.mode(), SelectionMode::Single);
        assert_eq!(bench.model.core.0.mode(), SelectionMode::Single);
        let invoice = NumberingView {
            id: None,
            ..sequence(1)
        };
        let credit = default_credit();
        let keys = [Key::Default(0), Key::Default(1)];
        assert_ne!(keys[0], keys[1]);
        assert!(invoice.id.is_none() && credit.id.is_none());
    }

    #[test]
    fn fr_30_ctrl_s_in_a_sequence_editor_saves_and_is_gated_behind_a_modal() {
        let mut bench = Bench::new();
        bench.click("settings.numbering.new");
        assert!(bench.model.numbering.editor.is_some());

        bench.click("settings.numbering.choose_client");
        bench.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        assert_eq!(bench.writes, 0, "a modal is above the editor");

        bench.key(egui::Key::Escape);
        bench.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        assert_eq!(bench.writes, 1, "the commit bar saves");
    }

    #[test]
    fn the_settings_lists_name_no_legacy_grid_no_row_position_and_no_raw_key() {
        let sources = [
            include_str!("numbering.rs"),
            include_str!("model.rs"),
            include_str!("view.rs"),
        ];
        let banned = [
            "selected: Option<usize>",
            "Select(usize)",
            "Open(usize)",
            "Edit(usize)",
            "GridEvent",
            "grid::show",
            "grid::legacy",
            "consume_key",
        ];
        for source in sources {
            for text in banned {
                // The test names its own banned words.
                let used = source.matches(text).count();
                let named = source.matches(&format!("\"{text}\"")).count();
                assert_eq!(used, named, "{text}");
            }
        }
    }
}
