//! The `export` and `import` commands of the real binary: bytes go to stdout
//! only, the CLI reads the file the user names, and a run is confirmed and
//! keyed (FR-72, FR-75, FR-76, FR-77).

mod finance_profile;

use finance_profile::{Profile, refusal, text};
use serde_json::{Value, json};
use wl_backend_api::{AccessMode, CrmBackend, NewClient};

const KEY: &str = "import-key-1";
const THREE_CLIENTS: &str = "name\r\nSynthetic Alpha\r\nSynthetic Beta\r\nSynthetic Gamma\r\n";
/// One byte over the limit of an import file: 256 MiB.
const OVER_THE_LIMIT: u64 = (256 << 20) + 1;

fn client_named(profile: &Profile, name: &str) {
    let request: NewClient =
        serde_json::from_value(json!({"kind": "client", "name": name})).unwrap();
    profile.gui.create_client(&request, None).unwrap();
}

fn file(profile: &Profile, name: &str, bytes: &[u8]) -> String {
    let path = profile.path.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_str().unwrap().to_owned()
}

fn mapping(profile: &Profile) -> String {
    let request = json!({
        "mapping": [{"column": "name", "target": "name"}],
        "numbers": {"decimal": "."},
        "dates": "ymd",
    });
    profile.input("mapping", &request)
}

fn import(verb: &'static str, input: &str, mapping: &str) -> Vec<String> {
    let arguments = [
        "import",
        verb,
        "--scenario",
        "clients",
        "--input",
        input,
        "--mapping",
        mapping,
    ];
    arguments
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect()
}

fn with(arguments: &[String], extra: &[&str]) -> Vec<String> {
    let mut all = arguments.to_vec();
    all.extend(extra.iter().map(|argument| (*argument).to_owned()));
    all
}

fn args(arguments: &[String]) -> Vec<&str> {
    arguments.iter().map(String::as_str).collect()
}

#[test]
fn fr_other_04_cli_export() {
    let profile = Profile::new();
    client_named(&profile, "=x");

    let output = profile.run(&["export", "clients", "--format", "csv"]);

    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let bytes = output.stdout;
    assert!(
        bytes.starts_with(b"\xEF\xBB\xBF"),
        "the UTF-8 byte order mark"
    );
    let csv = String::from_utf8(bytes[3..].to_vec()).unwrap();
    assert!(csv.ends_with("\r\n"), "{csv:?}");
    assert!(
        !csv.replace("\r\n", "").contains('\n'),
        "CRLF rows only: {csv:?}"
    );
    assert!(csv.contains("'=x"), "the formula is prefixed: {csv:?}");
    for (at, _) in csv.match_indices("=x") {
        assert_eq!(&csv[at - 1..at], "'", "{csv:?}");
    }

    let json = profile.run(&["export", "clients", "--format", "json"]);
    assert!(json.status.success(), "{json:?}");
    let rows: Value = serde_json::from_slice(&json.stdout).unwrap();
    // JSON is typed data, not a spreadsheet cell: the value is kept as it is.
    assert_eq!(rows[0]["name"], "=x", "{rows}");

    let xlsx = profile.run(&["export", "clients", "--format", "xlsx"]);
    assert!(xlsx.status.success(), "{xlsx:?}");
    assert!(xlsx.stdout.starts_with(b"PK"), "a ZIP container");
}

#[test]
fn fr_other_04_cli_export_takes_no_path_and_obeys_the_policy() {
    let profile = Profile::new();

    let output = profile.failure(&["export", "clients", "--format", "csv", "--output", "x.csv"]);
    assert_eq!(output, refusal(2, "INVALID_REQUEST", None));
    let table = profile.failure(&["export", "clients", "--format", "table"]);
    assert_eq!(table, refusal(2, "INVALID_REQUEST", None));
    let module = profile.failure(&["export", "payments", "--format", "csv"]);
    assert_eq!(module, refusal(2, "INVALID_REQUEST", None));

    profile.access(AccessMode::Disabled);
    let refused = profile.failure(&["export", "clients", "--format", "csv"]);
    assert_eq!(refused, refusal(3, "ACCESS_DENIED", None));
}

#[test]
fn fr_other_04_cli_export_reads_a_query_file() {
    let profile = Profile::new();
    client_named(&profile, "Synthetic Alpha");
    client_named(&profile, "Synthetic Beta");
    let query = profile.input("query", &json!({"search": "Alpha"}));

    let output = profile.run(&["export", "clients", "--format", "csv", "--input", &query]);

    assert!(output.status.success(), "{output:?}");
    let csv = String::from_utf8(output.stdout).unwrap();
    assert!(
        csv.contains("Synthetic Alpha") && !csv.contains("Synthetic Beta"),
        "{csv:?}"
    );
    let named = profile.input("module", &json!({"module": "jobs"}));
    let refused = profile.failure(&["export", "clients", "--format", "csv", "--input", &named]);
    assert_eq!(refused, refusal(2, "INVALID_REQUEST", None));
}

#[test]
fn fr_other_04_cli_import() {
    let profile = Profile::new();
    let data = file(&profile, "clients.csv", THREE_CLIENTS.as_bytes());
    let map = mapping(&profile);
    let run = import("run", &data, &map);

    let dry = profile.answer(&args(&import("dry-run", &data, &map)));
    assert_eq!(
        (dry["rows"].as_u64(), dry["valid"].as_u64()),
        (Some(3), Some(3))
    );
    assert_eq!(dry["created"], 0);

    let unconfirmed = profile.failure(&args(&run));
    assert_eq!(unconfirmed.0, 9, "{unconfirmed:?}");
    let keyless = profile.failure(&args(&with(&run, &["--confirm"])));
    assert_eq!(
        keyless,
        refusal(2, "INVALID_REQUEST", Some("IDEMPOTENCY_KEY"))
    );
    let nothing = profile.answer(&["export", "clients", "--format", "json"]);
    assert_eq!(
        nothing.as_array().map(Vec::len),
        Some(0),
        "nothing was written"
    );

    let confirmed = with(&run, &["--confirm", "--idempotency-key", KEY]);
    let first = profile.answer(&args(&confirmed));
    assert_eq!(first["created"], 3, "{first}");
    let again = profile.answer(&args(&confirmed));
    // The report keeps the total of the run; the retry found every row done and
    // wrote none again.
    assert_eq!(
        (&again["created"], &again["skipped_done"], &again["run"]),
        (&json!(3), &json!(3), &first["run"])
    );
    let stored = profile.answer(&["export", "clients", "--format", "json"]);
    assert_eq!(stored.as_array().map(Vec::len), Some(3), "{stored}");

    let id = text(&first["run"]);
    let got = profile.answer(&["import", "get", &id]);
    assert_eq!(got["rows"], 3);
}

#[test]
fn fr_other_04_cli_import_refuses_a_file_over_256_mib_before_sending_it() {
    let profile = Profile::new();
    let data = profile.path.join("huge.csv");
    std::fs::File::create(&data)
        .and_then(|file| file.set_len(OVER_THE_LIMIT))
        .unwrap();
    let map = mapping(&profile);
    let confirmed = with(
        &import("run", data.to_str().unwrap(), &map),
        &["--confirm", "--idempotency-key", KEY],
    );

    let refused = profile.failure(&args(&confirmed));

    assert_eq!(refused, refusal(5, "IMPORT_TOO_LARGE", None));
}
