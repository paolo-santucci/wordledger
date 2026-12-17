//! FR-MIG-01: the owner-replaceable mapping sheet is validated, never trusted.

use wl_backend_api::{BackendError, MappingProblem};
use wl_migration::decode::{DecodeOptions, decode_table};
use wl_migration::mapping::{Disposition, Mapping, MappingError};

fn sheet(tables: &str) -> String {
    format!(r#"{{"version":1,"tables":[{tables}]}}"#)
}

const CLIENTS: &str = r#"{"source":"clients","target":"client","key":["id"],
  "columns":[{"source":"id","target":"source_id","type":"text"},
             {"source":"name","target":"name","type":"text","null_marker":"NULL"}]}"#;

#[test]
fn fr_mig_01_mapping_bundled_sheet_loads() {
    let mapping = Mapping::bundled().unwrap();
    assert_eq!(mapping.version, 1);
    assert!(
        mapping
            .tables
            .iter()
            .any(|t| t.target == Disposition::Opaque)
    );
    let excluded = mapping.excluded();
    assert!(excluded.iter().any(|(_, reason)| !reason.is_empty()));
}

#[test]
fn fr_mig_01_mapping_target_mapped_twice_is_listed() {
    let json = sheet(
        r#"{"source":"clients","target":"client","key":["id"],
        "columns":[{"source":"id","target":"source_id","type":"text"},
                   {"source":"name","target":"source_id","type":"text"}]}"#,
    );
    let error = Mapping::from_json(&json).unwrap_err();
    assert_eq!(
        error,
        MappingError::DuplicateTarget {
            table: "clients".to_owned(),
            targets: vec!["source_id".to_owned()],
        }
    );
    assert_eq!(
        error.backend_error(),
        BackendError::ImportMappingInvalid(MappingProblem::DuplicateTarget)
    );
    assert_eq!(error.backend_error().code(), "IMPORT_MAPPING_INVALID");
}

#[test]
fn fr_mig_01_mapping_unknown_source_column_is_invalid() {
    let mapping = Mapping::from_json(&sheet(CLIENTS)).unwrap();
    let table = decode_table(b"id,other\r\nC-1,x\r\n", &DecodeOptions::default()).unwrap();
    let error = mapping.check_source("clients", &table).unwrap_err();
    assert_eq!(
        error,
        MappingError::UnknownColumn {
            table: "clients".to_owned(),
            column: "name".to_owned(),
        }
    );
    assert_eq!(
        error.backend_error(),
        BackendError::ImportMappingInvalid(MappingProblem::UnknownColumn)
    );
    let good = decode_table(b"id,name\r\nC-0042,x\r\n", &DecodeOptions::default()).unwrap();
    assert!(mapping.check_source("clients", &good).is_ok());
}

#[test]
fn fr_mig_01_mapping_excluded_table_is_reported() {
    let json = sheet(&format!(
        r#"{CLIENTS},{{"source":"mail_accounts","target":{{"excluded":"credentials"}}}}"#
    ));
    let mapping = Mapping::from_json(&json).unwrap();
    assert_eq!(mapping.excluded(), vec![("mail_accounts", "credentials")]);
}

#[test]
fn fr_mig_01_mapping_credential_and_policy_tables_must_be_excluded() {
    for name in [
        "mail_accounts",
        "FtpAccounts",
        "access_policy",
        "user_passwords",
    ] {
        let json = sheet(&format!(
            r#"{{"source":"{name}","target":"opaque","key":["id"]}}"#
        ));
        assert!(
            matches!(
                Mapping::from_json(&json),
                Err(MappingError::ProtectedTable { .. })
            ),
            "{name}"
        );
    }
    // an innocent name containing the letters is not caught
    let json = sheet(r#"{"source":"shiftplan","target":"opaque","key":["id"]}"#);
    assert!(Mapping::from_json(&json).is_ok());
}

#[test]
fn fr_mig_01_mapping_rejects_malformed_sheets() {
    assert!(matches!(
        Mapping::from_json(r#"{"version":2,"tables":[]}"#),
        Err(MappingError::UnsupportedVersion(2))
    ));
    assert!(matches!(Mapping::from_json("{"), Err(MappingError::Syntax)));
    let unknown_target = sheet(r#"{"source":"x","target":"spaceship","key":["id"]}"#);
    assert!(matches!(
        Mapping::from_json(&unknown_target),
        Err(MappingError::UnknownTarget { .. })
    ));
    let no_key = sheet(r#"{"source":"x","target":"opaque"}"#);
    assert!(matches!(
        Mapping::from_json(&no_key),
        Err(MappingError::MissingKey { .. })
    ));
    let twice = sheet(&format!("{CLIENTS},{CLIENTS}"));
    assert!(matches!(
        Mapping::from_json(&twice),
        Err(MappingError::DuplicateTable { .. })
    ));
    let extra = r#"{"version":1,"tables":[],"surprise":1}"#;
    assert!(matches!(
        Mapping::from_json(extra),
        Err(MappingError::Syntax)
    ));
    let empty_marker = sheet(
        r#"{"source":"c","target":"client","key":["id"],
        "columns":[{"source":"id","target":"source_id","type":"text","null_marker":""}]}"#,
    );
    assert!(matches!(
        Mapping::from_json(&empty_marker),
        Err(MappingError::EmptyNullMarker { .. })
    ));
}
