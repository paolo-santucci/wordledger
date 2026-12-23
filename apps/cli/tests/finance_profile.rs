//! The synthetic profile the finance process tests share, and the values they
//! read from the JSON the real binary prints.

#![allow(dead_code, clippy::new_without_default)]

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
#[path = "../../../crates/backend-local/tests/support/issuing.rs"]
mod issuing;

/// An issue without a validator, for a client with no locale.
const ORIGINAL: [&str; 3] = ["--ordinary-pdf", "--language", "en"];

pub struct Profile {
    name: String,
    pub path: PathBuf,
    pub gui: GuiBackend,
}

impl Profile {
    /// A profile nobody has set up: the CLI is disabled and nothing is stored.
    pub fn untouched() -> (String, PathBuf) {
        let token = tempfile::Builder::new()
            .prefix("cli-fin-")
            .rand_bytes(20)
            .tempdir()
            .unwrap();
        let name = token.path().file_name().unwrap().to_str().unwrap();
        let name = name.to_ascii_lowercase();
        let path = development_profile_dir(&name).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::create_dir(&path).unwrap();
        (name, path)
    }

    /// A profile without a dataset, for a restore.
    pub fn opened() -> Self {
        let (name, path) = Self::untouched();
        let gui = GuiBackend::open_profile(&name).unwrap();
        Self { name, path, gui }
    }

    /// A profile with an empty dataset whose CLI may read and write.
    pub fn new() -> Self {
        let profile = Self::opened();
        profile
            .gui
            .create_dataset(UserConfirmed::by_owner())
            .unwrap();
        issuing::ready(&profile.gui);
        profile.access(AccessMode::ReadWrite);
        profile
    }

    pub fn access(&self, mode: AccessMode) {
        let policy = self.gui.policy(ExternalInterface::Cli).unwrap();
        self.gui
            .set_policy(ExternalInterface::Cli, mode, policy.revision, true)
            .unwrap();
    }

    pub fn run(&self, args: &[&str]) -> Output {
        run(&self.name, args)
    }

    /// The JSON answer of a command that succeeds.
    pub fn answer(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.printed(args)).unwrap()
    }

    /// The stdout of a command that succeeds.
    pub fn printed(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?} {output:?}");
        assert!(output.stderr.is_empty(), "{args:?} {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The exit status, code and reason of a command that fails.
    pub fn failure(&self, args: &[&str]) -> (i32, String, Option<String>) {
        failure(args, self.run(args))
    }

    /// Writes a request file and returns its path.
    pub fn input(&self, name: &str, request: &Value) -> String {
        let path = self.path.join(format!("{name}.json"));
        std::fs::write(&path, request.to_string()).unwrap();
        path.to_str().unwrap().to_owned()
    }

    /// Runs a command with `--dry-run`, then confirms the plan it showed.
    pub fn confirmed(&self, args: &[&str]) -> Value {
        let token = self.token(args);
        self.answer(&[args, &["--confirm", &token]].concat())["applied"].take()
    }

    pub fn token(&self, args: &[&str]) -> String {
        let plan = self.answer(&[args, &["--dry-run"]].concat());
        text(&plan["planned"]["token"])
    }

    /// Creates a client directly: its CLI commands are not under test here.
    pub fn client(&self, currency: Option<&str>) -> String {
        let request: NewClient = serde_json::from_value(json!({
            "kind": "client", "name": "Synthetic", "currency": currency,
        }))
        .unwrap();
        let client = self.gui.create_client(&request, None).unwrap();
        text(&serde_json::to_value(client.id).unwrap())
    }

    /// A completed job with the flat amount `amount`.
    pub fn completed_job(&self, client: &str, currency: &str, amount: &str) -> String {
        let request = self.input(
            "job",
            &json!({
                "client": client, "name": "Synthetic job", "currency": currency,
                "pricing": {"mode": "flat", "rate": {"manual": amount}},
            }),
        );
        let id = text(&self.answer(&["jobs", "create", "--input", &request])["id"]);
        self.complete(&id);
        id
    }

    pub fn complete(&self, job: &str) {
        let at = self.input("completed", &json!("2025-01-02T09:00"));
        let revision = revision(&self.answer(&["jobs", "show", job]));
        self.answer(&[
            "jobs",
            "complete",
            job,
            "--expected-revision",
            &revision,
            "--input",
            &at,
        ]);
    }

    pub fn draft(&self, client: &str, currency: &str, jobs: &[&str], components: Value) -> Value {
        let request = self.input(
            "draft",
            &json!({
                "client": client, "currency": currency, "jobs": jobs, "components": components,
            }),
        );
        self.answer(&["invoices", "draft", "create", "--input", &request])
    }

    /// An issued invoice of one flat job. `rate` is `None` in EUR.
    pub fn invoice(
        &self,
        client: &str,
        currency: &str,
        amount: &str,
        issue_on: &str,
        rate: Option<&str>,
    ) -> Value {
        let job = self.completed_job(client, currency, amount);
        let draft = self.draft(client, currency, &[&job], json!([]));
        self.issue(&draft, issue_on, rate)
    }

    pub fn issue(&self, draft: &Value, issue_on: &str, rate: Option<&str>) -> Value {
        let (id, revision) = (text(&draft["id"]), revision(draft));
        let mut args = vec![
            "invoices",
            "issue",
            &id,
            "--expected-revision",
            &revision,
            "--issue-on",
            issue_on,
        ];
        if let Some(rate) = rate {
            args.extend(["--rate", rate, "--rate-on", issue_on]);
        }
        args.extend(ORIGINAL);
        self.confirmed(&args)
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn run(profile: &str, args: &[&str]) -> Output {
    Command::new(executable::built_executable(env!(
        "CARGO_BIN_EXE_wordledger-cli"
    )))
    .env(DEVELOPMENT_PROFILE_ENV, profile)
    .args(args)
    .output()
    .unwrap()
}

/// A failure leaves stdout empty and one JSON line on stderr.
pub fn failure(args: &[&str], output: Output) -> (i32, String, Option<String>) {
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

pub fn refusal(exit: i32, code: &str, reason: Option<&str>) -> (i32, String, Option<String>) {
    (exit, code.to_owned(), reason.map(str::to_owned))
}

pub fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not text: {value}"))
        .to_owned()
}

/// The `revision` of a record, as an argument.
pub fn revision(record: &Value) -> String {
    let revision = record["revision"].as_i64();
    revision
        .unwrap_or_else(|| panic!("no revision: {record}"))
        .to_string()
}

pub fn rows(page: &Value) -> &[Value] {
    page["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("no rows: {page}"))
}

/// A payment or refund request. `rate` is `None` in EUR.
pub fn movement(
    client: &str,
    currency: &str,
    date: &str,
    gross: &str,
    rate: Option<&str>,
    allocations: Value,
) -> Value {
    let rate = rate.map(|rate| json!({"rate": rate, "rate_on": date}));
    json!({
        "client": client, "currency": currency, "date": date,
        "amounts": {"gross": gross}, "rate": rate, "allocations": allocations,
    })
}

pub fn to_invoice(invoice: &str, amount: &str) -> Value {
    json!({"document": {"invoice": invoice}, "document_amount": amount})
}
