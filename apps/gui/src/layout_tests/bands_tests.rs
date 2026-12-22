//! FR-49 and bible 3.1: the shell at the widths on both sides of each band
//! edge shows the arrangement of the table of 3.1 and an unclipped page, at
//! the minimum height (640) and at the reference height (900).
//!
//! | width        | navigation                                    | forms          |
//! |--------------|-----------------------------------------------|----------------|
//! | below 900    | unsupported minimum: the 56 rail, page scrolls | one column     |
//! | 900 to 1039  | the 56 rail and a labelled drawer             | one column     |
//! | 1040 to 1279 | the 216 sidebar, which may fold into the rail | by content     |
//! | 1280 and up  | the 216 sidebar                               | by content     |
//!
//! A form has two columns when the content is 960 wide or more (3.1: the
//! condition is the available content width, not the window width).
//!
//! <!-- CANON GAP: bible 3.1 says the drawer of the rail is an overlay; the
//! shell draws it as a side panel that moves the page aside (navigation.rs,
//! `SidePanel::left`). The drawer tests assert that it opens, is labelled and
//! leaves the page unclipped, not that it floats over the page. -->

use std::collections::BTreeMap;

use eframe::egui::{self, accesskit, containers::panel::PanelState};
use wl_backend_api::Language;

use super::audit::{Violation, audit};
use super::harness::{Size, WIDTH_BANDS, open_scene};
use super::scenes::SCENES;
use crate::acceptance_tests::Window;
use crate::shell::Route;

/// Bible 3.1: the width of the expanded sidebar and of the rail.
const SIDEBAR: f32 = 216.0;
const RAIL: f32 = 56.0;
/// C05: the inset of the content on each side.
const INSET: f32 = 24.0;
/// 3.1: from this content width a form has two columns.
const TWO_COLUMNS: f32 = 960.0;
/// The window heights: the minimum, and the reference of 3.1.
const HEIGHTS: [f32; 2] = [640.0, 900.0];
/// The search box is in the header; fields are below it.
const HEADER: f32 = 60.0;

/// What the page needs at each width: a list, a record, an editor with the
/// commit bar, the tiles and a settings page.
const PAGES: [(Route, &str); 9] = [
    (Route::Home, "home"),
    (Route::Clients, "clients"),
    (Route::Jobs, "job record"),
    (Route::Jobs, "new job"),
    (Route::Invoices, "invoices"),
    (Route::Invoices, "invoice actions"),
    (Route::Dashboard, "dashboard"),
    (Route::Settings, "preferences"),
    (Route::Catalog, "catalog groups"),
];

/// The forms of the bands.
const FORMS: [(Route, &str); 2] = [(Route::Clients, "new client"), (Route::Jobs, "new job")];

const LANGUAGES: [Language; 2] = [Language::It, Language::En];

/// The same page in a window of this size.
fn at(route: Route, scene: &str, language: Language, width: f32, height: f32) -> Window {
    let mut window = open_scene(route, scene, Size::Min, 1.0, language);
    window.canvas = egui::vec2(width, height);
    window.settle();
    window
}

/// The navigation panel the shell drew in the last frame: its identifier and
/// the edge where the page starts. The shell forgets both panels at the start
/// of each frame, so only the one that was drawn is left.
fn navigation(window: &Window) -> Vec<(&'static str, f32)> {
    ["modules", "module-rail"]
        .into_iter()
        .filter_map(|id| {
            PanelState::load(&window.ctx, egui::Id::new(id)).map(|state| (id, state.rect.right()))
        })
        .collect()
}

/// What the table above says of a width.
fn expected_navigation(width: f32) -> (&'static str, f32) {
    if width >= 1040.0 {
        ("modules", SIDEBAR)
    } else {
        ("module-rail", RAIL)
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0
}

fn assert_clean(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} problems:\n{}",
        found.len(),
        found.join("\n")
    );
}

/// The same problem on several pages is one line naming the pages.
fn grouped(found: Vec<(String, String)>) -> Vec<String> {
    let mut by_problem: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (problem, page) in found {
        by_problem.entry(problem).or_default().push(page);
    }
    by_problem
        .into_iter()
        .map(|(problem, pages)| {
            format!("{problem} (on {} pages: {})", pages.len(), pages.join(", "))
        })
        .collect()
}

/// Whether a violation is about a module button of the navigation, which is
/// judged by its own test and is no part of the page.
fn is_navigation(violation: &Violation, modules: &[String]) -> bool {
    let widget = match violation {
        Violation::OutsidePanel { widget, .. } | Violation::Truncated { widget } => widget,
        _ => return false,
    };
    modules
        .iter()
        .any(|module| widget.starts_with("Button ") && widget.contains(&format!("{module:?}")))
}

/// Where the page starts, and so how wide its content is.
fn content_width(window: &Window) -> f32 {
    let side = navigation(window).first().map_or(0.0, |(_, right)| *right);
    window.canvas.x - side - 2.0 * INSET
}

fn arrangement(width: f32) -> Vec<String> {
    let mut found = Vec::new();
    for language in LANGUAGES {
        for (route, scene) in PAGES {
            for height in HEIGHTS {
                let window = at(route, scene, language, width, height);
                let (id, edge) = expected_navigation(width);
                match navigation(&window).as_slice() {
                    [(shown, right)] if *shown == id && near(*right, edge) => {}
                    other => found.push((
                        format!("{language:?} at {width}x{height}: navigation {other:?}, wanted {id} ending at {edge}"),
                        format!("{route:?}/{scene}"),
                    )),
                }
            }
        }
    }
    grouped(found)
}

/// The module buttons that the sidebar of a wide window lists, by name.
fn modules_of(language: Language) -> Vec<String> {
    listed_modules(&at(Route::Jobs, "jobs", language, 1440.0, 900.0))
}

/// The violations of the page: the audit, without the module list.
fn page(width: f32) -> Vec<String> {
    let mut found = Vec::new();
    for language in LANGUAGES {
        let modules = modules_of(language);
        for (route, scene) in PAGES {
            for height in HEIGHTS {
                let window = at(route, scene, language, width, height);
                for violation in audit(&window) {
                    if !is_navigation(&violation, &modules) {
                        found.push((
                            format!("{language:?} at {width}x{height}: {violation:?}"),
                            format!("{route:?}/{scene}"),
                        ));
                    }
                }
            }
        }
    }
    grouped(found)
}

/// The violations of the module list of the navigation, at every width.
fn module_list() -> Vec<String> {
    let mut found = Vec::new();
    for language in LANGUAGES {
        let modules = modules_of(language);
        for width in WIDTH_BANDS {
            for height in HEIGHTS {
                let window = at(Route::Home, "home", language, width, height);
                for violation in audit(&window) {
                    if is_navigation(&violation, &modules) {
                        found.push((
                            format!("{language:?} at {width}x{height}: {violation:?}"),
                            "Home/home".to_owned(),
                        ));
                    }
                }
            }
        }
    }
    grouped(found)
}

/// The distinct left edges of the fields of a form.
fn field_columns(window: &Window) -> Vec<i64> {
    use accesskit::Role::{ComboBox, MultilineTextInput, TextInput};
    let mut left: Vec<i64> = window
        .tree()
        .nodes
        .iter()
        .filter(|(_, node)| matches!(node.role(), TextInput | MultilineTextInput | ComboBox))
        .filter_map(|(_, node)| node.bounds())
        .filter(|bounds| bounds.y0 > f64::from(HEADER))
        .map(|bounds| bounds.x0.round() as i64)
        .collect();
    left.sort_unstable();
    left.dedup();
    left
}

fn forms(width: f32) -> Vec<String> {
    let mut found = Vec::new();
    for language in LANGUAGES {
        for (route, scene) in FORMS {
            let window = at(route, scene, language, width, HEIGHTS[0]);
            let content = content_width(&window);
            let wanted = if content >= TWO_COLUMNS { 2 } else { 1 };
            let columns = field_columns(&window);
            if columns.len() != wanted {
                found.push(format!(
                    "{route:?} / {scene} / {language:?} at {width}: content {content}, {} columns {columns:?}, wanted {wanted}",
                    columns.len()
                ));
            }
        }
    }
    found
}

macro_rules! band_tests {
    ($($width:literal: $arrangement:ident, $page:ident, $forms:ident;)*) => {$(
        #[test]
        fn $arrangement() {
            assert_clean(arrangement($width));
        }

        #[test]
        fn $page() {
            assert_clean(page($width));
        }

        #[test]
        fn $forms() {
            assert_clean(forms($width));
        }
    )*};
}

band_tests! {
    899.0: the_shell_at_899_has_the_arrangement_of_its_band, the_page_at_899_is_unclipped, the_forms_at_899_follow_the_content_width;
    900.0: the_shell_at_900_has_the_arrangement_of_its_band, the_page_at_900_is_unclipped, the_forms_at_900_follow_the_content_width;
    1039.0: the_shell_at_1039_has_the_arrangement_of_its_band, the_page_at_1039_is_unclipped, the_forms_at_1039_follow_the_content_width;
    1040.0: the_shell_at_1040_has_the_arrangement_of_its_band, the_page_at_1040_is_unclipped, the_forms_at_1040_follow_the_content_width;
    1279.0: the_shell_at_1279_has_the_arrangement_of_its_band, the_page_at_1279_is_unclipped, the_forms_at_1279_follow_the_content_width;
    1280.0: the_shell_at_1280_has_the_arrangement_of_its_band, the_page_at_1280_is_unclipped, the_forms_at_1280_follow_the_content_width;
    1440.0: the_shell_at_1440_has_the_arrangement_of_its_band, the_page_at_1440_is_unclipped, the_forms_at_1440_follow_the_content_width;
}

#[test]
fn the_widths_tested_are_the_seven_edges_of_the_bands() {
    assert_eq!(
        WIDTH_BANDS,
        [899.0, 900.0, 1039.0, 1040.0, 1279.0, 1280.0, 1440.0]
    );
}

#[test]
fn the_pages_of_the_bands_are_scenes_of_the_harness() {
    let missing: Vec<_> = PAGES
        .iter()
        .chain(&FORMS)
        .filter(|(route, name)| {
            !SCENES
                .iter()
                .any(|scene| scene.route == *route && scene.name == *name)
        })
        .collect();

    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn the_arrangement_check_tells_a_sidebar_from_a_rail() {
    assert_eq!(expected_navigation(1039.0), ("module-rail", RAIL));
    assert_eq!(expected_navigation(1040.0), ("modules", SIDEBAR));
    assert!(!near(SIDEBAR, RAIL));
}

/// The names of the module buttons that the sidebar of a wide window lists.
fn listed_modules(window: &Window) -> Vec<String> {
    let mut names: Vec<String> = window
        .tree()
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == accesskit::Role::Button)
        .filter(|(_, node)| {
            node.bounds()
                .is_some_and(|b| b.x1 <= f64::from(SIDEBAR) + 1.0)
        })
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    names.sort();
    names
}

/// The rail band opens the labelled drawer from the menu button of the rail.
fn drawer_opens(width: f32, language: Language) -> Vec<String> {
    let listed = listed_modules(&at(Route::Jobs, "jobs", language, 1440.0, 900.0));
    let mut window = at(Route::Jobs, "jobs", language, width, HEIGHTS[0]);
    window.press("shell.navigation.menu");
    let mut found = Vec::new();
    if !navigation(&window)
        .iter()
        .any(|(id, right)| *id == "modules" && near(*right, SIDEBAR))
    {
        found.push(format!("no drawer of {SIDEBAR}: {:?}", navigation(&window)));
    }
    let drawn = listed_modules(&window);
    for name in &listed {
        if !drawn.contains(name) {
            found.push(format!("the drawer does not list {name:?}"));
        }
    }
    found.extend(audit(&window).into_iter().map(|v| format!("{v:?}")));
    found
}

#[test]
fn the_drawer_of_the_rail_lists_every_module_of_the_sidebar_by_name_in_the_rail_band() {
    let mut found = Vec::new();
    for width in [899.0, 900.0, 1039.0] {
        for language in LANGUAGES {
            let problems = drawer_opens(width, language);
            found.extend(
                problems
                    .into_iter()
                    .map(|p| format!("{language:?} at {width}: {p}")),
            );
        }
    }

    assert_clean(found);
}

#[test]
fn the_sidebar_of_a_wide_window_lists_the_modules() {
    let window = at(Route::Jobs, "jobs", Language::En, 1440.0, 900.0);

    // Four groups of modules: more than twenty buttons, or the test is blind.
    assert!(
        listed_modules(&window).len() >= 20,
        "{:?}",
        listed_modules(&window)
    );
}

/// The tiles of the dashboard: the named nodes whose value reads
/// "title: figure".
fn tiles(window: &Window) -> Vec<egui::Rect> {
    window
        .tree()
        .nodes
        .iter()
        .filter(|(_, node)| node.value().is_some_and(|value| value.contains(": ")))
        .filter_map(|(_, node)| node.bounds())
        .map(|b| {
            egui::Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            )
        })
        .collect()
}

/// The width of window that leaves this much content: with the sidebar when
/// it is the arrangement of the width, else with the rail.
fn window_for_content(content: f32) -> f32 {
    let with_sidebar = content + 2.0 * INSET + SIDEBAR;
    if with_sidebar >= 1040.0 {
        with_sidebar
    } else {
        content + 2.0 * INSET + RAIL
    }
}

fn dashboard_at(content: f32, language: Language) -> Vec<String> {
    let window = at(
        Route::Dashboard,
        "dashboard",
        language,
        window_for_content(content),
        HEIGHTS[1],
    );
    let at_width = format!("{language:?} at content {content}");
    let mut found = Vec::new();
    let measured = content_width(&window);
    // The rail is a few points wider than 56: judged by the tests of the
    // arrangement, not here.
    if (measured - content).abs() > 8.0 {
        found.push(format!("{at_width}: the content is {measured} wide"));
    }
    let tiles = tiles(&window);
    if tiles.len() < 5 {
        found.push(format!(
            "{at_width}: {} tiles are drawn, wanted at least 5",
            tiles.len()
        ));
    }
    for (n, a) in tiles.iter().enumerate() {
        for b in &tiles[n + 1..] {
            let shared = a.intersect(*b);
            if shared.width() > 0.5 && shared.height() > 0.5 {
                found.push(format!("{at_width}: tiles overlap, {a:?} and {b:?}"));
            }
        }
    }
    found
}

#[test]
fn the_module_list_is_never_cut_at_any_width_of_the_bands_or_height_of_the_window() {
    assert_clean(module_list());
}

#[test]
fn the_dashboard_tiles_never_overlap_at_content_widths_from_700_to_1400() {
    let mut found = Vec::new();
    for content in (700..=1400).step_by(100) {
        for language in LANGUAGES {
            found.extend(dashboard_at(content as f32, language));
        }
    }

    assert_clean(found);
}
