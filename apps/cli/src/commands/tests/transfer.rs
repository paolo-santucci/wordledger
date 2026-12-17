//! `export` and `import` against the mock: what is sent, what is refused
//! before anything is sent, and the terminal rule (FR-72, FR-76, FR-77).

use super::*;
use wl_backend_api::{ExportedFile, MAX_IMPORT_BYTES};

const FILE_BYTES: &[u8] = b"\xEF\xBB\xBFname\r\n";

fn exported() -> ExportedFile {
    ExportedFile {
        file_name: "clients.csv".to_owned(),
        media_type: "text/csv".to_owned(),
        sha256: "0".repeat(64),
        bytes: FILE_BYTES.to_vec(),
        complete: true,
        omitted: Vec::new(),
    }
}

fn export_bytes(
    mock: &MockBackend,
    arguments: &[&str],
    terminal: bool,
) -> Result<Vec<u8>, Failure> {
    let answer = parse_and_run(mock, arguments)?;
    answer.render(None, terminal).map(|printed| printed.stdout)
}

#[test]
fn fr_other_04_cli_export_writes_the_bytes_to_a_pipe() {
    let mock = MockBackend::new();
    mock.queue("export_records", Ok(exported()));

    let bytes = export_bytes(&mock, &["export", "clients", "--format", "csv"], false).unwrap();

    assert_eq!(bytes, FILE_BYTES);
    let call = &mock.calls()[0];
    assert_eq!(call.method, "export_records");
    assert!(
        call.arguments.contains("Csv") && call.arguments.contains("Clients"),
        "{}",
        call.arguments
    );
}

#[test]
fn fr_other_04_cli_export_to_a_terminal_exits_2_before_exporting() {
    let mock = MockBackend::new();
    mock.queue("export_records", Ok(exported()));

    let failure =
        export_bytes(&mock, &["export", "clients", "--format", "xlsx"], true).unwrap_err();

    assert_eq!(failure.status(), 2);
    assert!(
        failure.line().contains("STDOUT_IS_TERMINAL"),
        "{}",
        failure.line()
    );
    assert!(mock.calls().is_empty());
}

#[test]
fn fr_other_04_cli_export_takes_a_closed_set_of_modules_and_formats() {
    let mock = MockBackend::new();
    for arguments in [
        &["export", "clients"][..],
        &["export", "payments", "--format", "csv"],
        &["export", "clients", "--format", "table"],
        &[
            "export", "clients", "--format", "csv", "--output", "out.csv",
        ],
        &["--format", "csv", "export", "clients"],
    ] {
        let failure = parse_and_run(&mock, arguments).unwrap_err();
        assert_eq!(failure.status(), 2, "{arguments:?}");
    }
    assert!(mock.calls().is_empty());
}

#[test]
fn fr_other_04_cli_export_query_names_no_module_and_no_unknown_field() {
    let mock = MockBackend::new();
    for text in [r#"{"module":"clients"}"#, r#"{"unknown":1}"#, "[]"] {
        let file = input_file(text);
        let path = file.path().to_str().unwrap();
        let arguments = ["export", "clients", "--format", "csv", "--input", path];
        let failure = parse_and_run(&mock, &arguments).unwrap_err();
        assert_eq!(failure.status(), 2, "{text}");
    }
    assert!(mock.calls().is_empty());
}

fn import_arguments<'a>(verb: &'a str, input: &'a str, mapping: &'a str) -> Vec<&'a str> {
    [
        "import",
        verb,
        "--scenario",
        "clients",
        "--input",
        input,
        "--mapping",
        mapping,
        "--file-format",
        "csv",
    ]
    .to_vec()
}

const MAPPING: &str =
    r#"{"mapping":[{"column":"name","target":"name"}],"numbers":{"decimal":"."},"dates":"ymd"}"#;

#[test]
fn fr_other_04_cli_import_sends_the_bytes_of_the_file_and_no_path() {
    let (data, mapping) = (input_file("name\nSynthetic\n"), input_file(MAPPING));
    let (data, mapping) = (
        data.path().to_str().unwrap(),
        mapping.path().to_str().unwrap(),
    );
    let mock = MockBackend::new();

    let failure = parse_and_run(&mock, &import_arguments("dry-run", data, mapping))
        .and_then(|answer| text(&answer, Format::Json))
        .unwrap_err();

    // Nothing is queued: the call is still recorded, as the backend saw it.
    assert_eq!(failure.status(), 10);
    let call = &mock.calls()[0];
    assert_eq!(call.method, "import_dry_run");
    assert!(
        call.arguments.contains("Inline(15 bytes)"),
        "{}",
        call.arguments
    );
    assert!(!call.arguments.contains(data), "{}", call.arguments);
}

#[test]
fn fr_other_04_cli_import_run_needs_confirm_and_a_key_before_anything_is_read() {
    let mock = MockBackend::new();
    let unreadable = [
        "import",
        "run",
        "--scenario",
        "clients",
        "--input",
        "/absent/a",
        "--mapping",
        "/absent/m",
    ];

    let unconfirmed = parse_and_run(&mock, &unreadable).unwrap_err();
    assert_eq!(unconfirmed.status(), 9);

    let (data, mapping) = (input_file("name\nSynthetic\n"), input_file(MAPPING));
    let (data, mapping) = (
        data.path().to_str().unwrap(),
        mapping.path().to_str().unwrap(),
    );
    let keyless = [&import_arguments("run", data, mapping)[..], &["--confirm"]].concat();
    let failure = parse_and_run(&mock, &keyless).unwrap_err();
    assert_eq!(failure.status(), 2);
}

#[test]
fn fr_other_04_cli_import_refuses_what_is_not_a_mapping_or_a_format() {
    let data = input_file("name\nSynthetic\n");
    let data = data.path().to_str().unwrap();
    let mock = MockBackend::new();
    for text in [
        r#"{"mapping":[],"numbers":{"decimal":"."},"dates":"ymd","scenario":"jobs"}"#,
        r#"{"mapping":[],"numbers":{"decimal":"."},"dates":"ymd","source":{"inline":[1]}}"#,
        "[]",
    ] {
        let mapping = input_file(text);
        let arguments = import_arguments("dry-run", data, mapping.path().to_str().unwrap());
        let failure = parse_and_run(&mock, &arguments).unwrap_err();
        assert_eq!(failure.status(), 2, "{text}");
    }
    // The name of a temporary file has no extension to say the format.
    let mapping = input_file(MAPPING);
    let mapping = mapping.path().to_str().unwrap();
    let nameless = [
        "import",
        "dry-run",
        "--scenario",
        "clients",
        "--input",
        data,
        "--mapping",
        mapping,
    ];
    assert_eq!(parse_and_run(&mock, &nameless).unwrap_err().status(), 2);
}

#[test]
fn fr_other_04_cli_import_of_a_file_over_256_mib_is_refused_before_a_send() {
    let mapping = input_file(MAPPING);
    let big = tempfile::Builder::new().suffix(".csv").tempfile().unwrap();
    big.as_file().set_len(MAX_IMPORT_BYTES as u64 + 1).unwrap();
    let mock = MockBackend::new();

    let arguments = import_arguments(
        "dry-run",
        big.path().to_str().unwrap(),
        mapping.path().to_str().unwrap(),
    );
    let failure = parse_and_run(&mock, &arguments).unwrap_err();

    assert_eq!(
        failure,
        Failure::Backend(wl_backend_api::BackendError::ImportTooLarge)
    );
    assert!(mock.calls().is_empty());
}
