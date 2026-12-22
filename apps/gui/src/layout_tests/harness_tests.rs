//! The harness itself: window sizes, route coverage, the bounds dump and the
//! tests that still open a canvas taller than any supported window.

use std::path::{Path, PathBuf};

use eframe::egui::{self, pos2, vec2};
use wl_backend_api::Language;

use super::bounds::{bounds_json, json_of, write_bounds};
use super::harness::{Size, canvas, missing_routes, run_scene, tall_canvases};
use super::scenes::{ALLOWLIST, OFF_ROUTE, SCENES};
use crate::acceptance_tests::Window;
use crate::shell::Route;

fn screen_of(window: &Window) -> egui::Vec2 {
    window.ctx.content_rect().size()
}

#[test]
fn the_window_opens_at_exactly_the_two_supported_sizes() {
    let min = Window::open(Language::It, 1.0, Size::Min);
    let wide = Window::open(Language::It, 1.0, Size::Wide);

    assert_eq!(screen_of(&min), vec2(900.0, 640.0));
    assert_eq!(screen_of(&wide), vec2(1440.0, 900.0));
}

#[test]
fn a_canvas_taller_than_900_is_refused() {
    assert!(canvas(900.0, 901.0).is_err());
    assert!(canvas(900.0, 4000.0).is_err());
    assert_eq!(canvas(899.0, 900.0), Ok(vec2(899.0, 900.0)));
}

#[test]
fn every_route_has_a_scene_or_an_allowlist_line() {
    let missing = missing_routes(&Route::ALL, SCENES, ALLOWLIST);

    assert!(missing.is_empty(), "routes without a scene: {missing:?}");
    assert_eq!(Route::ALL.len(), 27);
    assert!(ALLOWLIST.iter().all(|(_, why)| !why.trim().is_empty()));
}

#[test]
fn a_route_without_a_scene_is_named() {
    let without_jobs: Vec<_> = SCENES
        .iter()
        .filter(|scene| scene.route != Route::Jobs)
        .copied()
        .collect();

    let missing = missing_routes(&Route::ALL, &without_jobs, ALLOWLIST);

    assert_eq!(missing, [Route::Jobs]);
}

#[test]
fn the_screens_off_the_routes_have_scenes() {
    assert_eq!(OFF_ROUTE, ["startup", "restore", "backup"]);
    for name in OFF_ROUTE {
        assert!(SCENES.iter().any(|scene| scene.name == *name), "{name}");
    }
}

/// Every scene draws; what it violates on today's code is for TASK-38.
fn every_scene_runs(size: Size, language: Language) {
    for scene in SCENES {
        for violation in run_scene(scene.route, scene.name, size, language) {
            // Shown with --nocapture.
            println!(
                "{:?}/{} {size:?} {language:?}: {violation:?}",
                scene.route, scene.name
            );
        }
    }
}

#[test]
fn every_scene_runs_at_the_minimum_size_in_italian() {
    every_scene_runs(Size::Min, Language::It);
}

#[test]
fn every_scene_runs_at_the_minimum_size_in_english() {
    every_scene_runs(Size::Min, Language::En);
}

#[test]
fn every_scene_runs_at_the_wide_size_in_italian() {
    every_scene_runs(Size::Wide, Language::It);
}

#[test]
fn every_scene_runs_at_the_wide_size_in_english() {
    every_scene_runs(Size::Wide, Language::En);
}

fn dumped(shift: f32) -> String {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = egui::Rect::from_min_size(pos2(10.0 + shift, 10.0), vec2(80.0, 30.0));
            ui.put(rect, egui::Button::new("Move me"));
        });
    });
    json_of(&output.platform_output.accesskit_update.expect("a tree"))
}

#[test]
fn moving_a_widget_by_5_points_changes_the_dump() {
    assert_eq!(dumped(0.0), dumped(0.0));
    assert_ne!(dumped(0.0), dumped(5.0));
    assert!(dumped(5.0).contains("\"x\": 15.0"), "{}", dumped(5.0));
}

#[test]
fn two_runs_of_a_scene_give_the_same_bytes() {
    let dump = || {
        let mut window = Window::open(Language::It, 1.0, Size::Min);
        window.show(Route::Jobs);
        bounds_json(&window)
    };

    let first = dump();

    assert!(first.contains("\"role\""), "{first}");
    assert_eq!(first, dump());
}

#[test]
fn the_dump_is_written_only_into_a_named_directory() {
    let dir = std::env::temp_dir().join(format!("wl-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(write_bounds(None, "a b/c", "[]").expect("no write"), None);
    assert!(!dir.exists());

    let written = write_bounds(Some(&dir), "a b/c", "[]").expect("a write");

    assert_eq!(written, Some(dir.join("a-b-c.json")));
    assert_eq!(
        std::fs::read_to_string(dir.join("a-b-c.json"))
            .ok()
            .as_deref(),
        Some("[]")
    );
    std::fs::remove_dir_all(&dir).expect("the directory of this test");
}

/// Existing tests that open a canvas taller than 900: what clips at a real
/// height stays hidden from them. A feature task may convert its own file; a
/// new file here needs a reason.
const TALL_CANVAS_TESTS: &[(&str, &str)] = &[
    (
        "backup_view.rs",
        "finds backup actions by name on one unscrolled page",
    ),
    (
        "features/calendar/calendar_tests.rs",
        "reaches every cell of the month at once",
    ),
    (
        "features/catalog/catalog_tests.rs",
        "reads every row of the list at once",
    ),
    (
        "features/catalog/harness_tests.rs",
        "default canvas of the catalog view tests",
    ),
    (
        "features/clients/tests.rs",
        "reads a whole record without scrolling",
    ),
    (
        "features/dashboard/dashboard_tests.rs",
        "reads every tile at once",
    ),
    (
        "features/prices/prices_tests.rs",
        "reads every row of the list at once",
    ),
    (
        "features/proposals/tests.rs",
        "reads a whole review without scrolling",
    ),
    (
        "features/settings/groups_tests.rs",
        "reads every settings group at once",
    ),
    (
        "features/settings/preferences_tests.rs",
        "reads the whole page at once",
    ),
    ("forms/flow.rs", "drives a flow without scrolling"),
    (
        "restore_view.rs",
        "finds restore actions by name on one unscrolled page",
    ),
    (
        "widgets/grid/view_bar.rs",
        "shows every entry of the view menu",
    ),
    (
        "widgets/widgets_tests.rs",
        "lays a long form out without scrolling",
    ),
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn a_canvas_taller_than_900_is_read_from_the_source() {
    let source = "a(egui::vec2(900.0, 640.0));\nWindow::new(x, 1000.0,\n 4000.0);";

    assert_eq!(tall_canvases(source), [2]);
}

/// The files under `src` (outside `layout_tests/`) with the lines where each
/// opens a canvas taller than 900.
fn files_with_tall_canvases() -> Vec<(String, Vec<usize>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    files.sort();
    let mut tall = Vec::new();
    for path in files {
        let name = path.strip_prefix(&root).expect("under src");
        let name = name.to_string_lossy().replace('\\', "/");
        if name.starts_with("layout_tests/") {
            continue;
        }
        let lines = tall_canvases(&std::fs::read_to_string(&path).expect("a source file"));
        if !lines.is_empty() {
            tall.push((name, lines));
        }
    }
    tall
}

#[test]
fn no_new_test_opens_a_canvas_taller_than_900() {
    let unlisted: Vec<String> = files_with_tall_canvases()
        .into_iter()
        .filter(|(name, _)| !TALL_CANVAS_TESTS.iter().any(|(file, _)| file == name))
        .map(|(name, lines)| format!("{name}: lines {lines:?}"))
        .collect();

    assert!(
        unlisted.is_empty(),
        "tests with a canvas taller than 900 and no reason: {unlisted:#?}"
    );
}

#[test]
fn no_listed_test_has_stopped_opening_a_canvas_taller_than_900() {
    let tall = files_with_tall_canvases();
    let stale: Vec<&str> = TALL_CANVAS_TESTS
        .iter()
        .map(|(file, _)| *file)
        .filter(|file| !tall.iter().any(|(name, _)| name == file))
        .collect();

    assert!(
        stale.is_empty(),
        "listed files that no longer open a canvas taller than 900, remove them: {stale:#?}"
    );
}
