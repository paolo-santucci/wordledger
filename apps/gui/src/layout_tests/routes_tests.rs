//! FR-51: every route has a scene or an allowlist line with a reason, the
//! report names each of them, and the scenes of the late features exist and
//! show their state (Preferences, the actions of an issued invoice and its
//! void blockers, the Open and Export steps of the archive).

use wl_backend_api::Language;

use super::harness::{Size, missing_routes, open_scene};
use super::scenes::{ALLOWLIST, OFF_ROUTE, SCENES, Scene};
use crate::acceptance_tests::shows;
use crate::shell::Route;

/// One line per route: the scenes that cover it, or the reason it is allowed
/// to have none.
fn coverage(routes: &[Route], scenes: &[Scene], allowlist: &[(Route, &str)]) -> String {
    let line = |route: &Route| {
        let names: Vec<&str> = scenes
            .iter()
            .filter(|scene| scene.route == *route && !OFF_ROUTE.contains(&scene.name))
            .map(|scene| scene.name)
            .collect();
        let allowed = allowlist.iter().find(|(allowed, _)| allowed == route);
        match (names.is_empty(), allowed) {
            (false, _) => format!("{route:?}: covered by {}", names.join(", ")),
            (true, Some((_, why))) => format!("{route:?}: allowlisted, {why}"),
            (true, None) => format!("{route:?}: NOT COVERED"),
        }
    };
    routes.iter().map(line).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_route_has_a_scene_or_an_allowlist_line() {
    let missing = missing_routes(&Route::ALL, SCENES, ALLOWLIST);

    let report = coverage(&Route::ALL, SCENES, ALLOWLIST);
    assert!(
        missing.is_empty(),
        "routes without a scene: {missing:?}\n{report}"
    );
}

#[test]
fn the_coverage_report_names_every_route() {
    let report = coverage(&Route::ALL, SCENES, ALLOWLIST);

    let unnamed: Vec<Route> = Route::ALL
        .into_iter()
        .filter(|route| !report.contains(&format!("{route:?}:")))
        .collect();
    assert!(
        unnamed.is_empty(),
        "routes the report does not name: {unnamed:?}"
    );
}

#[test]
fn the_coverage_report_names_every_allowlisted_route_with_its_reason() {
    let allowlist = [(Route::Rates, "needs a daemon")];
    let without_rates: Vec<Scene> = SCENES
        .iter()
        .filter(|scene| scene.route != Route::Rates)
        .copied()
        .collect();

    let report = coverage(&Route::ALL, &without_rates, &allowlist);

    assert!(
        report.contains("Rates: allowlisted, needs a daemon"),
        "{report}"
    );
}

#[test]
fn dropping_any_one_route_from_the_scenes_fails_and_names_it() {
    for route in Route::ALL {
        let without: Vec<Scene> = SCENES
            .iter()
            .filter(|scene| scene.route != route)
            .copied()
            .collect();

        let missing = missing_routes(&Route::ALL, &without, &[]);

        assert_eq!(missing, [route], "dropping {route:?}");
        assert!(
            coverage(&Route::ALL, &without, &[]).contains(&format!("{route:?}: NOT COVERED")),
            "{route:?}"
        );
    }
}

#[test]
fn a_scene_that_is_only_off_the_routes_does_not_cover_its_route() {
    let startup_only: Vec<Scene> = SCENES
        .iter()
        .filter(|scene| scene.route != Route::Home || OFF_ROUTE.contains(&scene.name))
        .copied()
        .collect();

    assert_eq!(
        missing_routes(&Route::ALL, &startup_only, &[]),
        [Route::Home]
    );
}

#[test]
fn the_allowlist_is_empty_or_every_line_has_a_reason() {
    let unexplained: Vec<Route> = ALLOWLIST
        .iter()
        .filter(|(_, why)| why.trim().is_empty())
        .map(|(route, _)| *route)
        .collect();

    assert!(
        unexplained.is_empty(),
        "allowlisted without a reason: {unexplained:?}"
    );
}

#[test]
fn an_allowlisted_route_is_a_route_that_still_has_no_scene() {
    let stale: Vec<Route> = ALLOWLIST
        .iter()
        .map(|(route, _)| *route)
        .filter(|route| {
            !Route::ALL.contains(route)
                || SCENES
                    .iter()
                    .any(|scene| scene.route == *route && !OFF_ROUTE.contains(&scene.name))
        })
        .collect();

    assert!(
        stale.is_empty(),
        "allowlist lines that have no reason left: {stale:?}"
    );
}

#[test]
fn there_are_27_distinct_routes() {
    let mut routes = Route::ALL.to_vec();
    routes.sort_by_key(|route| format!("{route:?}"));
    routes.dedup();

    assert_eq!(routes.len(), 27);
}

#[test]
fn the_screens_off_the_routes_are_startup_restore_and_backup() {
    let missing: Vec<&str> = OFF_ROUTE
        .iter()
        .copied()
        .filter(|name| !SCENES.iter().any(|scene| scene.name == *name))
        .collect();

    assert_eq!(OFF_ROUTE, ["startup", "restore", "backup"]);
    assert!(missing.is_empty(), "screens without a scene: {missing:?}");
}

#[test]
fn a_scene_name_is_unique_within_its_route() {
    let mut seen = Vec::new();
    let mut repeated = Vec::new();
    for scene in SCENES {
        let key = (format!("{:?}", scene.route), scene.name);
        if seen.contains(&key) {
            repeated.push(key.clone());
        }
        seen.push(key);
    }

    assert!(
        repeated.is_empty(),
        "scenes that open_scene cannot tell apart: {repeated:?}"
    );
}

/// The scenes that needed a later feature, and what each one must show.
const LATE_SCENES: [(Route, &str, &str); 6] = [
    (Route::Settings, "preferences", "settings.preferences.theme"),
    (
        Route::Invoices,
        "invoice actions",
        "invoices.action.open_document",
    ),
    (
        Route::Invoices,
        "invoice actions",
        "invoices.action.export_document",
    ),
    (
        Route::Invoices,
        "invoice void blocked",
        "invoices.void.blocked",
    ),
    (Route::Documents, "archive open", "documents.desktop.done"),
    (
        Route::Documents,
        "archive export",
        "documents.archive.target",
    ),
];

#[test]
fn the_scenes_of_the_late_features_exist() {
    let missing: Vec<String> = LATE_SCENES
        .iter()
        .filter(|(route, name, _)| {
            !SCENES
                .iter()
                .any(|scene| scene.route == *route && scene.name == *name)
        })
        .map(|(route, name, _)| format!("{route:?}/{name}"))
        .collect();

    assert!(missing.is_empty(), "scenes still to add: {missing:?}");
}

#[test]
fn each_late_scene_shows_its_state_in_both_languages_at_both_sizes() {
    let mut absent = Vec::new();
    for (route, name, context) in LATE_SCENES {
        for size in [Size::Min, Size::Wide] {
            for language in [Language::It, Language::En] {
                let window = open_scene(route, name, size, 1.0, language);
                if !shows(&window, context) {
                    absent.push(format!("{route:?}/{name} {size:?} {language:?}: {context}"));
                }
            }
        }
    }

    assert!(
        absent.is_empty(),
        "scenes that did not reach their state:\n{}",
        absent.join("\n")
    );
}
