//! Quote commands of the real binary on synthetic profiles. Every failure leaves
//! stdout empty and one JSON line on stderr.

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
        text(&serde_json::to_value(client.id).unwrap())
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
        let code = text(&line["error"]["code"]);
        let reason = line["error"]["reason"].as_str().map(str::to_owned);
        (exit, code, reason)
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

fn rule(reason: &str) -> (i32, String, Option<String>) {
    refusal(5, "RULE_VIOLATION", Some(reason))
}

fn not_found() -> (i32, String, Option<String>) {
    refusal(4, "NOT_FOUND", None)
}

fn stale_revision() -> (i32, String, Option<String>) {
    refusal(6, "REVISION_CONFLICT", None)
}

/// A quote of one flat item; returns its id.
fn quote(profile: &Profile, client: &str) -> String {
    let request = profile.input(&json!({
        "client": client, "title": "Website", "currency": "EUR",
        "items": [{"name": "Homepage", "pricing": {"mode": "flat", "rate": {"manual": "100.00"}}}],
    }));
    let created = profile.answer(&["quotes", "create", "--input", &request]);
    text(&created["id"])
}

#[test]
fn quotes_are_created_listed_shown_and_changed() {
    let profile = Profile::new();
    let client = profile.client();
    let request = profile.input(&json!({"client": client, "title": "Website", "currency": "EUR"}));
    let create = [
        "quotes",
        "create",
        "--input",
        &request,
        "--idempotency-key",
        "q1",
    ];
    let created = profile.answer(&create);
    assert_eq!(profile.answer(&create)["id"], created["id"]);
    let id = text(&created["id"]);
    assert_eq!(profile.answer(&["quotes", "show", &id])["title"], "Website");
    assert_eq!(
        profile.failure(&["quotes", "show", UNKNOWN_ID]),
        not_found()
    );

    let list = |filters: &[&str]| {
        let page = profile.answer(&[&["quotes", "list"][..], filters].concat());
        page["rows"].as_array().map(Vec::len)
    };
    assert_eq!(list(&["--client", &client, "--status", "unknown"]), Some(1));
    assert_eq!(list(&["--client", UNKNOWN_ID]), Some(0));
    assert_eq!(list(&["--status", "accepted"]), Some(0));

    let patch = profile.input(&json!({"title": "Brochure"}));
    let update = [
        "quotes",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.answer(&update)["title"], "Brochure");
    assert_eq!(profile.failure(&update), stale_revision());
}

#[test]
fn an_accepted_quote_is_converted_once_per_key() {
    let profile = Profile::new();
    let id = quote(&profile, &profile.client());
    let target = profile.input(&json!({"project": {"name": null}}));
    let convert = [
        "quotes",
        "convert",
        &id,
        "--input",
        &target,
        "--expected-revision",
    ];
    let early = [&convert[..], &["0"]].concat();
    assert_eq!(profile.failure(&early), rule("QUOTE_NOT_ACCEPTED"));
    let accepted = profile.answer(&["quotes", "accept", &id, "--expected-revision", "0"]);
    assert_eq!(accepted["status"]["code"], "accepted");

    let keyed = [&convert[..], &["1", "--idempotency-key", "k1"]].concat();
    let converted = profile.answer(&keyed);
    assert!(converted["project"].is_string(), "{converted}");
    assert_eq!(converted["jobs"].as_array().map(Vec::len), Some(1));
    let replayed = profile.answer(&keyed);
    assert_eq!(replayed["project"], converted["project"]);
    assert_eq!(replayed["jobs"], converted["jobs"]);

    let again = [&convert[..], &["2"]].concat();
    assert_eq!(profile.failure(&again), rule("QUOTE_ALREADY_CONVERTED"));
}

#[test]
fn quotes_are_rejected_and_cloned() {
    let profile = Profile::new();
    let id = quote(&profile, &profile.client());

    let rejected = profile.answer(&["quotes", "reject", &id, "--expected-revision", "0"]);
    assert_eq!(rejected["status"]["code"], "rejected");
    assert_eq!(
        profile.failure(&["quotes", "accept", &id, "--expected-revision", "0"]),
        stale_revision()
    );
    assert_eq!(
        profile.failure(&["quotes", "accept", UNKNOWN_ID, "--expected-revision", "0"]),
        not_found()
    );

    let clone = ["quotes", "clone", &id, "--idempotency-key", "c1"];
    let copy = profile.answer(&clone);
    assert_eq!(copy["cloned_from"], id.as_str());
    assert_eq!(copy["status"]["code"], "unknown");
    assert_eq!(profile.answer(&clone)["id"], copy["id"]);
    assert_eq!(
        profile.failure(&["quotes", "clone", UNKNOWN_ID]),
        not_found()
    );
}
