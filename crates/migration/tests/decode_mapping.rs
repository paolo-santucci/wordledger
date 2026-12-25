//! FR-MIG-01: the owner-replaceable mapping sheet is validated, never trusted.

use wl_backend_api::{BackendError, MappingProblem};
use wl_domain::locale_parse::NumberLocale;
use wl_migration::decode::{DecodeOptions, SourceValue, decode_table};
use wl_migration::lookup::resolve_lookups;
use wl_migration::mapping::{Disposition, Mapping, MappingError};
use wl_migration::stage::{StageError, StageInput};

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

const EXPORT_QUERIES: &str = include_str!("../../../docs/migration/to3000-export.sql");

#[test]
fn fr_mig_01_the_export_queries_give_every_column_the_bundled_sheet_reads() {
    let mapping = Mapping::bundled().unwrap();
    for table in &mapping.tables {
        let start = format!("-- {}.csv\n", table.source);
        if matches!(table.target, Disposition::Excluded(_)) {
            assert!(!EXPORT_QUERIES.contains(&start), "{}", table.source);
            continue;
        }
        let (_, query) = EXPORT_QUERIES.split_once(&start).unwrap();
        let (query, _) = query.split_once(';').unwrap();
        let looked_up = |name: &&str| !table.lookups.iter().any(|lookup| lookup.name == **name);
        let columns = table.columns.iter().map(|column| column.source.as_str());
        let ids = table.lookups.iter().map(|lookup| lookup.column.as_str());
        let keys = table.key.iter().map(String::as_str);
        for column in columns.filter(looked_up).chain(ids).chain(keys) {
            let selected = [format!("    [{column}]"), format!(" AS [{column}]")];
            assert!(
                selected.iter().any(|text| query.contains(text.as_str())),
                "{} {column}",
                table.source
            );
        }
    }
}

#[test]
fn fr_mig_05_tables_with_credentials_or_access_cannot_be_mapped() {
    for source in [
        "CFTPS",
        "AIT$USERS",
        "TMPLACCESS",
        "AIT$ROCKETCHAT",
        "XERO_CACHE",
    ] {
        let json = sheet(&format!(
            r#"{{"source":"{source}","target":"opaque","key":["ID"]}}"#
        ));
        assert_eq!(
            Mapping::from_json(&json).unwrap_err(),
            MappingError::ProtectedTable {
                table: source.to_owned()
            }
        );
    }
}

const JOBS_WITH_SERVICES: &str = r#"
    {"source":"JOBS","target":"job","key":["ID"],
     "lookups":[{"name":"SERVICE","column":"SERV_ID","table":"SERVICES","value":"NAME","parent":"PARENT"}],
     "columns":[{"source":"ID","target":"source_id","type":"text"},
                {"source":"SERVICE","target":"service","type":"text"}]},
    {"source":"SERVICES","target":"opaque","key":["ID"]}"#;

fn input(table: &str, text: &str) -> StageInput {
    StageInput {
        table: table.to_owned(),
        locale: NumberLocale::new('.', None).unwrap(),
        data: decode_table(text.as_bytes(), &DecodeOptions::default()).unwrap(),
    }
}

#[test]
fn fr_mig_01_a_lookup_adds_the_name_and_keeps_the_id() {
    let mapping = Mapping::from_json(&sheet(JOBS_WITH_SERVICES)).unwrap();
    let mut inputs = vec![
        input("JOBS", "ID,SERV_ID\n1,2\n2,1\n3,9\n4,NULL\n5,3\n"),
        // Service 3 is its own parent: the path ends instead of looping.
        input(
            "SERVICES",
            "ID,NAME,PARENT\n1,Translation,0\n2,EN>IT,1\n3,Loop,3\n",
        ),
    ];
    resolve_lookups(&mapping, &mut inputs).unwrap();
    assert_eq!(inputs[0].data.header, ["ID", "SERV_ID", "SERVICE"]);
    let names: Vec<&SourceValue> = inputs[0].data.rows.iter().map(|r| &r.values[2]).collect();
    assert_eq!(names[0], &SourceValue::Text("Translation / EN>IT".into()));
    assert_eq!(names[1], &SourceValue::Text("Translation".into()));
    assert_eq!(names[2], &SourceValue::Null);
    assert_eq!(names[3], &SourceValue::Null);
    assert!(matches!(names[4], SourceValue::Text(path) if path.starts_with("Loop")));
    assert_eq!(
        inputs[0].data.rows[0].values[1],
        SourceValue::Text("2".into())
    );
}

#[test]
fn fr_mig_01_a_lookup_without_its_table_is_refused() {
    let mapping = Mapping::from_json(&sheet(JOBS_WITH_SERVICES)).unwrap();
    let mut inputs = vec![input("JOBS", "ID,SERV_ID\n1,2\n")];
    assert!(matches!(
        resolve_lookups(&mapping, &mut inputs),
        Err(StageError::UnknownTable { table }) if table == "SERVICES"
    ));
    let (jobs, _) = JOBS_WITH_SERVICES.rsplit_once("},").unwrap();
    assert!(Mapping::from_json(&sheet(&format!("{jobs}}}"))).is_err());
}
