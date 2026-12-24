//! Source scans of the shortcut acceptance (FR-16, NFR-08, OQ-33): the
//! registry is the only production reader of chords, F1 and Escape; every
//! modal dialog is a listed kind; the prototype controls are gone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Route;
use super::keys_matrix_tests::{MODAL_IDS, Reach};
use crate::acceptance_tests::{LANGUAGES, Window};
use crate::layout_tests::Size;

/// The files outside `shell/keys.rs` that may read a chord, F1 or Escape, and
/// why. An entry the scan no longer finds fails: the list never outlives its
/// reason.
const ALLOWED: [(&str, &str); 7] = [
    (
        "sweep/mod.rs",
        "the screenshot sweep sends Ctrl+N as the keyboard would, to open an editor (development tool, ui-sweep only)",
    ),
    (
        "widgets/grid/core_view.rs",
        "the focused grid body reads its own keys: arrows, Home, End, Space and Shift+F10 (bible 4.4)",
    ),
    (
        "widgets/grid/view.rs",
        "the focused grid body reads its own row-navigation keys: arrows, Home, End, PageUp, PageDown, Enter and Space (bible 4.4)",
    ),
    (
        "widgets/grid/header.rs",
        "the focused C71 column header: Alt+Left and Alt+Right move a column, the arrows resize it",
    ),
    (
        "features/knowledge/view.rs",
        "the focused tree row of the knowledge base: Enter and the horizontal arrows",
    ),
    (
        "shell/search_box.rs",
        "Enter and Esc inside the focused C23 header entry, which owns them while it has the focus",
    ),
    (
        "widgets/grid/view_bar.rs",
        "the name entry of a saved view reads Esc while it holds the focus",
    ),
];

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("a source folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

/// The text without line comments.
fn code_of(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.split("//").next().unwrap_or_default().to_owned())
        .collect()
}

/// The next line of code after an attribute at `from`, skipping attributes.
fn item_after(lines: &[String], from: usize) -> Option<usize> {
    (from + 1..lines.len()).find(|&at| {
        let line = lines[at].trim();
        !line.is_empty() && !line.starts_with("#[")
    })
}

fn is_module(line: &str) -> bool {
    let line = line.trim();
    let bare = line
        .trim_start_matches("pub(super) ")
        .trim_start_matches("pub(crate) ")
        .trim_start_matches("pub ");
    bare.starts_with("mod ")
}

/// The modules a file declares for tests only, by name.
fn test_modules(lines: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.trim() != "#[cfg(test)]" {
            continue;
        }
        let Some(next) = item_after(lines, at) else {
            continue;
        };
        let item = lines[next].trim();
        if is_module(item) && item.ends_with(';') {
            let name = item
                .trim_end_matches(';')
                .rsplit(' ')
                .next()
                .unwrap_or_default();
            found.push(name.to_owned());
        }
    }
    found
}

/// The code of a file without its inline `#[cfg(test)] mod x { .. }` blocks.
fn production_code(lines: &[String]) -> String {
    let mut kept = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let inline_tests = lines[at].trim() == "#[cfg(test)]"
            && item_after(lines, at)
                .is_some_and(|next| is_module(&lines[next]) && lines[next].trim().ends_with('{'));
        if !inline_tests {
            kept.push(lines[at].as_str());
            at += 1;
            continue;
        }
        let mut depth = 0i32;
        let mut opened = false;
        at = item_after(lines, at).expect("the module");
        while at < lines.len() && !(opened && depth <= 0) {
            depth += lines[at].matches('{').count() as i32;
            depth -= lines[at].matches('}').count() as i32;
            opened |= lines[at].contains('{');
            at += 1;
        }
    }
    kept.join("\n")
}

/// Every production source file with its code, by path under `src`: no test
/// module, no file only a test module declares, no inline test block.
fn production() -> BTreeMap<String, String> {
    let root = source_root();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let texts: BTreeMap<PathBuf, Vec<String>> = files
        .iter()
        .map(|path| {
            (
                path.clone(),
                code_of(&std::fs::read_to_string(path).expect("a file")),
            )
        })
        .collect();
    let mut test_only: Vec<PathBuf> = Vec::new();
    for (path, lines) in &texts {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let parent = path.parent().expect("a folder");
        let children = match stem {
            "mod" | "main" | "lib" => parent.to_path_buf(),
            _ => parent.join(stem),
        };
        for name in test_modules(lines) {
            test_only.push(parent.join(format!("{name}.rs")));
            test_only.push(children.join(format!("{name}.rs")));
            test_only.push(children.join(&name));
        }
    }
    let marked = |path: &Path| {
        let name = |part: &std::ffi::OsStr| part.to_string_lossy().into_owned();
        let stem = path.file_stem().map(name).unwrap_or_default();
        let in_folder = path
            .components()
            .any(|part| name(part.as_os_str()).ends_with("tests"));
        stem.ends_with("tests") || stem.contains("harness") || in_folder
    };
    texts
        .iter()
        .filter(|(path, _)| !marked(path) && !test_only.iter().any(|only| path.starts_with(only)))
        .map(|(path, lines)| {
            let name = path.strip_prefix(&root).expect("under src");
            (
                // Registry paths use `/`, as the allowlist does, on every platform.
                name.to_string_lossy().replace('\\', "/"),
                production_code(lines),
            )
        })
        .collect()
}

/// The arguments of the call whose opening parenthesis follows `at`.
fn arguments(text: &str, at: usize) -> Vec<String> {
    let (mut depth, mut current, mut found) = (1, String::new(), Vec::new());
    for ch in text[at..].chars() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            break;
        }
        if ch == ',' && depth == 1 {
            found.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    found.push(current);
    found.iter().map(|arg| arg.trim().to_owned()).collect()
}

/// The name of a literal `Key::Name`, whatever path leads to it.
fn literal_key(argument: &str) -> Option<&str> {
    let name = argument.trim_start_matches('&').rsplit("Key::").next()?;
    let is_name = !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric());
    (argument.contains("Key::") && is_name).then_some(name)
}

fn plain_key(argument: &str) -> bool {
    literal_key(argument).is_some_and(|name| name != "Escape" && name != "F1")
}

/// The reads of a chord, F1 or Escape in a text of code (a key that is not a
/// literal counts: it can be either), as lines of the text.
fn chord_reads(code: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (needle, plain) in [
        ("consume_key(", true),
        ("consume_shortcut(", false),
        ("key_pressed(", true),
        ("key_down(", true),
        ("key_released(", true),
        ("KeyboardShortcut", false),
        ("Event::Key", false),
    ] {
        for (start, _) in code.match_indices(needle) {
            let args = arguments(code, start + needle.len());
            let ordinary = match needle {
                "consume_key(" => {
                    args.len() == 2 && args[0].ends_with("Modifiers::NONE") && plain_key(&args[1])
                }
                _ => plain && args.len() == 1 && plain_key(&args[0]),
            };
            if !ordinary {
                found.push(format!("{needle}{}", args.join(", ")));
            }
        }
    }
    found
}

fn reads() -> BTreeMap<String, Vec<String>> {
    production()
        .into_iter()
        .filter(|(name, _)| name != "shell/keys.rs")
        .map(|(name, code)| (name, chord_reads(&code)))
        .filter(|(_, found)| !found.is_empty())
        .collect()
}

#[test]
fn the_scan_tells_a_chord_f1_or_escape_from_an_ordinary_key() {
    let flagged = |code: &str| !chord_reads(code).is_empty();
    assert!(flagged("input.consume_key(Modifiers::COMMAND, Key::N)"));
    assert!(flagged(
        "input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft)"
    ));
    assert!(flagged("input.key_pressed(egui::Key::Escape)"));
    assert!(flagged("input.key_pressed(Key::F1)"));
    assert!(flagged("input.key_pressed(key)"));
    assert!(flagged("let shortcut = KeyboardShortcut::new(m, k);"));
    assert!(!flagged("input.key_pressed(egui::Key::Enter)"));
    assert!(!flagged(
        "input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)"
    ));
    assert!(!flagged("input.key_pressed(egui::Key::F10)"));
}

#[test]
fn the_scan_ignores_comments_and_inline_test_modules() {
    let text = "// input.key_pressed(Key::Escape)\nfn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { input.key_pressed(Key::Escape); }\n}\nfn c() { input.key_pressed(Key::Enter); }\n";
    let lines = code_of(text);
    assert!(chord_reads(&production_code(&lines)).is_empty());
    assert!(production_code(&lines).contains("fn c()"));
}

#[test]
fn production_code_outside_the_registry_reads_no_chord_f1_or_escape_but_the_allowlisted() {
    let allowed: BTreeSet<&str> = ALLOWED.iter().map(|(file, _)| *file).collect();
    let unlisted: BTreeMap<_, _> = reads()
        .into_iter()
        .filter(|(file, _)| !allowed.contains(file.as_str()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "report each in section 6 of the plan, then allowlist it with its reason or escalate it: {unlisted:#?}"
    );
}

#[test]
fn no_allowlist_entry_is_stale() {
    let found = reads();
    let stale: Vec<&str> = ALLOWED
        .iter()
        .map(|(file, _)| *file)
        .filter(|file| !found.contains_key(*file))
        .collect();
    assert!(
        stale.is_empty(),
        "no longer reads a chord, F1 or Escape: {stale:?}"
    );
}

#[test]
fn every_allowlist_entry_gives_its_reason() {
    assert!(
        ALLOWED
            .iter()
            .all(|(_, reason)| reason.split(' ').count() >= 5)
    );
}

// ---- The modal kinds (OQ-33).

/// The id each production `egui::Modal::new(..)` is built with.
fn modal_ids() -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for (_, code) in production() {
        for (start, _) in code.match_indices("Modal::new(") {
            let args = arguments(&code, start + "Modal::new(".len());
            let id = &args[0];
            let name = match id.split('"').nth(1) {
                Some(literal) => literal.to_owned(),
                None => {
                    let inner = id.split("Id::new(").nth(1).unwrap_or(id);
                    inner.trim_end_matches(')').trim().to_owned()
                }
            };
            ids.insert(name);
        }
    }
    ids
}

#[test]
fn every_modal_dialog_the_application_builds_is_a_listed_kind() {
    let listed: BTreeSet<String> = MODAL_IDS.iter().map(|(id, _)| (*id).to_owned()).collect();
    let built = modal_ids();
    let unlisted: Vec<_> = built.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "a new modal kind needs a place in the registry x modal matrix: {unlisted:?}"
    );
}

#[test]
fn no_listed_modal_kind_is_gone() {
    let built = modal_ids();
    let gone: Vec<_> = MODAL_IDS
        .iter()
        .filter(|(id, _)| !built.contains(*id))
        .collect();
    assert!(gone.is_empty(), "no longer built: {gone:?}");
}

#[test]
fn the_kinds_the_matrix_drives_are_the_ones_the_task_names() {
    let driven: Vec<&str> = MODAL_IDS
        .iter()
        .filter_map(|(_, reach)| match reach {
            Reach::Matrix(name) => Some(*name),
            _ => None,
        })
        .collect();
    for wanted in ["V43", "V93", "V90 of an invoice", "the searchable pickers"] {
        assert!(driven.contains(&wanted), "{wanted}");
    }
}

// ---- The prototype controls.

const PROTOTYPE_CONTROLS: [&str; 6] = [
    "Density",
    "Text scale",
    "Notifications",
    "Densità",
    "Dimensione del testo",
    "Notifiche",
];

fn locale_texts() -> Vec<(PathBuf, String)> {
    fn collect(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).expect("the catalogs") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                collect(&path, found);
            } else if path
                .extension()
                .is_some_and(|ext| ext == "po" || ext == "pot")
            {
                found.push((
                    path.clone(),
                    std::fs::read_to_string(&path).expect("a text"),
                ));
            }
        }
    }
    let mut found = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales"),
        &mut found,
    );
    found
}

#[test]
fn no_catalog_entry_names_a_density_text_scale_or_notifications_control() {
    let mut named = Vec::new();
    for (path, text) in locale_texts() {
        for line in text
            .lines()
            .filter(|l| l.starts_with("msgid ") || l.starts_with("msgstr "))
        {
            let shown = line
                .split_once(' ')
                .map(|(_, rest)| rest.trim_matches('"'))
                .unwrap_or_default();
            if PROTOTYPE_CONTROLS
                .iter()
                .any(|name| shown.eq_ignore_ascii_case(name))
            {
                named.push(format!("{}: {line}", path.display()));
            }
        }
    }
    assert!(named.is_empty(), "{named:#?}");
}

#[test]
fn no_production_source_literal_names_a_prototype_control() {
    let mut named = Vec::new();
    for (file, code) in production() {
        for name in PROTOTYPE_CONTROLS {
            if code.contains(&format!("\"{name}\"")) {
                named.push(format!("{file}: {name}"));
            }
        }
    }
    assert!(named.is_empty(), "{named:#?}");
}

#[test]
fn the_settings_page_shows_no_prototype_control_in_either_language() {
    let mut named = Vec::new();
    for language in LANGUAGES {
        let mut window = Window::open(language, 1.0, Size::Min);
        window.world.backed = true;
        window.show(Route::Settings);
        for text in window.texts() {
            if PROTOTYPE_CONTROLS
                .iter()
                .any(|name| text.eq_ignore_ascii_case(name))
            {
                named.push(format!("{language:?}: {text}"));
            }
        }
    }
    assert!(named.is_empty(), "{named:#?}");
}

#[test]
fn the_view_bar_is_shown_by_no_production_caller() {
    let mut callers = Vec::new();
    for (file, code) in production() {
        if file == "widgets/grid/view_bar.rs" {
            continue;
        }
        for (start, _) in code.match_indices("view_bar::") {
            let rest = &code[start + "view_bar::".len()..];
            let imported = match rest.strip_prefix('{') {
                Some(list) => list
                    .split('}')
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .any(|name| name.trim() == "show"),
                None => {
                    rest.starts_with("show")
                        && !rest[4..].starts_with(|ch: char| ch.is_alphanumeric() || ch == '_')
                }
            };
            if imported {
                callers.push(file.clone());
            }
        }
    }
    assert!(
        callers.is_empty(),
        "view_bar::show is called by {callers:?}"
    );
}

#[test]
fn the_dashboard_is_the_one_production_caller_of_the_view_bar_execute() {
    let callers: Vec<String> = production()
        .into_iter()
        .filter(|(file, code)| {
            file != "widgets/grid/view_bar.rs"
                && (code.contains("view_bar::{") || code.contains("view_bar::execute"))
        })
        .map(|(file, _)| file)
        .collect();
    assert!(
        callers
            .iter()
            .any(|file| file == "features/dashboard/worker.rs"),
        "{callers:?}"
    );
}
