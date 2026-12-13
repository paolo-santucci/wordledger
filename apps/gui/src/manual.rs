//! The manual recovery guide shown from a damaged database (canon V139). The
//! text is embedded from `apps/gui/recovery`, a checked copy of
//! `docs/recovery`: packaging stages only the sources under `apps`.

use eframe::egui;
use wl_backend_api::Language;

use crate::i18n::Catalog;

const ITALIAN: &str = include_str!("../recovery/recovery.it.md");
const ENGLISH: &str = include_str!("../recovery/recovery.en.md");
const SECTION_GAP: f32 = 16.0;
const ACTION_HEIGHT: f32 = 36.0;

#[derive(Debug, PartialEq, Eq)]
pub enum Line<'a> {
    Heading(&'a str),
    Text(&'a str),
    /// A command or a table row: shown as written.
    Code(&'a str),
}

/// The introduction and the section of this operating system.
pub fn guide(language: Language, windows: bool) -> Vec<Line<'static>> {
    let source = match language {
        Language::It => ITALIAN,
        Language::En => ENGLISH,
    };
    let system = if windows { "Windows" } else { "Linux" };
    let mut shown = true;
    let mut code = false;
    let mut lines = Vec::new();
    for line in source.lines() {
        if line.starts_with("```") {
            code = !code;
        } else if code {
            if shown {
                lines.push(Line::Code(line));
            }
        } else if let Some(title) = line.strip_prefix("## ") {
            shown = title == system;
        } else if shown && !line.is_empty() {
            lines.push(match line.strip_prefix('#') {
                Some(title) => Line::Heading(title.trim_start_matches('#').trim()),
                None if line.starts_with('|') => Line::Code(line),
                None => Line::Text(line),
            });
        }
    }
    lines
}

/// `true` when the owner goes back. The guide text is selectable, to be copied.
pub fn show(
    ui: &mut egui::Ui,
    language: Language,
    copied_to: Option<&str>,
    texts: &'static Catalog,
    entered: bool,
) -> bool {
    let button =
        egui::Button::new(texts.tr("action.back")).min_size(egui::vec2(0.0, ACTION_HEIGHT));
    let back = ui.add(button);
    if entered {
        back.request_focus();
    }
    if let Some(location) = copied_to {
        ui.add_space(SECTION_GAP);
        ui.small(texts.tr("startup.row.copy_location"));
        ui.add(egui::Label::new(location).wrap());
    }
    ui.add_space(SECTION_GAP);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for line in guide(language, cfg!(windows)) {
            match line {
                Line::Heading(text) => ui.heading(text),
                Line::Text(text) => ui.label(text),
                Line::Code(text) => ui.monospace(text),
            };
        }
    });
    back.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    #[test]
    fn the_embedded_guides_are_the_documented_ones() {
        let gui = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (name, embedded) in [("recovery.it.md", ITALIAN), ("recovery.en.md", ENGLISH)] {
            let path = gui.join("../../docs/recovery").join(name);
            let documented = fs::read_to_string(&path).expect("a recovery guide");
            assert_eq!(embedded, documented, "copy {name} to apps/gui/recovery");
        }
    }

    #[test]
    fn each_system_sees_only_its_own_recover_commands() {
        for language in [Language::It, Language::En] {
            for (windows, own, other) in [
                (true, "Copy-Item", "cp -a "),
                (false, "cp -a ", "Copy-Item"),
            ] {
                let commands: Vec<&str> = guide(language, windows)
                    .into_iter()
                    .filter_map(|line| match line {
                        Line::Code(text) => Some(text),
                        _ => None,
                    })
                    .collect();
                assert!(commands.iter().any(|c| c.contains(".recover")));
                assert!(commands.iter().any(|c| c.starts_with(own)));
                assert!(!commands.iter().any(|c| c.starts_with(other)));
            }
        }
    }
}
