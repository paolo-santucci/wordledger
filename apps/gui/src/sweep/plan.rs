//! What the sweep captures, and the names of the files it writes. Every part
//! of a file name is a static token: nothing of the plan text reaches a path.

use wl_backend_api::{Language, ThemeMode};

use crate::shell::Route;

/// A plan line that stands for every scene.
pub const ALL: &str = "*";
/// The longest plan text kept in the index.
const SHOWN_LEN: usize = 48;

/// A screen the sweep can open: a module as it opens, named as the layout
/// harness names it (`layout_tests/scenes.rs`).
#[derive(Debug)]
pub struct SceneDef {
    pub route: Route,
    pub route_token: &'static str,
    pub name: &'static str,
}

pub const SCENES: [SceneDef; 27] = [
    SceneDef {
        route: Route::Home,
        route_token: "home",
        name: "home",
    },
    SceneDef {
        route: Route::Clients,
        route_token: "clients",
        name: "clients",
    },
    SceneDef {
        route: Route::Catalog,
        route_token: "catalog",
        name: "catalog groups",
    },
    SceneDef {
        route: Route::Prices,
        route_token: "prices",
        name: "prices",
    },
    SceneDef {
        route: Route::Projects,
        route_token: "projects",
        name: "projects",
    },
    SceneDef {
        route: Route::Jobs,
        route_token: "jobs",
        name: "jobs",
    },
    SceneDef {
        route: Route::Quotes,
        route_token: "quotes",
        name: "quotes",
    },
    SceneDef {
        route: Route::Invoices,
        route_token: "invoices",
        name: "invoices",
    },
    SceneDef {
        route: Route::CreditNotes,
        route_token: "credit-notes",
        name: "credit notes",
    },
    SceneDef {
        route: Route::Payments,
        route_token: "payments",
        name: "payments",
    },
    SceneDef {
        route: Route::Refunds,
        route_token: "refunds",
        name: "refunds",
    },
    SceneDef {
        route: Route::Batch,
        route_token: "batch",
        name: "batch",
    },
    SceneDef {
        route: Route::Accounts,
        route_token: "accounts",
        name: "accounts",
    },
    SceneDef {
        route: Route::Rates,
        route_token: "rates",
        name: "rates",
    },
    SceneDef {
        route: Route::Files,
        route_token: "files",
        name: "files",
    },
    SceneDef {
        route: Route::Templates,
        route_token: "templates",
        name: "templates",
    },
    SceneDef {
        route: Route::Documents,
        route_token: "documents",
        name: "documents",
    },
    SceneDef {
        route: Route::Proposals,
        route_token: "proposals",
        name: "proposals",
    },
    SceneDef {
        route: Route::Dashboard,
        route_token: "dashboard",
        name: "dashboard",
    },
    SceneDef {
        route: Route::Search,
        route_token: "search",
        name: "search",
    },
    SceneDef {
        route: Route::Calendar,
        route_token: "calendar",
        name: "calendar",
    },
    SceneDef {
        route: Route::Time,
        route_token: "time",
        name: "time",
    },
    SceneDef {
        route: Route::Knowledge,
        route_token: "knowledge",
        name: "knowledge",
    },
    SceneDef {
        route: Route::Transfer,
        route_token: "transfer",
        name: "transfer",
    },
    SceneDef {
        route: Route::Migration,
        route_token: "migration",
        name: "migration",
    },
    SceneDef {
        route: Route::Settings,
        route_token: "settings",
        name: "settings",
    },
    SceneDef {
        route: Route::Protection,
        route_token: "protection",
        name: "protection",
    },
];

/// One line of a plan.
#[derive(Debug)]
pub enum Entry {
    Scene(&'static SceneDef),
    /// A name that is no scene, cleaned for the index; never used in a path.
    Unknown(String),
}

/// One scene per line; a blank line and a line that starts with `#` are
/// skipped; `*` names every scene.
pub fn parse_plan(text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if line == ALL {
            entries.extend(SCENES.iter().map(Entry::Scene));
        } else if let Some(scene) = SCENES.iter().find(|scene| scene.name == line) {
            entries.push(Entry::Scene(scene));
        } else {
            entries.push(Entry::Unknown(shown(line)));
        }
    }
    entries
}

/// Plain text safe for the index: ASCII letters, digits, space, dot, dash and
/// underscore; anything else becomes `?`; cut at 48 characters.
pub fn shown(text: &str) -> String {
    text.chars()
        .take(SHOWN_LEN)
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_".contains(c) {
                c
            } else {
                '?'
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Min,
    Wide,
}

impl Size {
    pub fn token(self) -> &'static str {
        match self {
            Self::Min => "900x640",
            Self::Wide => "1440x900",
        }
    }

    pub fn inner(self) -> (f32, f32) {
        match self {
            Self::Min => (900.0, 640.0),
            Self::Wide => (1440.0, 900.0),
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        [Self::Min, Self::Wide]
            .into_iter()
            .find(|size| size.token() == token)
    }
}

pub fn language_token(language: Language) -> &'static str {
    match language {
        Language::It => "it",
        Language::En => "en",
    }
}

pub fn language_from_token(token: &str) -> Option<Language> {
    [Language::It, Language::En]
        .into_iter()
        .find(|l| language_token(*l) == token)
}

/// Only a light or a dark theme is swept; System follows the display.
pub fn theme_token(theme: ThemeMode) -> &'static str {
    match theme {
        ThemeMode::Dark => "dark",
        _ => "light",
    }
}

pub fn theme_from_token(token: &str) -> Option<ThemeMode> {
    match token {
        "light" => Some(ThemeMode::Light),
        "dark" => Some(ThemeMode::Dark),
        _ => None,
    }
}

/// `<route>-<scene>-<size>-<lang>-<theme>.png`, from static parts only.
pub fn file_name(scene: &SceneDef, size: Size, language: Language, theme: ThemeMode) -> String {
    format!(
        "{}-{}-{}-{}-{}.png",
        scene.route_token,
        scene.name.replace(' ', "-"),
        size.token(),
        language_token(language),
        theme_token(theme)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_has_a_scene_with_a_token_name() {
        for route in Route::ALL {
            assert!(SCENES.iter().any(|scene| scene.route == route), "{route:?}");
        }
        for scene in &SCENES {
            let safe = |s: &str| {
                s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'-' || b == b' ')
            };
            assert!(
                safe(scene.name) && safe(scene.route_token),
                "{}",
                scene.name
            );
        }
    }

    #[test]
    fn a_scene_name_becomes_a_file_name_of_fixed_tokens() {
        let scene = SCENES.iter().find(|s| s.name == "credit notes").unwrap();
        assert_eq!(
            file_name(scene, Size::Min, Language::It, ThemeMode::Dark),
            "credit-notes-credit-notes-900x640-it-dark.png"
        );
    }

    #[test]
    fn a_scene_that_does_not_exist_is_unknown_and_names_no_file() {
        let entries = parse_plan("home\nnot a scene\n");
        assert!(matches!(entries[0], Entry::Scene(s) if s.name == "home"));
        assert!(matches!(&entries[1], Entry::Unknown(text) if text == "not a scene"));
    }

    #[test]
    fn a_path_in_the_plan_cannot_leave_the_output_directory() {
        let entries = parse_plan("../x\n/etc/passwd\nhome/../../y\n");
        assert_eq!(entries.len(), 3);
        for entry in entries {
            let Entry::Unknown(text) = entry else {
                panic!("{entry:?}")
            };
            assert!(!text.contains('/'), "{text}");
        }
        assert_eq!(shown("../x"), "..?x");
    }

    #[test]
    fn the_index_text_is_bounded_and_plain() {
        let text = shown(&"a\u{202e}\n".repeat(100));
        assert!(text.chars().count() <= 48 && text.is_ascii());
    }

    #[test]
    fn a_star_names_every_scene_and_comments_are_skipped() {
        assert_eq!(parse_plan("# all\n\n*\n").len(), SCENES.len());
    }

    #[test]
    fn tokens_round_trip_and_unknown_ones_are_refused() {
        assert_eq!(Size::from_token("1440x900"), Some(Size::Wide));
        assert_eq!(Size::from_token("../x"), None);
        assert_eq!(language_from_token("en"), Some(Language::En));
        assert_eq!(language_from_token("fr"), None);
        assert_eq!(theme_from_token("dark"), Some(ThemeMode::Dark));
        assert_eq!(theme_from_token("system"), None);
    }
}
