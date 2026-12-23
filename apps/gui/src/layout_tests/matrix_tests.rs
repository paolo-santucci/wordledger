//! The gate over the whole matrix (FR-46 to FR-48, FR-53, NFR-02 to NFR-05):
//! every scene of every route, and of the startup, restore and backup screens,
//! at the minimum and the wide window in Italian and English at scale 1.0,
//! and at the minimum window at scale 2.0, on a canvas of exactly the window
//! size. Each failure names the route, scene, size, language and violation.
//!
//! The scenes run in separate tests so that the matrix uses every core and a
//! failure says at once which size and language it is.

use wl_backend_api::Language;

use super::audit::{Violation, audit};
use super::harness::{Size, open_scene, run_scene};
use super::scenes::{SCENES, Scene};

/// The text line of one violation: where it is and what it is.
fn describe(
    scene: &Scene,
    size: Size,
    language: Language,
    scale: f32,
    violation: &Violation,
) -> String {
    format!(
        "{:?} / {} / {size:?} / {language:?} / x{scale}: {violation:?}",
        scene.route, scene.name
    )
}

/// Every scene at scale 1.0: what is wrong, one line each.
fn at_scale_one(size: Size, language: Language) -> Vec<String> {
    SCENES
        .iter()
        .flat_map(|scene| {
            run_scene(scene.route, scene.name, size, language)
                .into_iter()
                .map(move |violation| describe(scene, size, language, 1.0, &violation))
        })
        .collect()
}

/// Every scene at the minimum window and scale 2.0, where text and controls
/// are twice as large inside the same 900x640 points.
fn at_scale_two(language: Language) -> Vec<String> {
    SCENES
        .iter()
        .flat_map(|scene| {
            let window = open_scene(scene.route, scene.name, Size::Min, 2.0, language);
            audit(&window)
                .into_iter()
                .map(move |violation| describe(scene, Size::Min, language, 2.0, &violation))
        })
        .collect()
}

fn assert_clean(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} violations:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn every_scene_has_no_violation_at_the_minimum_size_in_italian() {
    assert_clean(at_scale_one(Size::Min, Language::It));
}

#[test]
fn every_scene_has_no_violation_at_the_minimum_size_in_english() {
    assert_clean(at_scale_one(Size::Min, Language::En));
}

#[test]
fn every_scene_has_no_violation_at_the_wide_size_in_italian() {
    assert_clean(at_scale_one(Size::Wide, Language::It));
}

#[test]
fn every_scene_has_no_violation_at_the_wide_size_in_english() {
    assert_clean(at_scale_one(Size::Wide, Language::En));
}

#[test]
fn every_scene_has_no_violation_at_the_minimum_size_at_scale_two_in_italian() {
    assert_clean(at_scale_two(Language::It));
}

#[test]
fn every_scene_has_no_violation_at_the_minimum_size_at_scale_two_in_english() {
    assert_clean(at_scale_two(Language::En));
}

#[test]
fn a_failure_names_the_route_scene_size_language_scale_and_violation() {
    let scene = SCENES
        .iter()
        .find(|scene| scene.name == "new job")
        .expect("a scene");
    let violation = Violation::Truncated {
        widget: "Save".to_owned(),
    };

    let line = describe(scene, Size::Min, Language::It, 2.0, &violation);

    for part in ["Jobs", "new job", "Min", "It", "x2", "Truncated", "Save"] {
        assert!(line.contains(part), "{part} missing from {line}");
    }
}

#[test]
fn the_matrix_covers_the_scenes_of_every_route_and_the_three_screens_off_the_routes() {
    let names: Vec<&str> = SCENES.iter().map(|scene| scene.name).collect();

    for off_route in ["startup", "restore", "backup"] {
        assert!(names.contains(&off_route), "{off_route}");
    }
    assert!(SCENES.len() >= 27, "{} scenes", SCENES.len());
}
