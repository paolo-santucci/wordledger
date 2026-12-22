//! AccessKit dump harness (NFR-M6-07, FR-47, FR-104; test row MC-02).
//!
//! It writes the AccessKit tree of every workflow view of the window, in
//! Italian and English, and the log of a Tab walk through each view, so that
//! the native-a11y job can keep them as artefacts.
//!
//! * `mc_02_a11y_dump_names` dumps the jobs list in English in every test run
//!   and checks that the grid headers are named and that no interactive node is
//!   unnamed.
//! * `mc_02_a11y_dump_all_views` is ignored. The native-a11y job runs it with
//!   `WL_A11Y_DIR` naming the directory that receives `<view>_<language>.json`
//!   and `keyboard_walk_<language>.log`.
//!
//! The window is the headless one of the acceptance tests over scripted
//! answers. A screen-reader run and 200 % scaling on a real display are not
//! made here; they stay PARTIAL until the job ran.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::{env, fs};

use eframe::egui::accesskit::{Action, Role};
use wl_backend_api::Language;

use crate::acceptance_tests::{LANGUAGES, Steps, Window, m4_views, views};
use crate::perf_m6::json_string;
use crate::shell::Route;

/// The longest Tab walk recorded for a view.
const MAX_STOPS: usize = 150;
const DIRECTORY: &str = "WL_A11Y_DIR";

/// One node of the tree as the dump records it.
pub(crate) struct Entry {
    role: String,
    name: String,
    value: Option<String>,
    focusable: bool,
    interactive: bool,
    header: bool,
    bounds: Option<[f64; 4]>,
}

impl Entry {
    fn to_json(&self) -> String {
        let value = self
            .value
            .as_deref()
            .map_or_else(|| "null".to_owned(), json_string);
        let bounds = self.bounds.map_or_else(
            || "null".to_owned(),
            |b| format!("[{:.1}, {:.1}, {:.1}, {:.1}]", b[0], b[1], b[2], b[3]),
        );
        format!(
            "{{\"role\": {}, \"name\": {}, \"value\": {value}, \"interactive\": {}, \"focusable\": {}, \"bounds\": {bounds}}}",
            json_string(&self.role),
            json_string(&self.name),
            self.interactive,
            self.focusable,
        )
    }
}

/// The tree of one view in one language, with the log of its Tab walk.
pub(crate) struct Dump {
    view: String,
    language: Language,
    entries: Vec<Entry>,
    walk: Vec<String>,
}

impl Dump {
    /// The column headers of a grid.
    fn headers(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| entry.header)
    }

    /// Interactive nodes without a name.
    fn unnamed(&self) -> Vec<&Entry> {
        let nameless = |entry: &&Entry| entry.interactive && entry.name.trim().is_empty();
        self.entries.iter().filter(nameless).collect()
    }

    fn to_json(&self) -> String {
        let nodes: Vec<String> = self
            .entries
            .iter()
            .map(|entry| format!("    {}", entry.to_json()))
            .collect();
        let walk: Vec<String> = self
            .walk
            .iter()
            .map(|stop| format!("    {}", json_string(stop)))
            .collect();
        format!(
            "{{\n  \"view\": {},\n  \"language\": {},\n  \"nodes\": [\n{}\n  ],\n  \"keyboard_walk\": [\n{}\n  ]\n}}\n",
            json_string(&self.view),
            json_string(code(self.language)),
            nodes.join(",\n"),
            walk.join(",\n"),
        )
    }
}

fn code(language: Language) -> &'static str {
    match language {
        Language::En => "en",
        Language::It => "it",
    }
}

/// What a node answering Click is for: only these are operated, the text runs
/// and selectable labels that also answer it are read.
fn operated(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::ComboBox
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::Link
            | Role::Slider
            | Role::SpinButton
            | Role::Tab
            | Role::MenuItem
            | Role::Switch
    )
}

fn entries(window: &Window) -> Vec<Entry> {
    let nodes = window.tree().nodes.iter();
    nodes
        .map(|(_, node)| {
            let focusable = node.supports_action(Action::Focus);
            let clickable = node.supports_action(Action::Click) && operated(node.role());
            Entry {
                role: format!("{:?}", node.role()),
                name: window.name_of(node),
                value: node.value().map(str::to_owned),
                focusable,
                interactive: focusable || clickable,
                header: node.role() == Role::ColumnHeader,
                bounds: node.bounds().map(|b| [b.x0, b.y0, b.x1, b.y1]),
            }
        })
        .collect()
}

/// Tab through the view; each line is the stop, the role and the name of the
/// focused node. The walk ends where the focus comes back to a stop it had.
fn walk_log(window: &mut Window) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut log = Vec::new();
    for stop in 1..=MAX_STOPS {
        window.tab();
        let focus = window.tree().focus;
        if !seen.insert(focus.0) {
            break;
        }
        let nodes = &window.tree().nodes;
        let role = nodes
            .iter()
            .find(|(id, _)| *id == focus)
            .map_or_else(String::new, |(_, node)| format!("{:?}", node.role()));
        log.push(format!("{stop}\t{role}\t{}", window.focused()));
    }
    log
}

/// The workflow views of the window: the module lists and their editors; the
/// flag says whether the finance world must be complete first.
fn workflow_views() -> Vec<(&'static str, Route, Steps, bool)> {
    let earlier = views()
        .into_iter()
        .map(|(name, route, _, steps)| (name, route, steps, false));
    let finance = m4_views()
        .into_iter()
        .map(|(name, route, _, steps)| (name, route, steps, true));
    earlier.chain(finance).collect()
}

/// The dump of the view called `name`.
fn dump_view(name: &str, language: Language) -> Dump {
    let found = workflow_views().into_iter().find(|view| view.0 == name);
    let (name, route, steps, finance) = found.unwrap_or_else(|| panic!("no view named {name}"));
    let mut window = Window::open(language, 1.0, crate::layout_tests::Size::Min);
    if finance {
        window.world.finance.complete();
    }
    window.go(route);
    steps(&mut window);
    Dump {
        view: name.to_owned(),
        language,
        entries: entries(&window),
        walk: walk_log(&mut window),
    }
}

fn slug(view: &str) -> String {
    let letters = view
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' });
    letters.collect()
}

#[test]
fn mc_02_a11y_dump_names() {
    let dump = dump_view("jobs", Language::En);
    let headers: Vec<_> = dump.headers().collect();
    assert!(
        !headers.is_empty(),
        "the jobs grid has no column header node"
    );
    for header in &headers {
        assert!(
            !header.name.trim().is_empty(),
            "a column header without a name"
        );
    }
    let unnamed: Vec<_> = dump
        .unnamed()
        .iter()
        .map(|entry| entry.role.clone())
        .collect();
    assert!(unnamed.is_empty(), "unnamed interactive nodes: {unnamed:?}");
    assert!(!dump.walk.is_empty(), "the Tab walk reached nothing");
    let json = dump.to_json();
    for key in ["\"view\"", "\"language\"", "\"nodes\"", "\"keyboard_walk\""] {
        assert!(json.contains(key), "{key} is missing: {json}");
    }
}

#[test]
fn mc_02_a11y_dump_finds_a_node_without_a_name() {
    let nameless = Entry {
        role: "Button".to_owned(),
        name: "  ".to_owned(),
        value: None,
        focusable: true,
        interactive: true,
        header: false,
        bounds: None,
    };
    let dump = Dump {
        view: "x".to_owned(),
        language: Language::En,
        entries: vec![nameless],
        walk: Vec::new(),
    };
    assert_eq!(dump.unnamed().len(), 1);
    assert_eq!(slug("job record"), "job_record");
}

#[test]
#[ignore = "native-a11y job: set WL_A11Y_DIR to the directory that receives the dumps"]
fn mc_02_a11y_dump_all_views() {
    let directory = PathBuf::from(env::var_os(DIRECTORY).expect("WL_A11Y_DIR names the directory"));
    fs::create_dir_all(&directory).expect("the output directory");
    let mut unnamed = Vec::new();
    for language in LANGUAGES {
        let mut log = String::new();
        for (name, _, _, _) in workflow_views() {
            let dump = dump_view(name, language);
            let file = format!("{}_{}.json", slug(name), code(language));
            fs::write(directory.join(file), dump.to_json()).expect("a dump file");
            for stop in &dump.walk {
                log.push_str(&format!("{name}\t{stop}\n"));
            }
            unnamed.extend(
                dump.unnamed()
                    .iter()
                    .map(|entry| format!("{name} {}: {}", code(language), entry.role)),
            );
        }
        let file = format!("keyboard_walk_{}.log", code(language));
        fs::write(directory.join(file), log).expect("the walk log");
    }
    assert!(unnamed.is_empty(), "unnamed interactive nodes: {unnamed:?}");
}
