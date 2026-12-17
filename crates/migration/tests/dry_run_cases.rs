//! FR-MIG-02: dry-run behaviour on small hand-made sources.

use wl_backend_api::{
    BackendError, CancelToken, ErrorCode, MigrationSkipReason, RowProblem, SourceEncoding,
    SourceFile, TableDisposition,
};
use wl_migration::dry_run::dry_run;
use wl_migration::inventory::{detect_encoding, inventory};
use wl_migration::mapping::Mapping;

fn sheet(table: &str) -> Mapping {
    Mapping::from_json(&format!(r#"{{"version":1,"tables":[{table}]}}"#)).unwrap()
}

const CLIENTS: &str = r#"{"source":"clients","target":"client","key":["ID"],
  "columns":[{"source":"ID","target":"source_id","type":"text"},
             {"source":"NAME","target":"name","type":"text"}]}"#;

fn file(name: &str, bytes: &[u8]) -> SourceFile {
    SourceFile {
        name: name.to_owned(),
        bytes: bytes.to_vec(),
    }
}

fn problem(row: u64, column: &str, code: &str) -> RowProblem {
    RowProblem {
        row,
        column: column.to_owned(),
        code: ErrorCode(code.to_owned()),
    }
}

#[test]
fn fr_mig_02_dry_run_missing_and_duplicate_keys_are_reported_by_row_number() {
    let csv = b"ID,NAME\r\nC-1,a\r\nNULL,b\r\nC-1,c\r\n,d\r\nC-2,e\r\n";
    let run = dry_run(
        &[file("clients.csv", csv)],
        &sheet(CLIENTS),
        None,
        &CancelToken::default(),
    )
    .unwrap();
    assert_eq!(
        run.report.problems,
        [
            problem(2, "ID", "REQUIRED"),
            problem(3, "ID", "DUPLICATE"),
            problem(4, "ID", "REQUIRED"),
        ]
    );
    assert_eq!(run.report.tables[0].rows, 5);
    let shown = format!("{:?}", run.report);
    assert!(
        !shown.contains("C-1") && !shown.contains("C-2"),
        "no cell value in the report"
    );
}

#[test]
fn fr_mig_02_dry_run_cp1252_undefined_bytes_count_the_cells_to_review() {
    // 0x81 and 0x8d are undefined in CP1252; two in one cell, one in another.
    let csv = b"ID,NAME\r\nC-1,a\x81\x8db\r\nC-2,fine\r\nC-3,\x81\r\n";
    let run = dry_run(
        &[file("clients.csv", csv)],
        &sheet(CLIENTS),
        None,
        &CancelToken::default(),
    )
    .unwrap();
    assert_eq!(run.report.needs_review, 2);
    assert!(run.report.problems.is_empty());
}

#[test]
fn fr_mig_02_dry_run_edge_files_of_the_fixture_set() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/to3000/edge/"
    );
    let undefined = std::fs::read(format!("{dir}cp1252-undefined-bytes.csv")).unwrap();
    let no_bom = std::fs::read(format!("{dir}utf16le-no-bom.csv")).unwrap();
    assert_eq!(detect_encoding(&undefined), Ok(SourceEncoding::Cp1252));
    assert_eq!(
        detect_encoding(&no_bom),
        Err(BackendError::ImportEncodingUnsupported)
    );
    let mapping = sheet(
        r#"{"source":"cp1252-undefined-bytes","target":"client","key":["ID"],
        "columns":[{"source":"NAME","target":"name","type":"text"}]}"#,
    );
    let run = dry_run(
        &[file("cp1252-undefined-bytes.csv", &undefined)],
        &mapping,
        None,
        &CancelToken::default(),
    )
    .unwrap();
    assert_eq!(run.report.needs_review, 1);
    let refused = inventory(&[file("utf16le-no-bom.csv", &no_bom)], &mapping);
    assert_eq!(
        refused.unwrap_err(),
        BackendError::ImportEncodingUnsupported
    );
}

#[test]
fn fr_mig_02_dry_run_detects_the_encoding_from_the_bom() {
    assert_eq!(detect_encoding(b"\xef\xbb\xbfID"), Ok(SourceEncoding::Utf8));
    assert_eq!(
        detect_encoding(b"\xff\xfeI\0D\0"),
        Ok(SourceEncoding::Utf16Le)
    );
    assert_eq!(
        detect_encoding(b"\xfe\xff\0I\0D"),
        Err(BackendError::ImportEncodingUnsupported)
    );
    assert_eq!(detect_encoding(b"ID,NAME\r\n"), Ok(SourceEncoding::Cp1252));
}

#[test]
fn fr_mig_02_dry_run_semicolon_and_quoted_delimiters() {
    let csv = b"ID;NAME\r\n\"C;1\";\"a,b\"\r\nC-2;c\r\n";
    let run = dry_run(
        &[file("clients.csv", csv)],
        &sheet(CLIENTS),
        None,
        &CancelToken::default(),
    )
    .unwrap();
    assert_eq!(run.report.tables[0].rows, 2);
    assert!(run.report.problems.is_empty());
}

#[test]
fn fr_mig_02_dry_run_only_protected_looking_exclusions_have_a_reason_code() {
    let mapping = sheet(
        r#"{"source":"ftp_accounts","target":{"excluded":"credentials"}},
           {"source":"legacy_log","target":{"excluded":"not needed"}}"#,
    );
    let ftp = [file("ftp_accounts.csv", b"ID,PASSWORD\r\nF-1,x\r\n")];
    let run = dry_run(&ftp, &mapping, None, &CancelToken::default()).unwrap();
    assert_eq!(
        run.report.tables[0].disposition,
        TableDisposition::Excluded(MigrationSkipReason::FtpCredential)
    );
    // the contract has three reasons only; any other exclusion is refused, not relabelled
    let log = [file("legacy_log.csv", b"ID\r\nL-1\r\n")];
    let refused = dry_run(&log, &mapping, None, &CancelToken::default());
    assert_eq!(
        refused.unwrap_err(),
        BackendError::ImportMappingInvalid(wl_backend_api::MappingProblem::UnknownTarget)
    );
}

#[test]
fn fr_mig_02_dry_run_cancel_stops_with_the_cancelled_error() {
    let cancel = CancelToken::default();
    cancel.cancel();
    let refused = dry_run(
        &[file("clients.csv", b"ID,NAME\r\nC-1,a\r\n")],
        &sheet(CLIENTS),
        None,
        &cancel,
    );
    assert_eq!(refused.unwrap_err(), BackendError::Cancelled);
}

#[test]
fn fr_mig_02_dry_run_malformed_and_ragged_sources_are_refused() {
    let ragged = [file("clients.csv", b"ID,NAME\r\nC-1\r\n")];
    let refused = dry_run(&ragged, &sheet(CLIENTS), None, &CancelToken::default());
    assert_eq!(refused.unwrap_err(), BackendError::InvalidValue);
}
