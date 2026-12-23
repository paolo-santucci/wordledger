//! A stable dump of what is where (FR-53), so that a layout change shows as a
//! diff.

use std::path::{Path, PathBuf};

use eframe::egui::accesskit;

use crate::acceptance_tests::Window;

/// The variable that names the directory of the dumps.
const DIRECTORY: &str = "WL_LAYOUT_DIR";

/// Every node with bounds, top to bottom then left to right, in tenths of a
/// point. Node identifiers are left out: they are not part of the layout.
pub(super) fn json_of(tree: &accesskit::TreeUpdate) -> String {
    let tenths = |value: f64| (value * 10.0).round() as i64;
    let mut rows: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            let name = node.label().or_else(|| node.value()).unwrap_or_default();
            Some((
                tenths(bounds.y0),
                tenths(bounds.x0),
                format!("{:?}", node.role()),
                name.to_owned(),
                tenths(bounds.width()),
                tenths(bounds.height()),
            ))
        })
        .collect();
    rows.sort();
    let lines: Vec<String> = rows
        .into_iter()
        .map(|(y, x, role, name, width, height)| {
            format!(
                "  {{\"role\": {}, \"name\": {}, \"x\": {}, \"y\": {}, \"w\": {}, \"h\": {}}}",
                quoted(&role),
                quoted(&name),
                point(x),
                point(y),
                point(width),
                point(height),
            )
        })
        .collect();
    format!("[\n{}\n]\n", lines.join(",\n"))
}

/// Tenths of a point with one decimal.
fn point(tenths: i64) -> String {
    format!("{:.1}", tenths as f64 / 10.0)
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn bounds_json(window: &Window) -> String {
    json_of(window.tree())
}

/// The directory asked for, if any.
pub(super) fn directory() -> Option<PathBuf> {
    std::env::var_os(DIRECTORY)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Writes `<name>.json` into `dir`; without a directory nothing is written.
pub(super) fn write_bounds(
    dir: Option<&Path>,
    name: &str,
    json: &str,
) -> std::io::Result<Option<PathBuf>> {
    let Some(dir) = dir else {
        return Ok(None);
    };
    let file: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let path = dir.join(format!("{file}.json"));
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, json)?;
    Ok(Some(path))
}
