//! The language and format preferences of V31: the language is stored through
//! the preference store and applied only once it is stored, the regional format
//! is its own setting, and the time zone is shown and never edited.

use eframe::egui::{self, accesskit};
use std::sync::mpsc;
use wl_backend_api::{BackendError, FormatRegion, Language};

use super::preferences::Model;
use crate::app::App;
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::{Command, Event, Preference, Tags};

/// Frames of one window with the accessibility tree, driven by action requests.
struct Frames {
    ctx: egui::Context,
    tree: Option<accesskit::TreeUpdate>,
}

impl Frames {
    fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self { ctx, tree: None }
    }

    fn run(&mut self, events: Vec<egui::Event>, mut draw: impl FnMut(&egui::Context)) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 1200.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run(input, |ctx| draw(ctx));
        self.tree = output.platform_output.accesskit_update.take();
    }

    /// Two quiet frames: popups and layout settle.
    fn settle(&mut self, mut draw: impl FnMut(&egui::Context)) {
        self.run(Vec::new(), &mut draw);
        self.run(Vec::new(), &mut draw);
    }

    fn tree(&self) -> &accesskit::TreeUpdate {
        self.tree.as_ref().expect("a tree")
    }

    fn name_of(&self, node: &accesskit::Node) -> String {
        let labelled = node.labelled_by().iter().find_map(|id| {
            let (_, label) = self.tree().nodes.iter().find(|(found, _)| found == id)?;
            label.label().or_else(|| label.value())
        });
        labelled
            .or_else(|| node.label())
            .or_else(|| node.value())
            .unwrap_or_default()
            .to_owned()
    }

    /// The nodes with this accessible name.
    fn named(&self, name: &str) -> Vec<(accesskit::NodeId, accesskit::Role)> {
        let nodes = self.tree().nodes.iter();
        let named = nodes.filter(|(_, node)| self.name_of(node) == name);
        named.map(|(id, node)| (*id, node.role())).collect()
    }

    /// Activates the control the way a screen reader does.
    fn click(&mut self, name: &str, role: accesskit::Role, draw: impl FnMut(&egui::Context)) {
        let target = self
            .named(name)
            .into_iter()
            .find(|(_, found)| *found == role)
            .unwrap_or_else(|| panic!("no {role:?} named {name:?}"))
            .0;
        let request = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target,
            data: None,
        };
        let events = vec![egui::Event::AccessKitActionRequest(request)];
        let mut draw = draw;
        self.run(events, &mut draw);
        self.settle(draw);
    }
}

struct Group {
    model: Model,
    tags: Tags,
    commands: Vec<Command>,
}

impl Group {
    fn new(region: FormatRegion) -> Self {
        let mut model = Model::default();
        model.loaded(region);
        Self {
            model,
            tags: Tags::default(),
            commands: Vec::new(),
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let mut cx = Context::new(Language::En, &mut self.tags, &mut self.commands);
            self.model.show(ui, &mut cx);
        });
    }
}

#[test]
fn fr_i18n_03_region_independent() {
    let mut group = Group::new(FormatRegion::It);
    let mut frames = Frames::new();
    frames.settle(|ctx| group.draw(ctx));

    frames.click("Number and date format", accesskit::Role::ComboBox, |ctx| {
        group.draw(ctx);
    });
    frames.click("English (United Kingdom)", accesskit::Role::Button, |ctx| {
        group.draw(ctx);
    });

    // Nothing else is asked for: no language, no client locale, no currency.
    assert!(
        matches!(
            group.commands.as_slice(),
            [Command::SetFormatRegion(FormatRegion::EnGb)]
        ),
        "{} commands",
        group.commands.len()
    );
}

#[test]
fn fr_i18n_03_the_region_is_shown_only_once_it_is_stored() {
    let mut group = Group::new(FormatRegion::It);
    group.model.apply(
        FormatRegion::EnUs,
        Err(Failure::Backend(BackendError::Storage)),
    );
    assert_eq!(group.model.region(), FormatRegion::It);
    group.model.apply(FormatRegion::EnUs, Ok(()));
    assert_eq!(group.model.region(), FormatRegion::EnUs);
}

#[test]
fn fr_i18n_03_the_time_zone_line_has_no_editable_control() {
    let mut group = Group::new(FormatRegion::It);
    let mut frames = Frames::new();
    frames.settle(|ctx| group.draw(ctx));

    let line = frames.named("Time zone");

    assert!(!line.is_empty(), "the time zone is not shown");
    for (_, role) in line {
        let editable = matches!(
            role,
            accesskit::Role::TextInput
                | accesskit::Role::MultilineTextInput
                | accesskit::Role::ComboBox
                | accesskit::Role::Button
        );
        assert!(!editable, "an editable time zone: {role:?}");
    }
}

#[test]
fn fr_i18n_03_what_is_set_elsewhere_is_said() {
    let mut group = Group::new(FormatRegion::It);
    let mut frames = Frames::new();
    frames.settle(|ctx| group.draw(ctx));

    let texts: Vec<String> = frames
        .tree()
        .nodes
        .iter()
        .flat_map(|(_, node)| [node.label(), node.value()])
        .flatten()
        .map(str::to_owned)
        .collect();

    let says = |part: &str| texts.iter().any(|text| text.contains(part));
    assert!(says("on the client"), "{texts:?}");
    assert!(says("restarted"), "{texts:?}");
}

struct Window {
    frames: Frames,
    app: App,
    commands: mpsc::Receiver<Command>,
    events: mpsc::Sender<Event>,
}

impl Window {
    fn new() -> Self {
        let frames = Frames::new();
        let (command_tx, commands) = mpsc::channel();
        let (events, event_rx) = mpsc::channel();
        let app = App::headless(&frames.ctx, command_tx, event_rx);
        let mut window = Self {
            frames,
            app,
            commands,
            events,
        };
        window.settle();
        window
    }

    fn settle(&mut self) {
        let app = &mut self.app;
        self.frames.settle(|ctx| app.draw(ctx));
    }

    fn click(&mut self, name: &str, role: accesskit::Role) {
        let app = &mut self.app;
        self.frames.click(name, role, |ctx| app.draw(ctx));
    }

    fn receive(&mut self, event: Event) {
        self.events.send(event).expect("the window listens");
        self.settle();
    }

    fn language_commands(&self) -> Vec<Language> {
        let asked = self.commands.try_iter();
        asked
            .filter_map(|command| match command {
                Command::SetLanguage(language) => Some(language),
                _ => None,
            })
            .collect()
    }

    fn shows(&self, text: &str) -> bool {
        let nodes = &self.frames.tree().nodes;
        nodes.iter().any(|(_, node)| {
            let texts = [node.label(), node.value()];
            texts
                .into_iter()
                .flatten()
                .any(|found| found.contains(text))
        })
    }
}

#[test]
fn fr_i18n_01_language_persisted() {
    let mut window = Window::new();
    assert_eq!(window.app.language, Language::It);

    window.click("English", accesskit::Role::RadioButton);

    // The choice goes to the preference store once; the window waits for it.
    assert_eq!(window.language_commands(), [Language::En]);
    assert_eq!(window.app.language, Language::It);

    window.receive(Event::Preference(Preference::Language(
        Language::En,
        Ok(()),
    )));
    assert_eq!(window.app.language, Language::En);
}

#[test]
fn fr_i18n_01_a_refused_write_keeps_the_language_and_says_so() {
    let mut window = Window::new();
    window.click("English", accesskit::Role::RadioButton);
    window.language_commands();

    let refused = Failure::Backend(BackendError::Storage);
    window.receive(Event::Preference(Preference::Language(
        Language::En,
        Err(refused),
    )));

    assert_eq!(window.app.language, Language::It);
    assert!(window.shows("Impossibile salvare la lingua"));
}

#[test]
fn fr_i18n_01_the_stored_language_is_read_at_start() {
    let mut window = Window::new();
    window.receive(Event::Loaded {
        generation: 0,
        language: Some(Language::En),
        format_region: Some(FormatRegion::EnGb),
        status: Err(Failure::Backend(BackendError::Storage)),
    });
    assert_eq!(window.app.language, Language::En);
    assert_eq!(
        window.app.shell.features.settings.preferences.region(),
        FormatRegion::EnGb
    );
}

/// Run by [fr_i18n_01_fresh_default] in a process whose locale is English.
#[test]
fn a_fresh_profile_starts_in_italian() {
    let mut window = Window::new();
    assert_eq!(window.app.language, Language::It);
    window.receive(Event::Loaded {
        generation: 0,
        language: Some(Language::default()),
        format_region: Some(FormatRegion::default()),
        status: Err(Failure::Backend(BackendError::Storage)),
    });
    assert_eq!(window.app.language, Language::It);
    assert!(window.shows("Italiano"));
}

#[test]
fn fr_i18n_01_fresh_default() {
    let probe = "features::settings::preferences_tests::a_fresh_profile_starts_in_italian";
    let exe = std::env::current_exe().expect("the test program");
    let output = std::process::Command::new(exe)
        .args(["--exact", probe, "--test-threads=1"])
        .env("LANG", "en_GB.UTF-8")
        .env("LC_ALL", "en_GB.UTF-8")
        .env("LANGUAGE", "en_GB:en")
        .output()
        .expect("the probe starts");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && report.contains("1 passed"),
        "{report}"
    );
}
