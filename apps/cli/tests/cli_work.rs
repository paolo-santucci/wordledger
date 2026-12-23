//! Workflow, special status, project and job commands of the real binary on
//! synthetic profiles. Every failure leaves stdout empty and one JSON line on
//! stderr.

use std::{
    path::PathBuf,
    process::{Command, Output},
};

use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, AppliesTo, BusinessSettingsAdmin, CrmBackend, DatasetAdmin, ExternalInterface,
    NewClient, NewSpecialStatus, PolicyAdmin, StatusColour, UserConfirmed, WorkBackend,
    WorkflowMode,
};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../../tests/support/executable.rs"]
mod executable;

const UNKNOWN_ID: &str = "000000000000000000000000000000aa";
const COMPLETED_AT: &str = "2026-12-01T10:00";

/// A profile with an empty dataset whose CLI may read and write.
struct Profile {
    name: String,
    path: PathBuf,
    gui: GuiBackend,
}

impl Profile {
    fn new() -> Self {
        let token = tempfile::Builder::new()
            .prefix("cli-work-")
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

    /// The mode is the owner's to change: the CLI has no command for it.
    fn mode(&self, mode: WorkflowMode) {
        let revision = self.gui.workflow().unwrap().revision;
        self.gui.set_workflow_mode(mode, revision).unwrap();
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

fn rule(reason: &str) -> (i32, String, Option<String>) {
    refusal(5, "RULE_VIOLATION", Some(reason))
}

fn not_found() -> (i32, String, Option<String>) {
    refusal(4, "NOT_FOUND", None)
}

fn usage() -> (i32, String, Option<String>) {
    refusal(2, "INVALID_REQUEST", None)
}

fn ids(page: &Value) -> Vec<String> {
    let rows = page["rows"].as_array().expect("a page");
    rows.iter().map(|row| text(&row["id"])).collect()
}

fn project_request(client: &str) -> Value {
    json!({
        "client": client, "name": "Synthetic project", "description": null,
        "start_at": null, "deadline_at": null,
    })
}

fn job_request(client: &str, project: Option<&str>) -> Value {
    json!({
        "client": client, "project": project, "contact": null, "name": "Synthetic job",
        "client_reference": null, "po_number": null, "service_group": null, "service": null,
        "currency": "EUR",
        "pricing": {"mode": "free", "unit": null, "quantity": null, "conversion": null},
        "assigned_at": null, "deadline_at": null, "work_notes": null, "instructions": null,
    })
}

#[test]
fn the_workflow_mode_is_shown_and_cannot_be_set() {
    let profile = Profile::new();
    profile.mode(WorkflowMode::Mixed);

    let workflow = profile.answer(&["workflow", "show"]);
    assert_eq!(workflow["mode"]["value"], "mixed", "{workflow}");
    assert_eq!(workflow["projects"], 0);
    assert_eq!(profile.failure(&["workflow", "set", "project"]), usage());
    assert_eq!(profile.answer(&["workflow", "show"]), workflow);
}

#[test]
fn special_statuses_are_listed_by_archive_state() {
    let profile = Profile::new();
    let status = NewSpecialStatus {
        name: "Waiting".to_owned(),
        colour: StatusColour::Amber,
        applies_to: AppliesTo::Both,
    };
    profile.gui.define_special_status(&status).unwrap();

    let list = profile.answer(&["special-statuses", "list"]);
    assert_eq!(list["rows"][0]["name"], "Waiting", "{list}");
    let archived = profile.answer(&["special-statuses", "list", "--archived", "archived"]);
    assert!(ids(&archived).is_empty());
    assert_eq!(
        profile.failure(&["special-statuses", "list", "--cursor", "not-a-cursor"]),
        refusal(2, "INVALID_REQUEST", Some("CURSOR"))
    );
}

#[test]
fn projects_are_created_changed_completed_and_cancelled() {
    let profile = Profile::new();
    profile.mode(WorkflowMode::Mixed);
    let client = profile.client();
    let request = profile.input(&project_request(&client));
    let create = [
        "projects",
        "create",
        "--input",
        &request,
        "--idempotency-key",
        "p1",
    ];
    let id = text(&profile.answer(&create)["id"]);
    assert_eq!(profile.answer(&create)["id"], id.as_str());
    assert_eq!(
        profile.answer(&["projects", "show", &id])["name"],
        "Synthetic project"
    );
    assert_eq!(
        profile.failure(&["projects", "show", UNKNOWN_ID]),
        not_found()
    );

    let patch = profile.input(&json!({"name": "Revised project"}));
    let update = [
        "projects",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ];
    assert_eq!(profile.answer(&update)["name"], "Revised project");
    assert_eq!(
        profile.failure(&update),
        refusal(6, "REVISION_CONFLICT", None)
    );

    let at = profile.input(&json!(COMPLETED_AT));
    let completed = profile.answer(&[
        "projects",
        "complete",
        &id,
        "--expected-revision",
        "1",
        "--input",
        &at,
    ]);
    assert_eq!(completed["status"]["value"], "completed", "{completed}");
    let reopened = profile.answer(&["projects", "reopen", &id, "--expected-revision", "2"]);
    assert_eq!(reopened["status"]["value"], "open", "{reopened}");

    let cancel = ["projects", "cancel", &id, "--expected-revision", "3"];
    assert_eq!(
        profile.failure(&cancel),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );
    assert_eq!(profile.confirmed(&cancel)["status"]["value"], "cancelled");

    let list =
        |filter: &[&str]| ids(&profile.answer(&[&["projects", "list"][..], filter].concat()));
    assert_eq!(
        list(&["--client", &client, "--status", "cancelled"]),
        [id.as_str()]
    );
    assert!(list(&["--status", "open"]).is_empty());
    assert!(list(&["--client", UNKNOWN_ID]).is_empty());
}

#[test]
fn jobs_are_created_listed_reassigned_completed_and_cancelled() {
    let profile = Profile::new();
    profile.mode(WorkflowMode::Mixed);
    let client = profile.client();
    let request = profile.input(&project_request(&client));
    let project = text(&profile.answer(&["projects", "create", "--input", &request])["id"]);

    let request = profile.input(&job_request(&client, Some(&project)));
    let member = text(&profile.answer(&["jobs", "create", "--input", &request])["id"]);
    let request = profile.input(&job_request(&client, None));
    let create = [
        "jobs",
        "create",
        "--input",
        &request,
        "--idempotency-key",
        "j1",
    ];
    let id = text(&profile.answer(&create)["id"]);
    assert_eq!(profile.answer(&create)["id"], id.as_str());

    let list = |filter: &[&str]| ids(&profile.answer(&[&["jobs", "list"][..], filter].concat()));
    assert_eq!(list(&["--client", &client]).len(), 2);
    assert!(list(&["--client", UNKNOWN_ID]).is_empty());
    assert_eq!(list(&["--project", &project]), [member.as_str()]);
    assert_eq!(list(&["--independent"]), [id.as_str()]);

    assert_eq!(
        profile.answer(&["jobs", "show", &id])["name"],
        "Synthetic job"
    );
    assert_eq!(profile.failure(&["jobs", "show", UNKNOWN_ID]), not_found());

    let patch = profile.input(&json!({"name": "Revised job"}));
    let updated = profile.answer(&[
        "jobs",
        "update",
        &id,
        "--expected-revision",
        "0",
        "--input",
        &patch,
    ]);
    assert_eq!(updated["name"], "Revised job");

    let moved = profile.answer(&[
        "jobs",
        "reassign",
        &id,
        "--expected-revision",
        "1",
        "--project",
        &project,
    ]);
    assert_eq!(moved["project"], project.as_str(), "{moved}");
    let detached = profile.answer(&[
        "jobs",
        "reassign",
        &id,
        "--expected-revision",
        "2",
        "--independent",
    ]);
    assert!(detached["project"].is_null(), "{detached}");

    let at = profile.input(&json!(COMPLETED_AT));
    let completed = profile.answer(&[
        "jobs",
        "complete",
        &id,
        "--expected-revision",
        "3",
        "--input",
        &at,
    ]);
    assert_eq!(completed["status"]["value"], "completed", "{completed}");
    assert_eq!(list(&["--status", "completed"]), [id.as_str()]);
    let reopened = profile.answer(&["jobs", "reopen", &id, "--expected-revision", "4"]);
    assert_eq!(reopened["status"]["value"], "open", "{reopened}");

    let cancel = ["jobs", "cancel", &id, "--expected-revision", "5"];
    assert_eq!(
        profile.failure(&cancel),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );
    assert_eq!(list(&["--status", "cancelled"]).len(), 0);
    assert_eq!(profile.confirmed(&cancel)["status"]["value"], "cancelled");
    assert_eq!(list(&["--status", "cancelled"]), [id.as_str()]);
}

#[test]
fn work_the_mode_does_not_allow_is_refused_by_its_rule() {
    let profile = Profile::new();
    profile.mode(WorkflowMode::Mixed);
    let client = profile.client();
    let request = profile.input(&project_request(&client));
    let project = text(&profile.answer(&["projects", "create", "--input", &request])["id"]);
    let request = profile.input(&job_request(&client, Some(&project)));
    let member = text(&profile.answer(&["jobs", "create", "--input", &request])["id"]);

    profile.mode(WorkflowMode::Project);
    let request = profile.input(&job_request(&client, None));
    assert_eq!(
        profile.failure(&["jobs", "create", "--input", &request]),
        rule("MODE_REQUIRES_PROJECT")
    );
    assert_eq!(
        profile.failure(&[
            "jobs",
            "reassign",
            &member,
            "--expected-revision",
            "0",
            "--independent",
        ]),
        rule("MODE_FORBIDS_DETACH")
    );

    profile.mode(WorkflowMode::Independent);
    let request = profile.input(&project_request(&client));
    assert_eq!(
        profile.failure(&["projects", "create", "--input", &request]),
        rule("MODE_FORBIDS_PROJECT")
    );
    let request = profile.input(&job_request(&client, Some(&project)));
    assert_eq!(
        profile.failure(&["jobs", "create", "--input", &request]),
        rule("MODE_FORBIDS_PROJECT_JOB")
    );
}
