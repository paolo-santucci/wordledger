//! The language and format preferences of V31: the language is stored through
//! the preference store and applied only once it is stored, the regional format
//! is its own setting, and the time zone is shown and never edited.

use eframe::egui::{self, accesskit};
use std::sync::mpsc;
use wl_backend_api::{
    BackendError, DatasetState, DatasetStatus, FormatRegion, Language, ThemeMode,
};

use super::preferences::{Choice, Preferences};
use crate::acceptance_tests::{Window as Sized, shows};
use crate::app::App;
use crate::features::Context;
use crate::layout_tests::Size;
use crate::messages::Failure;
use crate::shell::{Leave, Route};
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

    fn run(&mut self, events: Vec<egui::Event>, draw: impl FnMut(&egui::Context)) {
        self.run_under(None, events, draw);
    }

    /// One frame under this appearance of the operating system.
    fn run_under(
        &mut self,
        system: Option<egui::Theme>,
        events: Vec<egui::Event>,
        mut draw: impl FnMut(&egui::Context),
    ) {
        let input = egui::RawInput {
            system_theme: system,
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
    model: Preferences,
    tags: Tags,
    commands: Vec<Command>,
}

impl Group {
    fn new(region: FormatRegion) -> Self {
        let mut model = Preferences::default();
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
            self.model.show_formats(ui, &mut cx);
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
    assert!(group.model.region.select(FormatRegion::EnUs));
    group.model.apply(
        FormatRegion::EnUs,
        Err(Failure::Backend(BackendError::Storage)),
    );
    assert_eq!(group.model.region(), FormatRegion::It);
    assert!(group.model.region.select(FormatRegion::EnUs));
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

    window.choose("Lingua dell'interfaccia", "English");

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
    window.choose("Lingua dell'interfaccia", "English");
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
        theme: None,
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
        theme: None,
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

fn refusal() -> Failure {
    Failure::Backend(BackendError::Storage)
}

#[test]
fn fr_34_a_choice_waits_for_the_store_and_takes_one_write_at_a_time() {
    let mut choice = Choice::<ThemeMode>::default();
    assert!(!choice.select(ThemeMode::System), "already chosen");

    assert!(choice.select(ThemeMode::Dark));
    assert_eq!(choice.current, ThemeMode::System);
    assert_eq!(choice.shown(), ThemeMode::Dark);
    assert!(choice.is_pending());
    assert!(!choice.select(ThemeMode::Light), "a write is in flight");
    assert_eq!(choice.pending, Some(ThemeMode::Dark));

    assert!(!choice.answer(ThemeMode::Light, Ok(())), "not asked for");
    assert_eq!(choice.pending, Some(ThemeMode::Dark));
    assert!(choice.answer(ThemeMode::Dark, Ok(())));
    assert_eq!((choice.current, choice.pending), (ThemeMode::Dark, None));

    assert!(
        !choice.answer(ThemeMode::Light, Ok(())),
        "nothing is pending"
    );
    assert_eq!(choice.current, ThemeMode::Dark);
}

#[test]
fn fr_34_a_refused_choice_keeps_the_old_value_and_the_reason() {
    let mut choice = Choice::<ThemeMode>::default();
    assert!(choice.select(ThemeMode::Dark));

    assert!(!choice.answer(ThemeMode::Dark, Err(refusal())));

    assert_eq!((choice.current, choice.pending), (ThemeMode::System, None));
    assert_eq!(choice.failure, Some(refusal()));
    assert!(choice.select(ThemeMode::Dark), "it can be asked again");
    assert_eq!(choice.failure, None);
    choice.invalidate();
    assert!(!choice.is_pending());
}

fn ready(theme: Option<ThemeMode>) -> Event {
    Event::Loaded {
        generation: 0,
        language: Some(Language::It),
        format_region: None,
        theme,
        status: Ok(DatasetStatus {
            state: DatasetState::Ready { schema: 3 },
            supported_schema: 3,
            app_version: "0.0.0-test".to_owned(),
            synthetic: true,
            last_verified_backup: None,
            pre_upgrade_backup: None,
        }),
    }
}

impl Window {
    /// One frame under this appearance of the system; whether it is dark.
    fn dark_under(&mut self, system: egui::Theme) -> bool {
        let app = &mut self.app;
        self.frames
            .run_under(Some(system), Vec::new(), |ctx| app.draw(ctx));
        self.frames.ctx.style().visuals.dark_mode
    }

    /// The Preferences page of a ready dataset.
    fn preferences() -> Self {
        let mut window = Self::new();
        window.receive(ready(None));
        window.app.leave(Leave::To(Route::Settings));
        window.settle();
        window.click("Preferenze", accesskit::Role::Button);
        window.commands.try_iter().count();
        window
    }

    fn theme_commands(&self) -> Vec<ThemeMode> {
        self.commands
            .try_iter()
            .filter_map(|command| match command {
                Command::SetTheme(theme) => Some(theme),
                _ => None,
            })
            .collect()
    }

    fn choose(&mut self, row: &str, option: &str) {
        self.click(row, accesskit::Role::ComboBox);
        self.click(option, accesskit::Role::Button);
    }

    fn disabled(&self, name: &str, role: accesskit::Role) -> bool {
        let found = self.frames.named(name);
        let (id, _) = found.iter().find(|(_, found)| *found == role).expect(name);
        let nodes = &self.frames.tree().nodes;
        let (_, node) = nodes.iter().find(|(node, _)| node == id).expect(name);
        node.is_disabled()
    }

    fn selected(&self, combo: &str) -> String {
        let found = self.frames.named(combo);
        let (id, _) = found
            .iter()
            .find(|(_, role)| *role == accesskit::Role::ComboBox)
            .expect(combo);
        let nodes = &self.frames.tree().nodes;
        let (_, node) = nodes.iter().find(|(node, _)| node == id).expect(combo);
        node.value().unwrap_or_default().to_owned()
    }
}

#[test]
fn fr_35_the_stored_dark_theme_is_on_the_first_ready_frame() {
    let mut window = Window::new();
    // Before the profile is read the window follows the system.
    assert!(!window.dark_under(egui::Theme::Light));
    assert!(window.dark_under(egui::Theme::Dark));

    window
        .events
        .send(ready(Some(ThemeMode::Dark)))
        .expect("the window listens");

    assert!(window.dark_under(egui::Theme::Light), "a light ready frame");
}

#[test]
fn fr_35_no_stored_theme_follows_the_system() {
    let mut window = Window::new();
    window.receive(ready(None));

    assert!(window.dark_under(egui::Theme::Dark));
    assert!(!window.dark_under(egui::Theme::Light));
}

#[test]
fn fr_34_a_theme_applies_only_once_it_is_stored() {
    let mut window = Window::preferences();

    window.choose("Tema", "Scuro");

    assert_eq!(window.theme_commands(), [ThemeMode::Dark]);
    assert!(window.disabled("Tema", accesskit::Role::ComboBox));
    assert_eq!(window.selected("Tema"), "Scuro");
    assert!(!window.dark_under(egui::Theme::Light), "applied too early");

    window
        .events
        .send(Event::Preference(Preference::Theme(
            ThemeMode::Dark,
            Ok(()),
        )))
        .expect("the window listens");

    assert!(window.dark_under(egui::Theme::Light), "not in one frame");
}

#[test]
fn fr_34_a_refused_theme_stays_off_and_can_be_chosen_again() {
    let mut window = Window::preferences();
    window.choose("Tema", "Scuro");
    window.theme_commands();

    window.receive(Event::Preference(Preference::Theme(
        ThemeMode::Dark,
        Err(refusal()),
    )));

    assert!(!window.dark_under(egui::Theme::Light));
    assert!(window.shows("Impossibile salvare la preferenza"));
    assert!(!window.disabled("Tema", accesskit::Role::ComboBox));
    assert_eq!(window.selected("Tema"), "Sistema");

    window.choose("Tema", "Scuro");
    assert_eq!(window.theme_commands(), [ThemeMode::Dark]);
    assert!(!window.shows("Impossibile salvare la preferenza"));
    window.receive(Event::Preference(Preference::Theme(
        ThemeMode::Dark,
        Ok(()),
    )));
    assert!(window.dark_under(egui::Theme::Light));
}

#[test]
fn fr_37_the_ready_window_chooses_the_language_on_the_preferences_page_only() {
    let mut window = Window::new();
    window.receive(ready(None));
    window.app.leave(Leave::To(Route::Home));
    window.settle();

    for radio in ["Italiano", "English"] {
        let radios = window.frames.named(radio);
        assert!(
            radios
                .iter()
                .all(|(_, role)| *role != accesskit::Role::RadioButton),
            "{radio}"
        );
    }
    let combos = window.frames.named("Lingua dell'interfaccia");
    assert!(
        combos
            .iter()
            .all(|(_, role)| *role != accesskit::Role::ComboBox)
    );

    let mut window = Window::preferences();
    window.choose("Lingua dell'interfaccia", "English");

    assert_eq!(window.language_commands(), [Language::En]);
    assert!(window.disabled("Lingua dell'interfaccia", accesskit::Role::ComboBox));
    assert_eq!(window.app.language, Language::It);

    window.receive(Event::Preference(Preference::Language(
        Language::En,
        Ok(()),
    )));

    assert_eq!(window.app.language, Language::En);
    assert_eq!(window.selected("Interface language"), "English");
    assert!(window.language_commands().is_empty());
}

#[test]
fn fr_37_a_startup_choice_shows_on_the_page_and_a_refusal_keeps_it() {
    let mut window = Window::new();
    let combos = window.frames.named("Lingua dell'interfaccia");
    assert!(
        combos
            .iter()
            .any(|(_, role)| *role == accesskit::Role::ComboBox)
    );
    let radios = window.frames.named("English");
    assert!(
        radios
            .iter()
            .all(|(_, role)| *role != accesskit::Role::RadioButton)
    );

    window.choose("Lingua dell'interfaccia", "English");
    window.receive(Event::Preference(Preference::Language(
        Language::En,
        Err(refusal()),
    )));

    assert_eq!(window.language_commands(), [Language::En]);
    assert_eq!(window.selected("Lingua dell'interfaccia"), "Italiano");
    assert!(window.shows("Impossibile salvare la lingua"));

    window.choose("Lingua dell'interfaccia", "English");
    window.receive(Event::Preference(Preference::Language(
        Language::En,
        Ok(()),
    )));
    // The stored language read with the dataset is the one just stored.
    let Event::Loaded { status, .. } = ready(None) else {
        unreachable!("ready is a Loaded event")
    };
    window.receive(Event::Loaded {
        generation: 0,
        language: Some(Language::En),
        format_region: None,
        theme: None,
        status,
    });
    window.app.leave(Leave::To(Route::Settings));
    window.settle();
    window.click("Preferences", accesskit::Role::Button);

    assert_eq!(window.selected("Interface language"), "English");
}

#[test]
fn fr_37_the_settings_note_names_preferences_as_the_place_of_the_language() {
    let mut window = Window::new();
    window.receive(ready(None));
    window.app.leave(Leave::To(Route::Settings));
    window.settle();

    assert!(window.shows("La lingua dell'interfaccia si sceglie in Preferenze"));
    assert!(!window.shows("in alto nella finestra"));
}

#[test]
fn fr_37_the_window_has_no_language_wait_of_its_own() {
    let app = include_str!("../../app.rs");
    assert!(!app.contains("language_pending"));
    assert!(!app.contains("language_failure"));
}

#[test]
fn fr_33_the_page_offers_the_theme_and_the_language_only() {
    for (language, size) in [(Language::It, Size::Min), (Language::En, Size::Wide)] {
        let mut window = Sized::open(language, 1.0, size);
        window.show(Route::Settings);
        assert!(shows(&window, "settings.region.label"));
        assert!(shows(&window, "settings.timezone.label"));

        window.press("settings.preferences.open");

        let combos: Vec<String> = window
            .tree()
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::ComboBox)
            .map(|(_, node)| window.name_of(node))
            .collect();
        let expected = [
            window.tr("settings.preferences.theme"),
            window.tr("settings.preferences.language"),
        ];
        assert_eq!(combos, expected, "{size:?}");
        for gone in [
            "settings.region.label",
            "settings.timezone.label",
            "settings.status.title",
            "shell.commit.save",
        ] {
            assert!(!shows(&window, gone), "{gone}");
        }
        for text in window.texts() {
            for dead in [
                "Density",
                "Densità",
                "Text scale",
                "Scala del testo",
                "Notification",
                "Notific",
            ] {
                assert!(!text.contains(dead), "{text:?}");
            }
        }
        assert!(window.unnamed().is_empty(), "{:?}", window.unnamed());

        window.press("action.back");

        assert_eq!(window.app.shell.routes.current(), Route::Settings);
        assert!(shows(&window, "settings.status.title"));
    }
}

#[test]
fn fr_33_the_two_choices_list_every_value() {
    let mut window = Window::preferences();
    let options = |window: &Window, names: &[&str]| {
        names
            .iter()
            .filter(|name| {
                let found = window.frames.named(name);
                found
                    .iter()
                    .any(|(_, role)| *role == accesskit::Role::Button)
            })
            .count()
    };

    window.click("Tema", accesskit::Role::ComboBox);
    assert_eq!(options(&window, &["Sistema", "Chiaro", "Scuro"]), 3);
    window.click("Sistema", accesskit::Role::Button);

    window.click("Lingua dell'interfaccia", accesskit::Role::ComboBox);
    assert_eq!(options(&window, &["Italiano", "English"]), 2);
}

#[test]
fn fr_54_no_catalog_context_names_a_control_the_page_lacks() {
    let catalog = include_str!("../../../../../locales/fragments/settings.pot");
    for dead in ["density", "text_scale", "notification"] {
        assert!(!catalog.contains(dead), "{dead}");
    }
}

/// The audit of the harness has no scene of this page; these are its two checks
/// that apply: every control is inside the window and none overlaps another.
#[test]
fn nfr_09_the_page_fits_the_supported_windows() {
    for language in [Language::It, Language::En] {
        for size in [Size::Min, Size::Wide] {
            let mut window = Sized::open(language, 1.0, size);
            window.show(Route::Settings);
            window.press("settings.preferences.open");

            assert!(
                window.outside(false).is_empty(),
                "{:?}",
                window.outside(false)
            );
            let boxes: Vec<accesskit::Rect> = window
                .tree()
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == accesskit::Role::ComboBox)
                .filter_map(|(_, node)| node.bounds())
                .collect();
            assert_eq!(boxes.len(), 2);
            for bounds in &boxes {
                assert!(bounds.width() >= 144.0, "{language:?} {size:?} {bounds:?}");
            }
            assert!(
                boxes[0].y1 <= boxes[1].y0,
                "{language:?} {size:?} {boxes:?}"
            );
        }
    }
}
