//! The shortcut registry and its modal gate (FR-16 to FR-25, NFR-08, EC-08).

use std::collections::HashSet;

use eframe::egui::{self, Key, Modifiers};
use wl_backend_api::Language;

use super::keys::{self, REGISTRY, Shortcut, When};
use super::{Guard, Leave, Route, Shell, Tags};
use crate::acceptance_tests::{LANGUAGES, Window};
use crate::features::Context;
use crate::i18n::{Catalog, catalog};
use crate::layout_tests::Size;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form;
use crate::widgets::picker::Picker;
use crate::worker::Command;

fn command_shift() -> Modifiers {
    Modifiers::COMMAND | Modifiers::SHIFT
}

/// The chord of every shortcut, as the owner presses it (bible 4.4, AM-15).
fn chords() -> [(Shortcut, Modifiers, Key); 11] {
    [
        (Shortcut::New, Modifiers::COMMAND, Key::N),
        (Shortcut::Save, Modifiers::COMMAND, Key::S),
        (Shortcut::LocalSearch, Modifiers::COMMAND, Key::F),
        (Shortcut::GlobalSearch, command_shift(), Key::F),
        (Shortcut::CloseRecord, Modifiers::COMMAND, Key::W),
        (Shortcut::NextRecord, Modifiers::COMMAND, Key::Tab),
        (Shortcut::PreviousRecord, command_shift(), Key::Tab),
        (Shortcut::Back, Modifiers::ALT, Key::ArrowLeft),
        (Shortcut::Help, Modifiers::NONE, Key::F1),
        (Shortcut::Escape, Modifiers::NONE, Key::Escape),
        (Shortcut::Undo, Modifiers::COMMAND, Key::Z),
    ]
}

fn press(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn input(size: egui::Vec2, events: Vec<egui::Event>) -> egui::RawInput {
    let held = events.iter().find_map(|event| match event {
        egui::Event::Key { modifiers, .. } => Some(*modifiers),
        _ => None,
    });
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        modifiers: held.unwrap_or_default(),
        events,
        ..Default::default()
    }
}

fn frame<R>(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut add = Some(add);
    let mut result = None;
    let _ = ctx.run(input(egui::vec2(900.0, 640.0), events), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(add) = add.take() {
                result = Some(add(ui));
            }
        });
    });
    result.expect("one pass")
}

/// What `take_shell` makes of one chord.
fn resolved(modifiers: Modifiers, key: Key) -> Option<Shortcut> {
    let ctx = egui::Context::default();
    frame(&ctx, vec![press(key, modifiers)], |ui| keys::take_shell(ui))
}

#[test]
fn the_registry_has_eleven_distinct_bindings_and_no_ctrl_k() {
    assert_eq!(REGISTRY.len(), 11);
    let mut chords = HashSet::new();
    let mut shortcuts = HashSet::new();
    for binding in REGISTRY {
        let when = matches!(binding.when, When::NoTextFocus);
        assert!(chords.insert((binding.modifiers, binding.key, when)));
        assert!(shortcuts.insert(binding.shortcut));
        assert_ne!(
            (binding.modifiers, binding.key),
            (Modifiers::COMMAND, Key::K)
        );
    }
}

#[test]
fn longer_chords_are_listed_before_shorter_ones_on_the_same_key() {
    let at = |shortcut| REGISTRY.iter().position(|b| b.shortcut == shortcut);
    assert!(at(Shortcut::GlobalSearch) < at(Shortcut::LocalSearch));
    assert!(at(Shortcut::PreviousRecord) < at(Shortcut::NextRecord));
}

#[test]
fn the_longer_chord_never_resolves_to_the_shorter_one() {
    assert_eq!(
        resolved(command_shift(), Key::F),
        Some(Shortcut::GlobalSearch)
    );
    assert_eq!(
        resolved(command_shift(), Key::Tab),
        Some(Shortcut::PreviousRecord)
    );
    let ctx = egui::Context::default();
    frame(&ctx, vec![press(Key::F, command_shift())], |ui| {
        assert!(!keys::take(ui, Shortcut::LocalSearch));
        assert!(keys::take(ui, Shortcut::GlobalSearch));
    });
}

#[test]
fn take_consumes_a_pressed_shortcut_exactly_once() {
    let ctx = egui::Context::default();
    for (shortcut, modifiers, key) in chords() {
        frame(&ctx, vec![press(key, modifiers)], |ui| {
            assert!(keys::take(ui, shortcut), "{shortcut:?}");
            assert!(!keys::take(ui, shortcut), "{shortcut:?} twice");
        });
    }
}

#[test]
fn take_leaves_the_key_in_the_queue_behind_a_modal() {
    let ctx = egui::Context::default();
    form::set_shell_modal(&ctx, true);
    for (shortcut, modifiers, key) in chords() {
        frame(&ctx, vec![press(key, modifiers)], |ui| {
            assert!(!keys::take(ui, shortcut), "{shortcut:?}");
            assert!(ui.input(|input| input.key_pressed(key)), "{shortcut:?}");
        });
    }
}

#[test]
fn undo_and_record_cycling_wait_while_a_text_edit_has_the_focus() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    frame(&ctx, Vec::new(), |ui| {
        ui.text_edit_singleline(&mut text).request_focus();
    });
    frame(&ctx, Vec::new(), |ui| {
        ui.text_edit_singleline(&mut text);
    });
    let waiting = [
        (Shortcut::Undo, Modifiers::COMMAND, Key::Z),
        (Shortcut::NextRecord, Modifiers::COMMAND, Key::Tab),
        (Shortcut::PreviousRecord, command_shift(), Key::Tab),
    ];
    for (shortcut, modifiers, key) in waiting {
        frame(&ctx, vec![press(key, modifiers)], |ui| {
            assert!(!keys::take(ui, shortcut), "{shortcut:?}");
            ui.text_edit_singleline(&mut text).request_focus();
        });
    }
}

#[test]
fn undo_acts_while_a_button_has_the_focus() {
    let ctx = egui::Context::default();
    frame(&ctx, Vec::new(), |ui| ui.button("any").request_focus());
    frame(&ctx, vec![press(Key::Z, Modifiers::COMMAND)], |ui| {
        assert!(keys::take(ui, Shortcut::Undo));
        let _ = ui.button("any");
    });
}

#[test]
fn take_shell_returns_the_shell_shortcuts_and_never_save_or_undo() {
    for (shortcut, modifiers, key) in chords() {
        let shell = !matches!(shortcut, Shortcut::Save | Shortcut::Undo);
        assert_eq!(resolved(modifiers, key), shell.then_some(shortcut));
    }
    let ctx = egui::Context::default();
    assert_eq!(frame(&ctx, Vec::new(), |ui| keys::take_shell(ui)), None);
}

#[test]
fn take_shell_returns_nothing_while_a_modal_is_open() {
    let ctx = egui::Context::default();
    form::set_shell_modal(&ctx, true);
    for (_, modifiers, key) in chords() {
        let events = vec![press(key, modifiers)];
        assert_eq!(frame(&ctx, events, |ui| keys::take_shell(ui)), None);
    }
}

#[test]
fn escape_is_left_to_an_open_popup() {
    let ctx = egui::Context::default();
    let id = egui::Id::new("popup");
    frame(&ctx, Vec::new(), |ui| {
        egui::Popup::open_id(ui.ctx(), id);
    });
    frame(&ctx, vec![press(Key::Escape, Modifiers::NONE)], |ui| {
        assert_eq!(keys::take_shell(ui), None);
        assert!(ui.input(|input| input.key_pressed(Key::Escape)));
    });
}

/// A dirty form for the V43 dialog.
struct Unsaved;

impl super::guard::Subject for Unsaved {
    fn is_dirty(&mut self) -> bool {
        true
    }
    fn is_saving(&mut self) -> bool {
        false
    }
    fn save(&mut self, _: &mut Context) {}
    fn discard(&mut self) {}
}

/// Draws one kind of modal above the page.
type Draw = Box<dyn FnMut(&egui::Context)>;

fn modals() -> Vec<(&'static str, Draw)> {
    let texts = catalog(Language::En);
    let confirmation: Draw = Box::new(move |ctx| {
        let asked = Confirmation {
            id: "archive",
            title: "Archive",
            consequences: &["It stays in history."],
            accept: "Archive",
            role: crate::widgets::button::ActionRole::Primary,
        };
        dialog::show(ctx, &asked, &mut false, texts);
    });
    let mut guard = Guard::default();
    assert_eq!(guard.request(Leave::Close, true), None);
    let unsaved: Draw = Box::new(move |ctx| {
        let (mut tags, mut commands) = (Tags::default(), Vec::<Command>::new());
        let mut cx = Context::new(Language::En, &mut tags, &mut commands);
        guard.show(ctx, &mut Unsaved, &mut cx);
    });
    let mut help = crate::help::Help::default();
    let mut shell = Shell::default();
    help.open();
    let help: Draw = Box::new(move |ctx| {
        help.pass(ctx, Language::En, &mut shell, &mut Vec::new());
    });
    let mut picker = Picker::<u8>::default();
    picker.open();
    let picker: Draw = Box::new(move |ctx| {
        picker.show(ctx, "Choose", None, texts);
    });
    vec![
        ("C51", confirmation),
        ("V43", unsaved),
        ("V93", help),
        ("picker", picker),
    ]
}

#[test]
fn a_modal_counts_from_the_frame_after_its_first_draw_until_after_it_closes() {
    for (name, mut draw) in modals() {
        let ctx = egui::Context::default();
        let mut step = |shown: bool| {
            frame(&ctx, Vec::new(), |ui| {
                let open = form::modal_open(ui);
                if shown {
                    draw(ui.ctx());
                }
                open
            })
        };
        assert!(!step(true), "{name}: the frame it is first requested");
        assert!(step(true), "{name}: the next frame");
        step(false);
        assert!(!step(false), "{name}: the frame after it closed");
    }
}

fn shown_nodes(window: &Window, context: &'static str) -> bool {
    let wanted = window.tr(context);
    window.texts().contains(&wanted)
}

/// A C51 confirmation over the unit list, with the overlay drawer open.
fn confirmation_over_an_open_drawer(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.go(Route::Catalog);
    window.press("catalog.tab.units");
    window.select_row("word");
    window.press("shell.navigation.menu");
    window.press("catalog.archive");
    assert!(shown_nodes(&window, "catalog.confirm.archive_title"));
    assert!(shown_nodes(&window, "clients.title"), "the drawer is open");
    window
}

#[test]
fn no_shortcut_acts_behind_a_c51_confirmation() {
    for language in LANGUAGES {
        let mut window = confirmation_over_an_open_drawer(language);
        window.key(Key::ArrowLeft, Modifiers::ALT);
        window.key(Key::W, Modifiers::COMMAND);
        assert_eq!(window.app.shell.routes.current(), Route::Catalog);
        assert!(shown_nodes(&window, "catalog.confirm.archive_title"));
        window.key(Key::Escape, Modifiers::NONE);
        assert!(!shown_nodes(&window, "catalog.confirm.archive_title"));
        assert!(
            shown_nodes(&window, "clients.title"),
            "{language:?}: drawer"
        );
        assert_eq!(window.app.shell.routes.current(), Route::Catalog);
        window.key(Key::Escape, Modifiers::NONE);
        assert!(!shown_nodes(&window, "clients.title"), "{language:?}");
        window.key(Key::ArrowLeft, Modifiers::ALT);
        assert_ne!(window.app.shell.routes.current(), Route::Catalog);
    }
}

/// One frame of the whole window at the wide size.
fn wide(window: &mut Window, events: Vec<egui::Event>) {
    let app = &mut window.app;
    let size = egui::vec2(1440.0, 900.0);
    let _ = window.ctx.run(input(size, events), |ctx| app.draw(ctx));
}

#[test]
fn ctrl_k_changes_no_focus_route_or_request() {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    wide(&mut window, Vec::new());
    wide(&mut window, Vec::new());
    let _ = window.commands.try_iter().count();
    let focus = window.ctx.memory(|memory| memory.focused());
    let route = window.app.shell.routes.current();
    wide(&mut window, vec![press(Key::K, Modifiers::COMMAND)]);
    wide(&mut window, Vec::new());
    assert_eq!(window.ctx.memory(|memory| memory.focused()), focus);
    assert_eq!(window.app.shell.routes.current(), route);
    assert_eq!(window.commands.try_iter().count(), 0);

    wide(&mut window, vec![press(Key::F, command_shift())]);
    wide(&mut window, Vec::new());
    let entry = Some(egui::Id::new("search-entry"));
    assert_eq!(window.ctx.memory(|memory| memory.focused()), entry);
}

#[test]
fn no_catalog_names_ctrl_k() {
    fn check(folder: &std::path::Path) {
        for entry in std::fs::read_dir(folder).expect("the catalogs") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                check(&path);
            } else {
                let text = std::fs::read_to_string(&path).expect("a text");
                assert!(!text.contains("Ctrl+K"), "{}", path.display());
            }
        }
    }
    check(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales"));
}

#[test]
fn the_help_dialog_lists_every_binding_in_the_language_of_the_window() {
    for language in LANGUAGES {
        let mut window = Window::open(language, 1.0, Size::Min);
        window.key(Key::F1, Modifiers::NONE);
        assert!(window.app.help.is_open());
        let shown = window.texts();
        let texts = catalog(language);
        for binding in REGISTRY {
            for context in [binding.keys_text, binding.action_text] {
                let wanted = texts.tr(context);
                assert_ne!(wanted, context, "{language:?}: missing");
                assert!(
                    shown.iter().any(|text| text == wanted),
                    "{language:?}: {wanted}"
                );
            }
        }
        assert!(!shown.iter().any(|text| text.starts_with("help.")));
    }
}

#[test]
fn a_hint_names_the_action_and_its_keys() {
    for (language, keys) in [(Language::En, "Ctrl+N"), (Language::It, "Ctrl+N")] {
        let texts = catalog(language);
        let name = texts.tr("help.shortcut.new");
        assert_eq!(keys::hint(Shortcut::New, texts), format!("{name} ({keys})"));
    }
    let italian = keys::hint(Shortcut::GlobalSearch, catalog(Language::It));
    assert!(italian.ends_with("(Ctrl+Maiusc+F)"), "{italian}");
}

#[test]
fn a_hint_without_its_catalog_entries_is_the_keys_and_never_a_context() {
    let empty = Catalog::new(&[], &[]);
    let empty: &'static Catalog = Box::leak(Box::new(empty));
    for binding in REGISTRY {
        let hint = keys::hint(binding.shortcut, empty);
        assert!(!hint.is_empty());
        assert!(!hint.contains("help."), "{hint}");
    }
    assert_eq!(keys::hint(Shortcut::GlobalSearch, empty), "Ctrl+Shift+F");
}
