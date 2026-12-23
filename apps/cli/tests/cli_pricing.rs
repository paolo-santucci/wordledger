//! Catalogue, unit, ratio and price commands of the real binary on synthetic
//! profiles. Every failure leaves stdout empty and one JSON line on stderr.

use std::{
    path::PathBuf,
    process::{Command, Output},
};

use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, CrmBackend, DatasetAdmin, ExternalInterface, NewClient, PolicyAdmin, UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../../tests/support/executable.rs"]
mod executable;

const WRONG_TOKEN: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const UNKNOWN_ID: &str = "000000000000000000000000000000aa";

/// A profile with an empty dataset whose CLI may read and write.
struct Profile {
    name: String,
    path: PathBuf,
    gui: GuiBackend,
}

impl Profile {
    fn new() -> Self {
        let token = tempfile::Builder::new()
            .prefix("cli-")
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
    fn client(&self) -> String {
        let request: NewClient =
            serde_json::from_value(json!({"kind": "client", "name": "Synthetic"})).unwrap();
        let client = self.gui.create_client(&request, None).unwrap();
        serde_json::to_value(client.id)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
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

    /// The JSON answer of a command that succeeds.
    fn answer(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?} {output:?}");
        assert!(output.stderr.is_empty(), "{args:?} {output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// Writes a request file and returns its path.
    fn input(&self, request: &Value) -> String {
        let path = self.path.join("request.json");
        std::fs::write(&path, request.to_string()).unwrap();
        path.to_str().unwrap().to_owned()
    }

    /// The exit status, code and reason of a command that fails.
    fn failure(&self, args: &[&str]) -> (i32, String, Option<String>) {
        let output = self.run(args);
        assert!(output.stdout.is_empty(), "{args:?} {output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr.lines().count(), 1, "{args:?} {stderr}");
        let line: Value = serde_json::from_str(&stderr).unwrap();
        let exit = output.status.code().unwrap();
        assert_eq!(line["exit"], exit, "{args:?} {stderr}");
        let code = line["error"]["code"].as_str().unwrap().to_owned();
        let reason = line["error"]["reason"].as_str().map(str::to_owned);
        (exit, code, reason)
    }

    /// Runs a command with `--dry-run`, then confirms the plan it showed.
    fn confirmed(&self, args: &[&str]) -> Value {
        let plan = self.answer(&[args, &["--dry-run"]].concat());
        let token = text(&plan["planned"]["token"]);
        self.answer(&[args, &["--confirm", &token]].concat())["applied"].take()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn text(value: &Value) -> String {
    value.as_str().expect("a text value").to_owned()
}

fn refusal(exit: i32, code: &str, reason: Option<&str>) -> (i32, String, Option<String>) {
    (exit, code.to_owned(), reason.map(str::to_owned))
}

fn not_found() -> (i32, String, Option<String>) {
    refusal(4, "NOT_FOUND", None)
}

fn stale_revision() -> (i32, String, Option<String>) {
    refusal(6, "REVISION_CONFLICT", None)
}

fn names(page: &Value) -> Vec<String> {
    let rows = page["rows"].as_array().expect("a page");
    rows.iter().map(|row| text(&row["name"])).collect()
}

/// A service group, a service and a words unit; returns the service and unit.
fn catalogue(profile: &Profile) -> (String, String) {
    let group = profile.input(&json!({"parent": null, "name": "Translation"}));
    let group = profile.answer(&["service-groups", "create", "--input", &group]);
    let service = profile.input(&json!({
        "group": group["id"], "name": "Synthetic service", "service_type": "translation",
        "source_language": "it", "target_language": "en",
    }));
    let service = profile.answer(&["services", "create", "--input", &service]);
    let unit = profile.input(&json!({"kind": "words", "name": "Words"}));
    let unit = profile.confirmed(&["units", "create", "--input", &unit]);
    (text(&service["id"]), text(&unit["id"]))
}

#[test]
fn service_groups_are_created_listed_changed_and_archived() {
    let profile = Profile::new();
    let request = profile.input(&json!({"parent": null, "name": "Translation"}));
    let create = [
        "service-groups",
        "create",
        "--input",
        &request,
        "--idempotency-key",
        "g1",
    ];
    let created = profile.answer(&create);
    assert_eq!(profile.answer(&create)["id"], created["id"]);
    let id = text(&created["id"]);

    let patch = profile.input(&json!({"name": "Editing"}));
    let update = [
        "service-groups",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.answer(&update)["name"], "Editing");
    assert_eq!(profile.failure(&update), stale_revision());

    let archived = profile.answer(&["service-groups", "archive", &id, "--expected-revision", "1"]);
    assert!(archived["archived_at"].is_string(), "{archived}");
    let list = ["service-groups", "list", "--archived", "archived"];
    assert_eq!(names(&profile.answer(&list)), ["Editing"]);
    let restored = profile.answer(&[
        "service-groups",
        "unarchive",
        &id,
        "--expected-revision",
        "2",
    ]);
    assert!(restored["archived_at"].is_null(), "{restored}");
}

#[test]
fn services_are_shown_searched_changed_and_archived() {
    let profile = Profile::new();
    let (id, _) = catalogue(&profile);

    assert_eq!(
        profile.answer(&["services", "show", &id])["name"],
        "Synthetic service"
    );
    assert_eq!(
        profile.failure(&["services", "show", UNKNOWN_ID]),
        not_found()
    );
    let list = |search: &str| names(&profile.answer(&["services", "list", "--search", search]));
    assert_eq!(list("synth"), ["Synthetic service"]);
    assert!(list("absent").is_empty());

    let patch = profile.input(&json!({"name": "Revision"}));
    let update = [
        "services",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.answer(&update)["name"], "Revision");
    profile.answer(&["services", "archive", &id, "--expected-revision", "1"]);
    assert!(names(&profile.answer(&["services", "list"])).is_empty());
    let restored = profile.answer(&["services", "unarchive", &id, "--expected-revision", "2"]);
    assert!(restored["archived_at"].is_null(), "{restored}");
}

#[test]
fn units_are_created_and_changed_only_through_a_confirmed_plan() {
    let profile = Profile::new();
    let request = profile.input(&json!({"kind": "words", "name": "Words"}));
    let create = [
        "units",
        "create",
        "--input",
        &request,
        "--idempotency-key",
        "u1",
    ];
    assert_eq!(
        profile.failure(&create),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );
    let wrong = [&create[..], &["--confirm", WRONG_TOKEN]].concat();
    assert_eq!(profile.failure(&wrong), refusal(6, "PLAN_STALE", None));
    assert!(names(&profile.answer(&["units", "list"])).is_empty());

    let plan = profile.answer(&[&create[..], &["--dry-run"]].concat());
    let token = text(&plan["planned"]["token"]);
    let confirm = [&create[..], &["--confirm", &token]].concat();
    let id = text(&profile.answer(&confirm)["applied"]["id"]);
    assert_eq!(text(&profile.answer(&confirm)["applied"]["id"]), id);

    let patch = profile.input(&json!({"name": "Source words"}));
    let update = [
        "units",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.confirmed(&update)["name"], "Source words");
    profile.confirmed(&["units", "archive", &id, "--expected-revision", "1"]);
    assert_eq!(
        names(&profile.answer(&["units", "list", "--archived", "all"])),
        ["Source words"]
    );
    let restored = profile.confirmed(&["units", "unarchive", &id, "--expected-revision", "2"]);
    assert!(restored["archived_at"].is_null(), "{restored}");
}

#[test]
fn ratios_are_created_listed_changed_and_archived_through_a_plan() {
    let profile = Profile::new();
    let unit = |kind: &str| {
        let request = profile.input(&json!({"kind": kind, "name": kind}));
        text(&profile.confirmed(&["units", "create", "--input", &request])["id"])
    };
    let (pages, words) = (unit("pages"), unit("words"));
    let request = profile.input(&json!({"from": pages, "to": words, "ratio": "250"}));
    let create = ["ratios", "create", "--input", &request];
    let id = text(&profile.confirmed(&create)["id"]);
    assert_eq!(
        profile.failure(&[&create[..], &["--dry-run"]].concat()),
        refusal(5, "RULE_VIOLATION", Some("DUPLICATE_ACTIVE_RATIO"))
    );

    let patch = profile.input(&json!({"ratio": "300"}));
    let update = [
        "ratios",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.confirmed(&update)["ratio"], "300");
    profile.confirmed(&["ratios", "archive", &id, "--expected-revision", "1"]);
    let list = profile.answer(&["ratios", "list", "--archived", "archived", "--limit", "1"]);
    assert_eq!(list["rows"][0]["id"], id.as_str());
}

#[test]
fn prices_are_created_resolved_previewed_and_changed() {
    let profile = Profile::new();
    let (service, unit) = catalogue(&profile);
    let client = profile.client();
    let price = json!({
        "client": null, "service": service, "unit": unit,
        "currency": "EUR", "unit_price": "0.085",
    });
    let request = profile.input(&price);
    let create = ["prices", "create", "--input", &request];
    let id = text(&profile.confirmed(&create)["id"]);
    assert_eq!(
        profile.failure(&[&create[..], &["--dry-run"]].concat()),
        refusal(5, "RULE_VIOLATION", Some("DUPLICATE_ACTIVE_PRICE"))
    );
    assert_eq!(
        profile.answer(&["prices", "show", &id])["unit_price"],
        "0.085"
    );
    assert_eq!(
        profile.failure(&["prices", "show", UNKNOWN_ID]),
        not_found()
    );

    let key = profile.input(&json!({
        "client": client, "service": service, "unit": unit, "currency": "EUR",
    }));
    let resolution = profile.answer(&["prices", "resolve", "--input", &key]);
    assert_eq!(resolution["source"], "general");
    assert_eq!(resolution["price"]["id"], id.as_str());

    let item = profile.input(&json!({
        "client": client, "currency": "EUR", "service": service,
        "pricing": {"mode": "per_unit", "unit": unit, "quantity": "1000", "conversion": null},
    }));
    let preview = profile.answer(&["prices", "preview", "--input", &item]);
    assert_eq!(preview["total"]["amount"], "85.00", "{preview}");

    let patch = profile.input(&json!({"unit_price": "0.09"}));
    let update = [
        "prices",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.confirmed(&update)["unit_price"], "0.09");
    let stale = [&update[..], &["--dry-run"]].concat();
    assert_eq!(profile.failure(&stale), stale_revision());
    profile.confirmed(&["prices", "archive", &id, "--expected-revision", "1"]);
    assert_eq!(profile.answer(&["prices", "list"])["rows"], json!([]));
    let restored = profile.confirmed(&["prices", "unarchive", &id, "--expected-revision", "2"]);
    assert!(restored["archived_at"].is_null(), "{restored}");
}

#[test]
fn general_prices_are_copied_to_a_client_once_per_key() {
    let profile = Profile::new();
    let (service, unit) = catalogue(&profile);
    let client = profile.client();
    let request = profile.input(&json!({
        "client": null, "service": service, "unit": unit,
        "currency": "EUR", "unit_price": "0.085",
    }));
    let source = text(&profile.confirmed(&["prices", "create", "--input", &request])["id"]);

    let request = profile.input(&json!({"client": client, "sources": [source]}));
    let copy = [
        "prices",
        "copy",
        "--input",
        &request,
        "--idempotency-key",
        "c1",
    ];
    let plan = profile.answer(&[&copy[..], &["--dry-run"]].concat());
    let token = text(&plan["planned"]["token"]);
    let confirm = [&copy[..], &["--confirm", &token]].concat();
    let copied = profile.answer(&confirm);
    assert_eq!(profile.answer(&confirm), copied);
    let listed = profile.answer(&["prices", "list", "--client", &client]);
    assert_eq!(listed["rows"][0]["id"], copied["applied"][0]["id"]);
    assert_eq!(listed["rows"].as_array().map(Vec::len), Some(1));

    let other = profile.input(&json!({
        "client": null, "service": service, "unit": unit,
        "currency": "USD", "unit_price": "0.1",
    }));
    let other = text(&profile.confirmed(&["prices", "create", "--input", &other])["id"]);
    let request = profile.input(&json!({"client": client, "sources": [other]}));
    let reused = [
        "prices",
        "copy",
        "--input",
        &request,
        "--idempotency-key",
        "c1",
    ];
    let plan = profile.answer(&[&reused[..], &["--dry-run"]].concat());
    let token = text(&plan["planned"]["token"]);
    assert_eq!(
        profile.failure(&[&reused[..], &["--confirm", &token]].concat()),
        refusal(5, "IDEMPOTENCY_KEY_REUSED", None)
    );
}
