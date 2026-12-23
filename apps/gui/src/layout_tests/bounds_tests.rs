//! FR-53: a run of the harness with `WL_LAYOUT_DIR` set writes one bounds file
//! for every scene and size, the same bytes on every run, and moving one widget
//! in one scene changes that scene's file and no other.
//!
//! The variable is read by the harness as the owner sets it, so the tests that
//! need it run the harness in a child process of this test binary: setting the
//! variable in this process would race with the tests that run beside it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use eframe::egui::accesskit;
use wl_backend_api::Language;

use super::bounds::{bounds_json, directory, json_of, write_bounds};
use super::harness::{SIZES, Size, open_scene, run_scene};
use super::scenes::SCENES;
use crate::shell::Route;

/// The test the child process runs.
const CHILD: &str = "layout_tests::bounds_tests::child_run_that_writes_the_dumps";

/// Every scene at both sizes in one language: a run of the harness.
fn run_every_scene(language: Language) {
    for scene in SCENES {
        for size in SIZES {
            // What a scene violates is the matrix's business, not this one's.
            let _ = run_scene(scene.route, scene.name, size, language);
        }
    }
}

/// The run that the tests below start in a child process. Without
/// `WL_LAYOUT_DIR` it has nothing to dump and does nothing.
#[test]
fn child_run_that_writes_the_dumps() {
    if directory().is_some() {
        run_every_scene(Language::En);
    }
}

static RUNS: AtomicUsize = AtomicUsize::new(0);

/// An empty directory of this test run, outside the repository.
fn fresh_directory() -> PathBuf {
    let n = RUNS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("wl-bounds-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The harness over every scene, started as a child of this binary with
/// `WL_LAYOUT_DIR` set to `dir`.
fn start_child(dir: &Path) -> std::process::Child {
    let program = std::env::current_exe().expect("the path of the test binary");
    Command::new(program)
        .args(["--exact", CHILD, "--test-threads=1"])
        .env("WL_LAYOUT_DIR", dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the test binary starts")
}

/// Two runs of the harness over every scene, side by side, each into its own
/// empty directory.
fn two_runs() -> (PathBuf, PathBuf) {
    let (first, second) = (fresh_directory(), fresh_directory());
    let children = [start_child(&first), start_child(&second)];
    for child in children {
        let output = child.wait_with_output().expect("the child ends");
        let text = String::from_utf8_lossy(&output.stdout);
        // A child that ran no test would leave the directory empty and pass.
        assert!(
            output.status.success() && text.contains("1 passed"),
            "the child run failed: {text}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    (first, second)
}

/// The files of a directory, by name.
fn files(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).expect("the directory of a run");
    let mut names: Vec<String> = entries
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// The name that `write_bounds` gives a file: letters and digits stay, the rest
/// becomes a dash.
fn file_name(route: Route, scene: &str, size: Size, language: Language) -> String {
    let name = format!("{route:?}-{scene}-{size:?}-{language:?}");
    let name: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    format!("{name}.json")
}

/// Whether the files hold one for the route at the size.
fn has_file(names: &[String], route: Route, size: Size) -> bool {
    let prefix = format!("{route:?}-");
    let at_size = format!("-{size:?}-");
    names
        .iter()
        .any(|name| name.starts_with(&prefix) && name.contains(&at_size))
}

/// A run, and then another, in directories that are gone before the asserts.
#[test]
fn a_run_writes_one_file_for_every_scene_and_size_and_a_second_run_writes_the_same_bytes() {
    let (first, second) = two_runs();

    let written = files(&first);
    let other = files(&second);
    let differing: Vec<&String> = written
        .iter()
        .filter(|name| {
            std::fs::read(first.join(name)).expect("a file of the first run")
                != std::fs::read(second.join(name)).unwrap_or_default()
        })
        .collect();
    std::fs::remove_dir_all(&first).expect("the first directory");
    std::fs::remove_dir_all(&second).expect("the second directory");

    let mut wanted: Vec<String> = SCENES
        .iter()
        .flat_map(|scene| SIZES.map(|size| file_name(scene.route, scene.name, size, Language::En)))
        .collect();
    wanted.sort();
    assert_eq!(written, wanted, "one file per scene and size");
    let missing: Vec<String> = Route::ALL
        .into_iter()
        .flat_map(|route| SIZES.map(move |size| (route, size)))
        .filter(|(route, size)| !has_file(&written, *route, *size))
        .map(|(route, size)| format!("{route:?} at {size:?}"))
        .collect();
    assert!(missing.is_empty(), "no file for {missing:?}");
    assert_eq!(written, other, "the second run wrote other files");
    assert!(differing.is_empty(), "files that differ: {differing:?}");
}

/// The dumps of every scene in one language and size, in memory.
fn dumps(size: Size, language: Language) -> Vec<(String, String)> {
    SCENES
        .iter()
        .map(|scene| {
            let window = open_scene(scene.route, scene.name, size, 1.0, language);
            (
                file_name(scene.route, scene.name, size, language),
                bounds_json(&window),
            )
        })
        .collect()
}

/// The dump of a scene with one widget 5 points wider.
fn widened(route: Route, scene: &str, size: Size, language: Language) -> String {
    let window = open_scene(route, scene, size, 1.0, language);
    let mut tree: accesskit::TreeUpdate = window.tree().clone();
    let node = tree
        .nodes
        .iter_mut()
        .find(|(_, node)| {
            node.bounds()
                .is_some_and(|b| b.width() > 0.0 && b.height() > 0.0)
        })
        .map(|(_, node)| node)
        .expect("a widget with bounds");
    let b = node.bounds().expect("bounds");
    node.set_bounds(accesskit::Rect {
        x1: b.x1 + 5.0,
        ..b
    });
    json_of(&tree)
}

/// Writes the dumps into a directory and returns its path.
fn written(dumps: &[(String, String)]) -> PathBuf {
    let dir = fresh_directory();
    for (name, json) in dumps {
        // Without the extension: `write_bounds` adds it.
        let stem = name.trim_end_matches(".json");
        write_bounds(Some(&dir), stem, json).expect("a write");
    }
    dir
}

#[test]
fn changing_a_widget_width_in_one_scene_changes_exactly_that_scenes_file() {
    let (size, language) = (Size::Min, Language::En);
    let before = dumps(size, language);
    let mut after = before.clone();
    let target = file_name(Route::Jobs, "jobs", size, language);
    let changed = widened(Route::Jobs, "jobs", size, language);
    after
        .iter_mut()
        .find(|(name, _)| *name == target)
        .expect("the scene")
        .1 = changed;

    let (dir_before, dir_after) = (written(&before), written(&after));

    let differing: Vec<String> = files(&dir_before)
        .into_iter()
        .filter(|name| {
            std::fs::read(dir_before.join(name)).expect("a file")
                != std::fs::read(dir_after.join(name)).expect("a file")
        })
        .collect();
    std::fs::remove_dir_all(&dir_before).expect("the directory");
    std::fs::remove_dir_all(&dir_after).expect("the directory");
    assert_eq!(differing, [target]);
}

#[test]
fn the_dump_of_a_scene_does_not_depend_on_the_scenes_run_before_it() {
    let (size, language) = (Size::Min, Language::En);
    let alone = bounds_json(&open_scene(Route::Jobs, "jobs", size, 1.0, language));

    let _ = dumps(size, language);
    let after_the_others = bounds_json(&open_scene(Route::Jobs, "jobs", size, 1.0, language));

    assert_eq!(alone, after_the_others);
}

#[test]
fn no_two_scenes_write_the_same_file() {
    let names: Vec<String> = dumps(Size::Min, Language::En)
        .into_iter()
        .map(|(name, _)| name)
        .collect();

    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(
        unique.len(),
        names.len(),
        "scene names that collide as files"
    );
}

#[test]
fn a_widget_moved_in_a_scene_is_in_its_dump_at_the_new_place() {
    let moved = widened(Route::Jobs, "jobs", Size::Min, Language::En);
    let plain = bounds_json(&open_scene(
        Route::Jobs,
        "jobs",
        Size::Min,
        1.0,
        Language::En,
    ));

    assert_ne!(moved, plain);
    assert_eq!(moved.lines().count(), plain.lines().count());
}
