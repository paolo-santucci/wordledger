//! FR-MIG-02: inventory and dry run over the synthetic TO3000 set.
//!
//! Every expected number below is hand-written from the fixture manifest and
//! oracle (tests/fixtures/to3000/manifest.json and expected.json); none is
//! computed by the code under test.

use std::fs;
use std::path::PathBuf;

use wl_backend_api::{
    BackendError, CancelToken, Inventory, MappingProblem, MappingReport, MigrationSkipReason,
    SourceEncoding, SourceFile, SourceFileInfo, TableDisposition, TableMapping,
};
use wl_migration::dry_run::dry_run;
use wl_migration::inventory::{inventory, verify_unchanged};
use wl_migration::mapping::Mapping;

/// The sheet for the synthetic set: one entry per file, named after the file.
const SHEET: &str = r#"{"version":1,"tables":[
 {"source":"CCLIENT","target":"client","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"NAME","target":"name","type":"text"},
   {"source":"VAT_NO","target":"vat_number","type":"text"},
   {"source":"CREATED","target":"created_on","type":"date"}]},
 {"source":"CCONTACT","target":"contact","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"CLIENT_ID","target":"client_source_id","type":"text"}]},
 {"source":"CJOB","target":"job","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"STATUS","target":"status","type":"code"}]},
 {"source":"CQUOTE","target":"quote","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"TOTAL","target":"total","type":"money"}]},
 {"source":"CINVOICE","target":"invoice","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"TOTAL_B","target":"total_base","type":"money"}]},
 {"source":"CPAYMENT","target":"payment","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"GROSS","target":"gross","type":"money"}]},
 {"source":"CFINLINKS","target":"payment_link","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"AMOUNT","target":"amount","type":"money"}]},
 {"source":"CPRICELIST","target":"price_list","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"}]},
 {"source":"CPRICEITEM","target":"price_list","key":["ID"],"columns":[
   {"source":"ID","target":"source_id","type":"text"},
   {"source":"PRICE","target":"price","type":"decimal"}]},
 {"source":"CCUSTOMFIELD","target":"opaque","key":["ID"]},
 {"source":"CSAVEDFILTER","target":"opaque","key":["ID"]},
 {"source":"CKNOWLEDGE","target":"opaque","key":["ID"]},
 {"source":"CMAILACCOUNT","target":{"excluded":"mail credentials are never imported"}},
 {"source":"CACCESSPOLICY","target":{"excluded":"access policy is never imported"}}
]}"#;

/// name, sha256, bytes, encoding, data rows (manifest.json, copied by hand).
const EXPECTED_FILES: [(&str, &str, u64, SourceEncoding, u64); 14] = [
    (
        "CACCESSPOLICY.csv",
        "a614d87bbed4a67038bb70f7dd640c64df0dd10554c93ddc64e9b847aaf3f88d",
        115,
        SourceEncoding::Utf8,
        2,
    ),
    (
        "CCLIENT.csv",
        "7ebb10fde8369525e8233070defc62c69849d1ae71306cb48ecc1b5750d6df64",
        4364,
        SourceEncoding::Cp1252,
        40,
    ),
    (
        "CCONTACT.csv",
        "e510b56b1277606275e6b7936f3b72b4727b098857a2bde2f1340ccf91cdcb6f",
        7580,
        SourceEncoding::Utf16Le,
        50,
    ),
    (
        "CCUSTOMFIELD.csv",
        "325eda765aac6464918c5594d0c8cd8d8e3c3659dce6d90cc5ac718c34432b96",
        1554,
        SourceEncoding::Utf16Le,
        15,
    ),
    (
        "CFINLINKS.csv",
        "9355f46da6b33b85077a295feea934bb25693c304f7858c0fc58ea589954338f",
        942,
        SourceEncoding::Utf8,
        24,
    ),
    (
        "CINVOICE.csv",
        "76af6f0b9eba2540cb8910715bf352b308407567590a870810120ca373d8a480",
        4136,
        SourceEncoding::Cp1252,
        60,
    ),
    (
        "CJOB.csv",
        "cab697994f6cd35e42e73403019551cad52d0b3d4ae914393ed1f1366fd0457f",
        10919,
        SourceEncoding::Cp1252,
        120,
    ),
    (
        "CKNOWLEDGE.csv",
        "affe3ffb0054f66a43c9190cf6b85671d1c8514ecd44fa4b45bdfe06bd62f8d0",
        559,
        SourceEncoding::Cp1252,
        8,
    ),
    (
        "CMAILACCOUNT.csv",
        "8b8c34f4637088276c6896d94a7cf3a9703616d40b232a5f872e0f847ebad5df",
        253,
        SourceEncoding::Cp1252,
        3,
    ),
    (
        "CPAYMENT.csv",
        "62185e901b237cb705332050b443e80f68967153f06dd85cce442f815944cf56",
        2478,
        SourceEncoding::Utf16Le,
        22,
    ),
    (
        "CPRICEITEM.csv",
        "a52872c3e04d3e08374a60433dd931a69901a4b6b66bad5cac84c23a1a46d0da",
        1230,
        SourceEncoding::Cp1252,
        20,
    ),
    (
        "CPRICELIST.csv",
        "396e84c83a0353d567b5b685741035e9f79e6976bae2eda6083662f04941df9e",
        261,
        SourceEncoding::Utf8,
        5,
    ),
    (
        "CQUOTE.csv",
        "50cceb709803cdbeb7c9ed2edfcdc70480d5c937a1c18f796c7481dc64ef923d",
        1391,
        SourceEncoding::Utf8,
        30,
    ),
    (
        "CSAVEDFILTER.csv",
        "358daa888f16491f3f57908e7cefda318a42f907271e6b6e4de8fad28ba1e6cd",
        398,
        SourceEncoding::Utf8,
        6,
    ),
];

fn fixture_dir(sub: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/to3000")
        .join(sub)
}

fn load(sub: &str) -> Vec<SourceFile> {
    let mut files: Vec<SourceFile> = fs::read_dir(fixture_dir(sub))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| SourceFile {
            name: path.file_name().unwrap().to_str().unwrap().to_owned(),
            bytes: fs::read(&path).unwrap(),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn expected_inventory() -> Inventory {
    Inventory {
        files: EXPECTED_FILES
            .iter()
            .map(|(name, sha256, len, encoding, rows)| SourceFileInfo {
                name: (*name).to_owned(),
                sha256: (*sha256).to_owned(),
                len: *len,
                encoding: *encoding,
                rows: *rows,
            })
            .collect(),
        unknown_files: Vec::new(),
    }
}

fn line(source: &str, disposition: TableDisposition, rows: u64) -> TableMapping {
    TableMapping {
        source: source.to_owned(),
        disposition,
        rows,
    }
}

/// 9 mapped tables, 3 opaque, 2 excluded (expected.json "inventory").
fn expected_report() -> MappingReport {
    use TableDisposition::{Excluded, Mapped, PreservedOpaque};
    MappingReport {
        tables: vec![
            line(
                "CACCESSPOLICY",
                Excluded(MigrationSkipReason::AccessPolicy),
                2,
            ),
            line("CCLIENT", Mapped, 40),
            line("CCONTACT", Mapped, 50),
            line("CCUSTOMFIELD", PreservedOpaque, 15),
            line("CFINLINKS", Mapped, 24),
            line("CINVOICE", Mapped, 60),
            line("CJOB", Mapped, 120),
            line("CKNOWLEDGE", PreservedOpaque, 8),
            line(
                "CMAILACCOUNT",
                Excluded(MigrationSkipReason::MailCredential),
                3,
            ),
            line("CPAYMENT", Mapped, 22),
            line("CPRICEITEM", Mapped, 20),
            line("CPRICELIST", Mapped, 5),
            line("CQUOTE", Mapped, 30),
            line("CSAVEDFILTER", PreservedOpaque, 6),
        ],
        problems: Vec::new(),
        needs_review: 0,
    }
}

#[test]
fn fr_mig_02_dry_run_inventory_lists_14_files_with_hand_listed_facts() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let found = inventory(&load("source"), &mapping).unwrap();
    assert_eq!(found.files.len(), 14);
    assert_eq!(found, expected_inventory());
}

#[test]
fn fr_mig_02_dry_run_report_equals_the_hand_written_report() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let files = load("source");
    let recorded = inventory(&files, &mapping).unwrap();
    let run = dry_run(&files, &mapping, Some(&recorded), &CancelToken::default()).unwrap();
    assert_eq!(run.report, expected_report());
    assert_eq!(run.inventory, expected_inventory());
}

#[test]
fn fr_mig_02_dry_run_leaves_source_bytes_unchanged() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let files = load("source");
    let before = files.clone();
    dry_run(&files, &mapping, None, &CancelToken::default()).unwrap();
    assert_eq!(files, before);
    // the committed files on disk are the ones whose hashes the oracle lists
    let again = inventory(&load("source"), &mapping).unwrap();
    assert_eq!(again, expected_inventory());
}

#[test]
fn fr_mig_02_dry_run_source_changed_between_inventory_and_dry_run() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let mut files = load("source");
    let recorded = inventory(&files, &mapping).unwrap();
    let client = files.iter_mut().find(|f| f.name == "CCLIENT.csv").unwrap();
    client.bytes[200] ^= 0x01;
    let refused = dry_run(&files, &mapping, Some(&recorded), &CancelToken::default());
    assert_eq!(refused.unwrap_err(), BackendError::MigrationSourceChanged);
    assert_eq!(
        verify_unchanged(&recorded, &files).unwrap_err().code(),
        "MIGRATION_SOURCE_CHANGED"
    );
}

#[test]
fn fr_mig_02_dry_run_a_missing_or_added_file_is_a_changed_source() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let mut files = load("source");
    let recorded = inventory(&files, &mapping).unwrap();
    let removed = files.pop().unwrap();
    assert_eq!(
        verify_unchanged(&recorded, &files).unwrap_err(),
        BackendError::MigrationSourceChanged
    );
    files.push(removed);
    files.push(SourceFile {
        name: "EXTRA.csv".to_owned(),
        bytes: b"ID\r\n".to_vec(),
    });
    assert_eq!(
        verify_unchanged(&recorded, &files).unwrap_err(),
        BackendError::MigrationSourceChanged
    );
}

#[test]
fn fr_mig_02_dry_run_files_the_sheet_does_not_know_are_listed_by_name() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let mut files = load("source");
    files.push(SourceFile {
        name: "NOTES.txt".to_owned(),
        bytes: b"hello\n".to_vec(),
    });
    files.push(SourceFile {
        name: "CNEW.csv".to_owned(),
        bytes: b"ID\r\nX-1\r\n".to_vec(),
    });
    let found = inventory(&files, &mapping).unwrap();
    assert_eq!(found.files.len(), 16);
    assert_eq!(found.unknown_files, ["CNEW.csv", "NOTES.txt"]);
    let run = dry_run(&files, &mapping, None, &CancelToken::default()).unwrap();
    assert_eq!(
        run.report,
        expected_report(),
        "unknown files are not in the report"
    );
}

#[test]
fn fr_mig_02_dry_run_sheet_column_missing_in_the_header_is_a_mapping_error() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let mut files = load("source");
    let client = files.iter_mut().find(|f| f.name == "CCLIENT.csv").unwrap();
    client.bytes = b"ID,OTHER\r\n".to_vec();
    let refused = dry_run(&files, &mapping, None, &CancelToken::default());
    assert_eq!(
        refused.unwrap_err(),
        BackendError::ImportMappingInvalid(MappingProblem::UnknownColumn)
    );
}

#[test]
fn fr_mig_02_dry_run_output_holds_no_cell_value() {
    let mapping = Mapping::from_json(SHEET).unwrap();
    let files = load("source");
    let run = dry_run(&files, &mapping, None, &CancelToken::default()).unwrap();
    let shown = format!("{:?}{:?}", run.report, run.inventory);
    let json = serde_json::to_string(&run.report).unwrap();
    for value in [
        "SYN-0000-0001",
        "NOT-A-SECRET",
        "Alderi",
        "synthetic-user-1",
        "example.invalid",
    ] {
        assert!(!shown.contains(value) && !json.contains(value), "{value}");
    }
    for file in &files {
        assert!(!format!("{file:?}").contains("NOT-A-SECRET"));
    }
}
