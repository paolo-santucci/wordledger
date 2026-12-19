//! The `migration` command of the real binary: the CLI reads the files the
//! user names and sends their bytes; staging is confirmed and keyed; signoff,
//! activation and abandon have no command (FR-90, FR-91, FR-93).

mod finance_profile;

use finance_profile::{Profile, refusal, text};
use serde_json::json;

const KEY: &str = "migration-key-1";
const SOURCES: [&str; 2] = ["CCLIENT.csv", "CKNOWLEDGE.csv"];

/// The sheet the engine reads from the profile: both tables are kept as they
/// are, keyed by their first column.
fn install_sheet(profile: &Profile) {
    let sheet = json!({"version": 1, "tables": [
        {"source": "CCLIENT", "target": "opaque", "key": ["ID"]},
        {"source": "CKNOWLEDGE", "target": "opaque", "key": [first_column("CKNOWLEDGE.csv")]},
    ]});
    let path = profile.path.join("migration/to3000.v1.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, sheet.to_string()).unwrap();
}

fn source_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/to3000/source")
}

fn first_column(name: &str) -> String {
    let bytes = std::fs::read(source_dir().join(name)).unwrap();
    let head = String::from_utf8_lossy(&bytes);
    head.trim_start_matches('\u{feff}')
        .split([';', ',', '\r', '\n'])
        .next()
        .unwrap()
        .to_owned()
}

/// Copies the synthetic files into the profile folder and returns their paths.
fn sources(profile: &Profile) -> Vec<String> {
    SOURCES
        .iter()
        .map(|name| {
            let path = profile.path.join(name);
            std::fs::copy(source_dir().join(name), &path).unwrap();
            path.to_str().unwrap().to_owned()
        })
        .collect()
}

fn command(verb: &str, inputs: &[String], extra: &[&str]) -> Vec<String> {
    let mut all = vec!["migration".to_owned(), verb.to_owned()];
    for input in inputs {
        all.push("--input".to_owned());
        all.push(input.clone());
    }
    all.extend(extra.iter().map(|argument| (*argument).to_owned()));
    all
}

fn args(arguments: &[String]) -> Vec<&str> {
    arguments.iter().map(String::as_str).collect()
}

fn ready() -> (Profile, Vec<String>) {
    let profile = Profile::new();
    install_sheet(&profile);
    let inputs = sources(&profile);
    (profile, inputs)
}

#[test]
fn fr_mig_02_cli_stage() {
    let (profile, inputs) = ready();

    // Without a confirmation nothing is read, staged or answered.
    let unconfirmed = command("stage", &inputs, &["--idempotency-key", KEY]);
    assert_eq!(
        profile.failure(&args(&unconfirmed)),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );
    assert!(!profile.path.join("imports").exists());

    // A key is required.
    let keyless = command("stage", &inputs, &["--dry-run"]);
    assert_eq!(
        profile.failure(&args(&keyless)),
        refusal(2, "INVALID_REQUEST", None)
    );

    // The plan shown is the report; its digest confirms it.
    let shown = profile.answer(&args(&command(
        "stage",
        &inputs,
        &["--idempotency-key", KEY, "--dry-run"],
    )));
    let token = text(&shown["report_sha256"]);
    assert!(
        !profile.path.join("imports").exists(),
        "a dry run writes nothing"
    );

    let confirm = command(
        "stage",
        &inputs,
        &["--idempotency-key", KEY, "--confirm", &token],
    );
    let staged = profile.answer(&args(&confirm));
    assert_eq!(staged["report_sha256"], shown["report_sha256"]);
    let counts = staged["counts"].as_array().unwrap();
    assert!(!counts.is_empty(), "{staged}");
    assert!(
        counts.iter().all(|line| line["source"] == line["staged"]),
        "{staged}"
    );
    assert!(
        staged["discrepancies"].as_array().unwrap().is_empty(),
        "{staged}"
    );

    // The same key gives the same run.
    let again = profile.answer(&args(&confirm));
    assert_eq!(again["run"], staged["run"]);

    // The report of the run is readable by its id.
    let run = text(&staged["run"]);
    let report = profile.answer(&["migration", "report", &run]);
    assert_eq!(report, staged);
}

#[test]
fn fr_mig_02_cli_inventory_and_dry_run_send_bytes() {
    let (profile, inputs) = ready();

    let inventory = profile.answer(&args(&command("inventory", &inputs, &[])));
    let files = inventory["files"].as_array().unwrap();
    let names: Vec<&str> = files.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, SOURCES);
    assert!(
        files
            .iter()
            .all(|f| f["sha256"].as_str().unwrap().len() == 64),
        "{inventory}"
    );
    assert!(
        inventory.to_string().find(&inputs[0]).is_none(),
        "no path in the answer"
    );

    let report = profile.answer(&args(&command("dry-run", &inputs, &[])));
    assert!(report["tables"].is_array(), "{report}");
    assert!(!profile.path.join("imports").exists());
}

#[test]
fn fr_mig_02_cli_refuses_what_is_not_a_readable_file() {
    let (profile, _) = ready();
    let missing = profile.path.join("absent.csv").to_str().unwrap().to_owned();
    let folder = profile.path.to_str().unwrap().to_owned();
    for input in [missing, folder] {
        let arguments = command("inventory", &[input], &[]);
        assert_eq!(
            profile.failure(&args(&arguments)),
            refusal(2, "INVALID_REQUEST", None)
        );
    }
    let none = profile.failure(&["migration", "inventory"]);
    assert_eq!(none, refusal(2, "INVALID_REQUEST", None));
}

#[test]
fn fr_mig_02_cli_has_no_signoff_activation_or_abandon() {
    let profile = Profile::new();
    let id = "000000000000000000000000000000aa";
    for verb in ["signoff", "activate", "abandon"] {
        let output = profile.failure(&["migration", verb, id]);
        assert_eq!(output, refusal(2, "INVALID_REQUEST", None), "{verb}");
    }
}
