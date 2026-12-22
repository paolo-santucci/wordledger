//! Window sizes, route coverage and scene running (spec 5.1.6).

use eframe::egui;
use wl_backend_api::{BackendError, CancelToken, Language};

use super::audit::{Violation, audit};
use super::bounds::{bounds_json, directory, write_bounds};
use super::scenes::{OFF_ROUTE, SCENES, Scene, script};
use crate::acceptance_tests::{Finance, Window};
use crate::features::settings::{documents as validator, folders, issuer};
use crate::features::{
    calendar, dashboard, files, knowledge, migration, search, templates, time, transfer,
};
use crate::shell::Route;
use crate::worker::{Command, Event};

/// The two supported window sizes (bible 3.1): the minimum and the normal one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Min,
    Wide,
}

impl Size {
    pub(crate) fn dims(self) -> egui::Vec2 {
        match self {
            Self::Min => egui::vec2(900.0, 640.0),
            Self::Wide => egui::vec2(1440.0, 900.0),
        }
    }
}

#[allow(dead_code)] // Used by the matrix gate (TASK-38).
pub(super) const SIZES: [Size; 2] = [Size::Min, Size::Wide];

/// The widths around each band of bible 3.1 (FR-49).
#[allow(dead_code)] // Used by the width-band gate (TASK-38).
pub(super) const WIDTH_BANDS: [f32; 7] = [899.0, 900.0, 1039.0, 1040.0, 1279.0, 1280.0, 1440.0];

/// A taller canvas would hide what clips at a real height.
const MAX_HEIGHT: f32 = 900.0;

/// A window size the harness accepts.
pub(super) fn canvas(width: f32, height: f32) -> Result<egui::Vec2, String> {
    if height > MAX_HEIGHT {
        return Err(format!(
            "a canvas {height} tall is taller than {MAX_HEIGHT}"
        ));
    }
    Ok(egui::vec2(width, height))
}

/// Draws a scene and returns what is wrong with it. With `WL_LAYOUT_DIR` set,
/// also writes its bounds.
pub(crate) fn run_scene(
    route: Route,
    scene: &str,
    size: Size,
    language: Language,
) -> Vec<Violation> {
    let window = open_scene(route, scene, size, 1.0, language);
    let name = format!("{route:?}-{scene}-{size:?}-{language:?}");
    write_bounds(directory().as_deref(), &name, &bounds_json(&window))
        .expect("the layout directory takes files");
    audit(&window)
}

/// The window showing a scene, over finished documents.
pub(super) fn open_scene(
    route: Route,
    name: &str,
    size: Size,
    scale: f32,
    language: Language,
) -> Window {
    let scene = SCENES
        .iter()
        .find(|scene| scene.route == route && scene.name == name)
        .unwrap_or_else(|| panic!("no scene {name:?} of {route:?}"));
    let dims = size.dims();
    let mut window = Window::open(language, scale, size);
    window.canvas = canvas(dims.x, dims.y).expect("a supported size");
    window.world.backed = true;
    window.world.finance.complete();
    script(&window.world.finance.mock);
    window.show(route);
    (scene.drive)(&mut window);
    // One quiet frame: what the drive asked for is drawn.
    window.settle();
    window
}

/// The routes with neither a scene nor an allowlist line (FR-51).
pub(super) fn missing_routes(
    routes: &[Route],
    scenes: &[Scene],
    allowlist: &[(Route, &str)],
) -> Vec<Route> {
    routes
        .iter()
        .copied()
        .filter(|route| {
            !scenes
                .iter()
                .any(|scene| scene.route == *route && !OFF_ROUTE.contains(&scene.name))
        })
        .filter(|route| !allowlist.iter().any(|(allowed, _)| allowed == route))
        .collect()
}

/// The lines where the source writes a width and a height above 900, as in
/// `vec2(900.0, 4000.0)`.
#[cfg(test)]
pub(super) fn tall_canvases(source: &str) -> Vec<usize> {
    let number = |text: &str| {
        let digits: String = text
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        digits
            .contains('.')
            .then(|| digits.parse::<f32>().ok())
            .flatten()
    };
    let mut lines = Vec::new();
    for (at, _) in source.match_indices(',') {
        let before = source[..at].trim_end();
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map_or(0, |end| {
                end + before[end..].chars().next().map_or(1, char::len_utf8)
            });
        let width = number(&before[start..]);
        let height = number(source[at + 1..].trim_start());
        let is_canvas = width.is_some_and(|width| (300.0..=4000.0).contains(&width))
            && height.is_some_and(|height| height > MAX_HEIGHT);
        if is_canvas {
            lines.push(source[..at].matches('\n').count() + 1);
        }
    }
    lines
}

impl Finance {
    /// The reply of the worker code of the feature over the mock: what is not
    /// scripted answers as unsupported instead of staying unanswered. The mock
    /// has no proposal administration, so proposals are refused here.
    pub(crate) fn run(&self, command: Command) -> Option<Event> {
        let mock = &self.mock;
        Some(match command {
            Command::Files(tag, request) => Event::Files(tag, files::worker::handle(mock, request)),
            Command::Templates(tag, request) => {
                Event::Templates(tag, templates::worker::handle(mock, request))
            }
            Command::Proposals(tag, _) => {
                Event::Proposals(tag, Err(BackendError::Unsupported.into()))
            }
            Command::Dashboard(tag, request) => {
                Event::Dashboard(tag, dashboard::worker::handle(mock, mock, request))
            }
            Command::Search(tag, request) => {
                let never = CancelToken::default();
                Event::Search(tag, search::worker::handle(mock, mock, request, &never))
            }
            Command::Calendar(tag, request) => {
                Event::Calendar(tag, calendar::worker::handle(mock, request))
            }
            Command::Time(tag, request) => {
                Event::Time(tag, time::worker::handle(mock, mock, request))
            }
            Command::Knowledge(tag, request) => {
                Event::Knowledge(tag, knowledge::worker::handle(mock, mock, request))
            }
            Command::Transfer(tag, request) => {
                Event::Transfer(tag, transfer::worker::handle(mock, mock, request))
            }
            Command::Migration(tag, request) => {
                Event::Migration(tag, migration::worker::handle(mock, mock, request))
            }
            Command::Folders(tag, request) => Event::Folders(tag, folders::handle(mock, request)),
            Command::Issuer(tag, request) => Event::Issuer(tag, issuer::handle(mock, request)),
            Command::DocumentSettings(tag, request) => {
                Event::DocumentSettings(tag, validator::handle(mock, request))
            }
            _ => return None,
        })
    }
}
