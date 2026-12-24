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
    /// Opens the new-record editor of the route (Ctrl+N) and types into its
    /// first field before the capture.
    pub new_record: bool,
}

pub const SCENES: [SceneDef; 27] = [
    SceneDef {
        route: Route::Home,
        route_token: "home",
        name: "home",
        new_record: false,
    },
    SceneDef {
        route: Route::Clients,
        route_token: "clients",
        name: "clients",
        new_record: false,
    },
    SceneDef {
        route: Route::Catalog,
        route_token: "catalog",
        name: "catalog groups",
        new_record: false,
    },
    SceneDef {
        route: Route::Prices,
        route_token: "prices",
        name: "prices",
        new_record: false,
    },
    SceneDef {
        route: Route::Projects,
        route_token: "projects",
        name: "projects",
        new_record: false,
    },
    SceneDef {
        route: Route::Jobs,
        route_token: "jobs",
        name: "jobs",
        new_record: false,
    },
    SceneDef {
        route: Route::Quotes,
        route_token: "quotes",
        name: "quotes",
        new_record: false,
    },
    SceneDef {
        route: Route::Invoices,
        route_token: "invoices",
        name: "invoices",
        new_record: false,
    },
    SceneDef {
        route: Route::CreditNotes,
        route_token: "credit-notes",
        name: "credit notes",
        new_record: false,
    },
    SceneDef {
        route: Route::Payments,
        route_token: "payments",
        name: "payments",
        new_record: false,
    },
    SceneDef {
        route: Route::Refunds,
        route_token: "refunds",
        name: "refunds",
        new_record: false,
    },
    SceneDef {
        route: Route::Batch,
        route_token: "batch",
        name: "batch",
        new_record: false,
    },
    SceneDef {
        route: Route::Accounts,
        route_token: "accounts",
        name: "accounts",
        new_record: false,
    },
    SceneDef {
        route: Route::Rates,
        route_token: "rates",
        name: "rates",
        new_record: false,
    },
    SceneDef {
        route: Route::Files,
        route_token: "files",
        name: "files",
        new_record: false,
    },
    SceneDef {
        route: Route::Templates,
        route_token: "templates",
        name: "templates",
        new_record: false,
    },
    SceneDef {
        route: Route::Documents,
        route_token: "documents",
        name: "documents",
        new_record: false,
    },
    SceneDef {
        route: Route::Proposals,
        route_token: "proposals",
        name: "proposals",
        new_record: false,
    },
    SceneDef {
        route: Route::Dashboard,
        route_token: "dashboard",
        name: "dashboard",
        new_record: false,
    },
    SceneDef {
        route: Route::Search,
        route_token: "search",
        name: "search",
        new_record: false,
    },
    SceneDef {
        route: Route::Calendar,
        route_token: "calendar",
        name: "calendar",
        new_record: false,
    },
    SceneDef {
        route: Route::Time,
        route_token: "time",
        name: "time",
        new_record: false,
    },
    SceneDef {
        route: Route::Knowledge,
        route_token: "knowledge",
        name: "knowledge",
        new_record: false,
    },
    SceneDef {
        route: Route::Transfer,
        route_token: "transfer",
        name: "transfer",
        new_record: false,
    },
    SceneDef {
        route: Route::Migration,
        route_token: "migration",
        name: "migration",
        new_record: false,
    },
    SceneDef {
        route: Route::Settings,
        route_token: "settings",
        name: "settings",
        new_record: false,
    },
    SceneDef {
        route: Route::Protection,
        route_token: "protection",
        name: "protection",
        new_record: false,
    },
];

/// The editors a new record opens, by the shortcut every list route with a
/// New button shares (FR-18).
pub const EDITORS: [SceneDef; 10] = [
    SceneDef {
        route: Route::Clients,
        route_token: "clients",
        name: "new client",
        new_record: true,
    },
    SceneDef {
        route: Route::Catalog,
        route_token: "catalog",
        name: "new group",
        new_record: true,
    },
    SceneDef {
        route: Route::Prices,
        route_token: "prices",
        name: "new price",
        new_record: true,
    },
    SceneDef {
        route: Route::Projects,
        route_token: "projects",
        name: "new project",
        new_record: true,
    },
    SceneDef {
        route: Route::Jobs,
        route_token: "jobs",
        name: "new job",
        new_record: true,
    },
    SceneDef {
        route: Route::Quotes,
        route_token: "quotes",
        name: "new quote",
        new_record: true,
    },
    SceneDef {
        route: Route::Invoices,
        route_token: "invoices",
        name: "new invoice",
        new_record: true,
    },
    SceneDef {
        route: Route::CreditNotes,
        route_token: "credit-notes",
        name: "new credit note",
        new_record: true,
    },
    SceneDef {
        route: Route::Payments,
        route_token: "payments",
        name: "new payment",
        new_record: true,
    },
    SceneDef {
        route: Route::Refunds,
        route_token: "refunds",
        name: "new refund",
        new_record: true,
    },
];

/// Every scene, the modules as they open and then their editors.
pub fn all() -> impl Iterator<Item = &'static SceneDef> {
    SCENES.iter().chain(EDITORS.iter())
}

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
            entries.extend(all().map(Entry::Scene));
        } else if let Some(scene) = all().find(|scene| scene.name == line) {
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
        assert_eq!(parse_plan("# all\n\n*\n").len(), all().count());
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
