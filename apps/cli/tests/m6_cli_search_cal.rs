//! Search, dashboard, calendar and reminder commands of the real binary on a
//! synthetic profile (FR-59, FR-61, FR-80, FR-81, FR-83). Every failure leaves
//! stdout empty and one JSON line on stderr.

use std::{
    path::PathBuf,
    process::{Command, Output},
};

use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, CancelToken, CrmBackend, DatasetAdmin, ExternalInterface, NewClient,
    OperationStage, PolicyAdmin, ProgressSink, SearchAdmin, UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../../tests/support/executable.rs"]
mod executable;

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

/// A profile with an empty dataset whose CLI may read and write.
struct Profile {
    name: String,
    path: PathBuf,
    gui: GuiBackend,
}

impl Profile {
    fn new() -> Self {
        let token = tempfile::Builder::new()
            .prefix("cli-sc-")
            .rand_bytes(20)
            .tempdir()
            .unwrap();
        let name = token
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_ascii_lowercase();
        let path = development_profile_dir(&name).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::create_dir(&path).unwrap();
        let gui = GuiBackend::open_profile(&name).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        let policy = gui.policy(ExternalInterface::Cli).unwrap();
        gui.set_policy(
            ExternalInterface::Cli,
            AccessMode::ReadWrite,
            policy.revision,
            true,
        )
        .unwrap();
        Self { name, path, gui }
    }

    /// Creates a client directly: its CLI commands are not under test here.
    fn client(&self, name: &str) -> String {
        let request: NewClient =
            serde_json::from_value(json!({"kind": "client", "name": name})).unwrap();
        let client = self.gui.create_client(&request, None).unwrap();
        serde_json::to_value(client.id)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// The index is derived data: it is built before a search finds a record.
    fn index(&self) {
        self.gui
            .rebuild_search_index(&CancelToken::default(), &Quiet)
            .unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(executable::built_executable(env!(
            "CARGO_BIN_EXE_wordledger-cli"
        )))
        .env(DEVELOPMENT_PROFILE_ENV, &self.name)
        .args(args)
        .output()
        .unwrap()
    }

    fn stdout(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?} {output:?}");
        assert!(output.stderr.is_empty(), "{args:?} {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The JSON answer of a command that succeeds.
    fn answer(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.stdout(args)).unwrap()
    }

    /// Writes a request file and returns its path.
    fn input(&self, request: &Value) -> String {
        let path = self.path.join("request.json");
        std::fs::write(&path, request.to_string()).unwrap();
        path.to_str().unwrap().to_owned()
    }

    /// The exit status and code of a command that fails.
    fn failure(&self, args: &[&str]) -> (i32, String) {
        let output = self.run(args);
        assert!(output.stdout.is_empty(), "{args:?} {output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr.lines().count(), 1, "{args:?} {stderr}");
        let line: Value = serde_json::from_str(&stderr).unwrap();
        let exit = output.status.code().unwrap();
        assert_eq!(line["exit"], exit, "{args:?} {stderr}");
        (exit, line["error"]["code"].as_str().unwrap().to_owned())
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn subject(client: &str) -> Value {
    json!({"kind": "client", "id": client, "code": null, "number": null})
}

fn reminder_request(client: &str) -> Value {
    json!({"subject": subject(client), "due_at": "2027-03-01T09:00:00.000Z", "note": "Call back"})
}

#[test]
fn fr_other_01_cli_search() {
    let profile = Profile::new();
    profile.client("Rossi Srl");
    profile.client("Bianchi Srl");
    profile.index();

    let found = profile.answer(&["search", "Rossi", "--kind", "client"]);
    let titles: Vec<&str> = found["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| hit["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles.len(), 1, "{found}");
    assert!(titles[0].contains("Rossi"), "{found}");
    assert_eq!(found["truncated"], false);

    let none = profile.answer(&["search", "Rossi", "--kind", "invoice"]);
    assert!(none["hits"].as_array().unwrap().is_empty(), "{none}");

    let too_long = "a".repeat(257);
    assert_eq!(
        profile.failure(&["search", &too_long]),
        (5, "SEARCH_QUERY_INVALID".to_owned())
    );
    assert_eq!(profile.failure(&["search", "Rossi", "--kind", "nope"]).0, 2);
}

#[test]
fn search_hits_print_as_a_table_with_one_line_per_hit() {
    let profile = Profile::new();
    profile.client("Rossi Srl");
    profile.index();

    let table = profile.stdout(&["--format", "table", "search", "Rossi"]);

    assert_eq!(table.lines().count(), 2, "{table}");
    assert!(table.lines().next().unwrap().contains("title"), "{table}");
    assert!(table.contains("Rossi"), "{table}");
}

#[test]
fn the_dashboard_is_printed_with_its_widgets() {
    let profile = Profile::new();

    let dashboard = profile.answer(&["dashboard"]);

    assert!(dashboard["as_of"].is_string(), "{dashboard}");
    assert!(!dashboard["widgets"].as_array().unwrap().is_empty());
    let table = profile.stdout(&["--format", "table", "dashboard"]);
    assert!(table.lines().next().unwrap().contains("widget"), "{table}");
}

#[test]
fn the_calendar_is_a_range_that_is_at_most_366_days() {
    let profile = Profile::new();
    let client = profile.client("Rossi Srl");
    let input = profile.input(&reminder_request(&client));
    profile.answer(&["reminder", "save", "--input", &input]);

    let range = ["calendar", "--from", "2027-01-01", "--to", "2027-12-31"];
    let entries = profile.answer(&range);
    let kinds: Vec<&str> = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["reminder"], "{entries}");
    let done = profile.answer(&[&range[..], &["--status", "done"]].concat());
    assert!(done.as_array().unwrap().is_empty(), "{done}");
    let other = profile.answer(&[&range[..], &["--kind", "invoice_due"]].concat());
    assert!(other.as_array().unwrap().is_empty(), "{other}");

    let invalid = (2, "INVALID_REQUEST".to_owned());
    assert_eq!(
        profile.failure(&["calendar", "--from", "2026-01-01", "--to", "2027-01-02"]),
        invalid
    );
    assert_eq!(
        profile.failure(&["calendar", "--from", "2027-02-01", "--to", "2027-01-01"]),
        invalid
    );
    assert_eq!(profile.failure(&["calendar", "--from", "2027-01-01"]).0, 2);
}

#[test]
fn reminders_are_saved_listed_and_dismissed() {
    let profile = Profile::new();
    let client = profile.client("Rossi Srl");
    let input = profile.input(&reminder_request(&client));

    let saved = profile.answer(&["reminder", "save", "--input", &input]);
    let id = saved["id"].as_str().unwrap().to_owned();
    assert_eq!(saved["state"], "pending");
    let revision = saved["revision"].as_i64().unwrap().to_string();

    let listed = profile.answer(&["reminder", "list", "--state", "pending"]);
    assert_eq!(listed["rows"][0]["id"], id.as_str(), "{listed}");
    let before = profile.answer(&[
        "reminder",
        "list",
        "--due-before",
        "2027-01-01T00:00:00.000Z",
    ]);
    assert!(before["rows"].as_array().unwrap().is_empty(), "{before}");

    let stale = (revision.parse::<i64>().unwrap() + 1000).to_string();
    let refused = profile.failure(&["reminder", "dismiss", &id, "--expected-revision", &stale]);
    assert_eq!(refused, (6, "REVISION_CONFLICT".to_owned()));

    let dismissed = profile.answer(&["reminder", "dismiss", &id, "--expected-revision", &revision]);
    assert_eq!(dismissed["state"], "dismissed", "{dismissed}");
    let pending = profile.answer(&["reminder", "list", "--state", "pending"]);
    assert!(pending["rows"].as_array().unwrap().is_empty(), "{pending}");
}

#[test]
fn a_reminder_change_needs_its_id_and_revision_together() {
    let profile = Profile::new();
    let client = profile.client("Rossi Srl");
    let mut request = reminder_request(&client);
    request["id"] = json!("000000000000000000000000000000aa");
    let input = profile.input(&request);

    let refused = profile.failure(&["reminder", "save", "--input", &input]);

    assert_eq!(refused, (5, "INVALID_VALUE".to_owned()));
    assert_eq!(
        profile
            .failure(&["reminder", "dismiss", "000000000000000000000000000000aa"])
            .0,
        2
    );
}
