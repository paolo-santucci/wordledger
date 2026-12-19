//! The timer, time and knowledgebase commands of the real binary on a
//! synthetic profile (FR-65, FR-67, FR-69, FR-71). Recovering a timer,
//! applying time, resolving a conflict and attaching a file are the graphical
//! interface's alone, so no command here names them.

mod finance_profile;

use finance_profile::{Profile, refusal, revision, rows, text};
use serde_json::{Value, json};
use wl_backend_api::{FileAdmin, UserChosenPath};

const UNKNOWN: &str = "000000000000000000000000000000aa";

/// A job to time, made through the job command.
fn job(profile: &Profile) -> String {
    let client = profile.client(Some("EUR"));
    let request = profile.input(
        "timed-job",
        &json!({
            "client": client, "name": "Synthetic job", "currency": "EUR",
            "pricing": {"mode": "flat", "rate": {"manual": "10.00"}},
        }),
    );
    text(&profile.answer(&["jobs", "create", "--input", &request])["id"])
}

/// One stopped timer: the entry it left.
fn entry(profile: &Profile, job: &str) -> Value {
    let timer = profile.answer(&["timer", "start", "--job", job]);
    let (session, rev) = (text(&timer["session"]), revision(&timer));
    profile.answer(&["timer", "stop", &session, "--expected-revision", &rev])
}

#[test]
fn fr_other_02_cli_timer() {
    let profile = Profile::new();
    let job = job(&profile);

    assert!(profile.answer(&["timer", "get"]).is_null());
    let timer = profile.answer(&["timer", "start", "--job", &job]);
    assert_eq!(timer["state"], "running");
    assert_eq!(
        profile.answer(&["timer", "get"])["session"],
        timer["session"]
    );

    let again = profile.failure(&["timer", "start", "--job", &job]);
    assert_eq!(again, refusal(5, "TIMER_ACTIVE", None));

    let (session, rev) = (text(&timer["session"]), revision(&timer));
    let paused = profile.answer(&["timer", "pause", &session, "--expected-revision", &rev]);
    assert_eq!(paused["state"], "paused");
    let rev = revision(&paused);
    let resumed = profile.answer(&["timer", "resume", &session, "--expected-revision", &rev]);
    assert_eq!(resumed["state"], "running");
    let rev = revision(&resumed);
    let stopped = profile.answer(&["timer", "stop", &session, "--expected-revision", &rev]);
    assert_eq!(stopped["job"], json!(job));
    assert!(profile.answer(&["timer", "get"]).is_null());
}

#[test]
fn fr_other_02_cli_time_correction_is_planned_then_confirmed() {
    let profile = Profile::new();
    let job = job(&profile);
    let entry = entry(&profile, &job);
    let (id, rev) = (text(&entry["id"]), revision(&entry));
    let correct = [
        "time",
        "correct",
        &id,
        "--expected-revision",
        &rev,
        "--seconds",
        "120",
        "--reason",
        "Synthetic reason",
    ];

    let listed = profile.answer(&["time", "list", "--job", &job]);
    assert_eq!(rows(&listed)[0]["seconds"], entry["seconds"]);

    let plan = profile.answer(&[&correct[..], &["--dry-run"]].concat());
    assert!(plan["planned"]["token"].is_string(), "{plan}");
    let unchanged = profile.answer(&["time", "list", "--job", &job]);
    assert_eq!(rows(&unchanged)[0]["seconds"], entry["seconds"]);
    assert_eq!(rows(&unchanged)[0]["corrections"], 0);

    assert_eq!(
        profile.failure(&correct),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );
    // A token must follow the flag.
    assert_eq!(
        profile.failure(&[&correct[..], &["--confirm"]].concat()).0,
        2
    );

    let applied = profile.confirmed(&correct);
    assert_eq!(applied["seconds"], 120);
    let corrected = profile.answer(&["time", "list", "--job", &job, "--applied", "false"]);
    assert_eq!(rows(&corrected)[0]["seconds"], 120);
    assert_eq!(rows(&corrected)[0]["corrections"], 1);
}

#[test]
fn fr_other_02_cli_knowledgebase_delete_needs_its_plan() {
    let profile = Profile::new();
    // Articles are files under the owner's Business root.
    let root = tempfile::tempdir().unwrap();
    profile
        .gui
        .business_root_set(&UserChosenPath::new(root.path().to_path_buf()))
        .unwrap();
    let request = profile.input(
        "article",
        &json!({"title": "Synthetic article", "body": "# Synthetic\n\nSynthetic text."}),
    );
    let saved = profile.answer(&["kb", "save", "--input", &request]);
    let (id, rev) = (text(&saved["id"]), revision(&saved));

    assert_eq!(rows(&profile.answer(&["kb", "list"])).len(), 1);
    assert_eq!(
        profile.answer(&["kb", "get", &id])["title"],
        "Synthetic article"
    );

    let delete = ["kb", "delete", &id, "--expected-revision", &rev];
    assert_eq!(
        profile.failure(&delete),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );
    assert_eq!(rows(&profile.answer(&["kb", "list"])).len(), 1);

    profile.answer(&[&delete[..], &["--dry-run"]].concat());
    assert_eq!(rows(&profile.answer(&["kb", "list"])).len(), 1);

    let removed = profile.confirmed(&delete);
    assert_eq!(removed["removed"], 1);
    assert!(rows(&profile.answer(&["kb", "list"])).is_empty());
}

#[test]
fn fr_other_02_cli_the_owner_only_operations_have_no_command() {
    let profile = Profile::new();
    for command in [
        ["timer", "recover", UNKNOWN],
        ["time", "apply", UNKNOWN],
        ["kb", "resolve-conflict", UNKNOWN],
        ["kb", "attach", UNKNOWN],
    ] {
        assert_eq!(profile.failure(&command).0, 2, "{command:?}");
    }
}
