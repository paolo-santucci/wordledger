//! Clients, contacts and marketing history on the real binary, against a
//! synthetic profile.

use std::{
    path::PathBuf,
    process::{Command, Output},
};

use serde_json::{Value, json};
use wl_backend_api::{AccessMode, DatasetAdmin, ExternalInterface, PolicyAdmin, UserConfirmed};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../../tests/support/executable.rs"]
mod executable;

const UNKNOWN_ID: &str = "000000000000000000000000000000aa";

/// A synthetic profile with a dataset, removed when the test ends.
struct Profile {
    name: String,
    path: PathBuf,
    owner: GuiBackend,
}

impl Profile {
    fn new(mode: AccessMode) -> Self {
        let token = tempfile::Builder::new()
            .prefix("cli-crm-")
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
        let owner = GuiBackend::open_profile(&name).unwrap();
        owner.create_dataset(UserConfirmed::by_owner()).unwrap();
        let profile = Self { name, path, owner };
        profile.allow(mode);
        profile
    }

    fn allow(&self, mode: AccessMode) {
        let interface = ExternalInterface::Cli;
        let revision = self.owner.policy(interface).unwrap().revision;
        self.owner
            .set_policy(interface, mode, revision, true)
            .unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(executable::built_executable(env!(
            "CARGO_BIN_EXE_wordlegger-cli"
        )))
        .env(DEVELOPMENT_PROFILE_ENV, &self.name)
        .args(args)
        .output()
        .unwrap()
    }

    /// The text of a successful command, which leaves stderr empty.
    fn text(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?} {output:?}");
        assert!(output.stderr.is_empty(), "{args:?} {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.text(args)).unwrap()
    }

    /// A failed command: nothing on stdout and one JSON line on stderr.
    fn refused(&self, args: &[&str], exit: i32, code: &str) {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(exit), "{args:?} {output:?}");
        assert!(output.stdout.is_empty(), "{args:?} {output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr.lines().count(), 1, "{args:?} {stderr}");
        let line: Value = serde_json::from_str(&stderr).unwrap();
        assert_eq!(line["error"]["code"], code, "{args:?}");
        assert_eq!(line["exit"], exit, "{args:?}");
    }

    /// Writes a request and returns the path to give to `--input`.
    fn input(&self, request: Value) -> String {
        let file = self.path.join("request.json");
        std::fs::write(&file, request.to_string()).unwrap();
        file.to_str().unwrap().to_owned()
    }

    fn create(&self, noun: &str, request: Value) -> Value {
        self.json(&[noun, "create", "--input", &self.input(request)])
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn id(record: &Value) -> &str {
    record["id"].as_str().unwrap()
}

fn names(page: &Value) -> Vec<&str> {
    let rows = page["rows"].as_array().unwrap();
    rows.iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect()
}

fn client(profile: &Profile, kind: &str, name: &str) -> Value {
    profile.create("clients", json!({"kind": kind, "name": name}))
}

#[test]
fn a_created_client_is_shown_as_it_was_answered_and_can_be_changed() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let made = client(&profile, "prospect", "Synthetic");

    assert_eq!(profile.json(&["clients", "show", id(&made)]), made);

    let patch = profile.input(json!({"name": "Renamed"}));
    let update = [
        "clients",
        "update",
        id(&made),
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    let updated = profile.json(&update);
    assert_eq!(updated["name"], "Renamed");
    assert_eq!(updated["revision"], 1);
    profile.refused(&update, 6, "REVISION_CONFLICT");

    let convert = ["clients", "convert", id(&made), "--expected-revision", "1"];
    assert_eq!(profile.json(&convert)["kind"]["value"], "client");
    profile.refused(&["clients", "show", UNKNOWN_ID], 4, "NOT_FOUND");
}

#[test]
fn a_repeated_keyed_create_answers_the_first_client() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let input = profile.input(json!({"kind": "client", "name": "Synthetic"}));
    let create = [
        "clients",
        "create",
        "--input",
        &input,
        "--idempotency-key",
        "key-1",
    ];

    assert_eq!(profile.json(&create), profile.json(&create));

    assert_eq!(names(&profile.json(&["clients", "list"])), ["Synthetic"]);
}

#[test]
fn clients_are_listed_by_kind_search_and_page() {
    let profile = Profile::new(AccessMode::ReadWrite);
    for (kind, name) in [
        ("client", "Alpha"),
        ("prospect", "Beta"),
        ("client", "Gamma"),
    ] {
        client(&profile, kind, name);
    }
    let list = |extra: &[&str]| profile.json(&[&["clients", "list"][..], extra].concat());

    assert_eq!(names(&list(&["--kind", "prospect"])), ["Beta"]);
    assert_eq!(names(&list(&["--search", "amm"])), ["Gamma"]);

    let first = list(&["--limit", "2"]);
    assert_eq!(names(&first), ["Alpha", "Beta"]);
    let cursor = first["next"].as_str().unwrap();
    let second = list(&["--limit", "2", "--cursor", cursor]);
    assert_eq!(names(&second), ["Gamma"]);
    assert_eq!(second["next"], Value::Null);
}

#[test]
fn a_client_is_archived_only_after_its_plan_is_confirmed() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let made = client(&profile, "client", "Synthetic");
    let archive = |extra: &[&'static str]| {
        let base = ["clients", "archive", id(&made), "--expected-revision", "0"];
        [&base[..], extra].concat()
    };

    profile.refused(&archive(&[]), 9, "CONFIRMATION_REQUIRED");
    let dry_run = profile.json(&archive(&["--dry-run"]));
    let token = dry_run["planned"]["token"].as_str().unwrap();
    assert_eq!(profile.json(&["clients", "show", id(&made)]), made);

    let mut confirm = archive(&["--confirm"]);
    confirm.push(token);
    let applied = profile.json(&confirm);
    assert!(applied["applied"]["archived_at"].is_string(), "{applied}");

    assert!(names(&profile.json(&["clients", "list"])).is_empty());
    let archived = ["clients", "list", "--archived", "archived"];
    assert_eq!(names(&profile.json(&archived)), ["Synthetic"]);

    let revision = applied["applied"]["revision"].to_string();
    let unarchive = [
        "clients",
        "unarchive",
        id(&made),
        "--expected-revision",
        &revision,
    ];
    assert_eq!(profile.json(&unarchive)["archived_at"], Value::Null);
}

#[test]
fn a_contact_is_created_listed_changed_and_archived() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let owner = client(&profile, "client", "Synthetic");
    let made = profile.create("contacts", json!({"client": id(&owner), "name": "Contact"}));
    let list = ["contacts", "list", "--client", id(&owner)];

    assert_eq!(profile.json(&["contacts", "show", id(&made)]), made);
    assert_eq!(names(&profile.json(&list)), ["Contact"]);

    let patch = profile.input(json!({"role": "Buyer"}));
    let update = [
        "contacts",
        "update",
        id(&made),
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.json(&update)["role"], "Buyer");
    profile.refused(&update, 6, "REVISION_CONFLICT");

    let archive = ["contacts", "archive", id(&made), "--expected-revision", "1"];
    assert!(profile.json(&archive)["archived_at"].is_string());
    assert!(names(&profile.json(&list)).is_empty());
    let unarchive = [
        "contacts",
        "unarchive",
        id(&made),
        "--expected-revision",
        "2",
    ];
    assert_eq!(profile.json(&unarchive)["archived_at"], Value::Null);
    profile.refused(&["contacts", "show", UNKNOWN_ID], 4, "NOT_FOUND");
}

#[test]
fn a_history_entry_is_created_listed_and_closed() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let owner = client(&profile, "prospect", "Synthetic");
    let entry = |kind: &str| {
        let request = json!({
            "client": id(&owner), "kind": kind, "occurred_on": "2026-03-10", "text": "Called",
        });
        profile.create("history", request)
    };
    let note = entry("note");
    let follow_up = entry("follow_up");
    let list = ["history", "list", "--client", id(&owner)];
    let open = [
        "history",
        "list",
        "--client",
        id(&owner),
        "--status",
        "open",
    ];

    assert_eq!(profile.json(&list)["rows"].as_array().unwrap().len(), 2);
    assert_eq!(profile.json(&open)["rows"], json!([follow_up]));

    let patch = profile.input(json!({"done": true}));
    let update = [
        "history",
        "update",
        id(&follow_up),
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert!(profile.json(&update)["done_at"].is_string());
    assert_eq!(profile.json(&open)["rows"], json!([]));
    profile.refused(&update, 6, "REVISION_CONFLICT");
    assert_ne!(note["id"], follow_up["id"]);
    let unknown = ["history", "list", "--client", UNKNOWN_ID];
    profile.refused(&unknown, 4, "NOT_FOUND");
}

#[test]
fn a_read_only_interface_reads_and_writes_nothing() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let made = client(&profile, "client", "Synthetic");
    profile.allow(AccessMode::ReadOnly);
    let owner = id(&made);

    for (noun, request) in [
        ("clients", json!({"kind": "client", "name": "Other"})),
        ("contacts", json!({"client": owner, "name": "Contact"})),
        (
            "history",
            json!({"client": owner, "kind": "note", "occurred_on": "2026-03-10", "text": "x"}),
        ),
    ] {
        let input = profile.input(request);
        profile.refused(&[noun, "create", "--input", &input], 3, "ACCESS_DENIED");
    }

    assert_eq!(names(&profile.json(&["clients", "list"])), ["Synthetic"]);
}

#[test]
fn csv_and_table_have_the_same_dotted_keys() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let request = json!({
        "kind": "client",
        "name": "Synthetic",
        "minimum_fee": {"amount": {"currency": "EUR", "amount": "10.00"}, "scope": "job"},
    });
    let made = profile.create("clients", request);
    let show = |format| profile.text(&["clients", "show", id(&made), "--format", format]);

    let (csv, table) = (show("csv"), show("table"));
    let csv_keys: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    let table_keys: Vec<&str> = table.lines().next().unwrap().split_whitespace().collect();

    assert_eq!(csv_keys, table_keys);
    for key in [
        "kind.value",
        "minimum_fee.amount.amount",
        "minimum_fee.scope.value",
    ] {
        assert!(csv_keys.contains(&key), "{key} in {csv_keys:?}");
    }
}
