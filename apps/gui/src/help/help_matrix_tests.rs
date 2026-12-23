//! The V93 shortcut list and the tooltips of the shortcuts (FR-25, FR-26),
//! read from the whole window in both languages. The file belongs to the help
//! module and is declared from `shell` with the other shortcut acceptance
//! tests (the task lists `shell/mod.rs` only).

use std::collections::BTreeSet;

use eframe::egui::{self, Key, Modifiers};
use wl_backend_api::Language;

use super::Route;
use super::keys::{self, REGISTRY, Shortcut};
use super::keys_matrix_tests::NEW_BUTTONS;
use crate::acceptance_tests::{LANGUAGES, Window};
use crate::i18n::catalog;
use crate::layout_tests::Size;

fn open_help(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.key(Key::F1, Modifiers::NONE);
    assert!(window.app.help.is_open());
    window
}

/// What looks like a key display: short, and named as a key.
fn looks_like_keys(text: &str) -> bool {
    let named = text.starts_with("Ctrl+") || text.starts_with("Alt+");
    text.chars().count() < 32 && (named || text == "F1" || text == "Esc")
}

#[test]
fn the_help_list_shows_the_keys_of_exactly_the_registry_rows() {
    for language in LANGUAGES {
        let texts = catalog(language);
        let wanted: BTreeSet<String> = REGISTRY
            .iter()
            .map(|binding| keys::key_display(binding, texts))
            .collect();
        let window = open_help(language);
        let shown: BTreeSet<String> = window
            .texts()
            .into_iter()
            .filter(|text| looks_like_keys(text))
            .collect();
        assert_eq!(
            wanted.len(),
            11,
            "{language:?}: eleven distinct key displays"
        );
        assert_eq!(shown, wanted, "{language:?}");
    }
}

#[test]
fn every_registry_row_names_its_action_in_the_language_of_the_window() {
    for language in LANGUAGES {
        let texts = catalog(language);
        let window = open_help(language);
        let shown = window.texts();
        for binding in REGISTRY {
            let action = texts.tr(binding.action_text);
            assert_ne!(action, binding.action_text, "{language:?}: untranslated");
            assert!(
                shown.iter().any(|text| text == action),
                "{language:?}: {action}"
            );
        }
    }
}

#[test]
fn the_help_list_shows_no_catalog_context_and_no_ctrl_k() {
    for language in LANGUAGES {
        let window = open_help(language);
        let raw = window
            .texts()
            .into_iter()
            .find(|text| text.starts_with("help."));
        assert_eq!(raw, None, "{language:?}");
        assert!(!window.texts().iter().any(|text| text.contains("Ctrl+K")));
    }
}

/// The tooltip text on screen after the pointer rests on the middle of a rect.
fn hovered(window: &mut Window, over: egui::Pos2) -> Vec<String> {
    window.frame(vec![egui::Event::PointerMoved(over)], false);
    for _ in 0..60 {
        window.frame(Vec::new(), false);
    }
    window.texts()
}

fn centre_of(window: &Window, name: &str) -> egui::Pos2 {
    let bounds = window
        .tree()
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (window.name_of(node) == name)
                .then(|| node.bounds())
                .flatten()
        })
        .unwrap_or_else(|| panic!("no control named {name:?}"));
    egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    )
}

/// A wide window on a route whose list has rows, so that its own New button
/// is drawn and not the one of the empty-list panel (C47).
fn window_on(language: Language, route: Route) -> Window {
    let mut window = Window::open(language, 1.0, Size::Wide);
    window.world.finance.complete();
    window.world.backed = true;
    window.show(route);
    window
}

#[test]
fn every_new_button_shows_its_shortcut_in_a_tooltip_in_both_languages() {
    let mut failures = Vec::new();
    for language in LANGUAGES {
        let wanted = keys::hint(Shortcut::New, catalog(language));
        for (route, context) in NEW_BUTTONS {
            let mut window = window_on(language, route);
            let name = window.tr(context);
            let over = centre_of(&window, &name);
            if !hovered(&mut window, over).contains(&wanted) {
                failures.push(format!("{language:?} {route:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_local_search_shows_its_shortcut_in_a_tooltip_in_both_languages() {
    let mut failures = Vec::new();
    for language in LANGUAGES {
        let wanted = keys::hint(Shortcut::LocalSearch, catalog(language));
        for route in [Route::Clients, Route::Jobs, Route::Invoices] {
            let mut window = window_on(language, route);
            let field = window
                .app
                .shell
                .features
                .get(route)
                .and_then(|m| m.local_search());
            let rect = field
                .and_then(|id| window.ctx.read_response(id))
                .map(|r| r.rect);
            let over = rect.map(|rect| rect.center()).expect("the field was drawn");
            if !hovered(&mut window, over).contains(&wanted) {
                failures.push(format!("{language:?} {route:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
