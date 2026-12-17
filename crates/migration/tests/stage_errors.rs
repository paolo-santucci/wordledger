//! Staging refuses what it cannot carry faithfully, naming table, row and
//! column but never a cell value.

use serde_json::json;
use wl_domain::locale_parse::NumberLocale;
use wl_migration::decode::{DecodeOptions, decode_table};
use wl_migration::mapping::Mapping;
use wl_migration::stage::{StageError, StageInput, StagedField, StagedValue, stage};

fn input(table: &str, csv: &str) -> StageInput {
    StageInput {
        table: table.to_owned(),
        data: decode_table(csv.as_bytes(), &DecodeOptions::default()).unwrap(),
        locale: NumberLocale::new('.', None).unwrap(),
    }
}

fn mapping(tables: serde_json::Value) -> Mapping {
    Mapping::from_json(&json!({"version": 1, "tables": tables}).to_string()).unwrap()
}

fn invoices() -> Mapping {
    mapping(
        json!([{"source": "inv", "target": "invoice", "key": ["id"], "columns": [
        {"source": "id", "target": "source_id", "type": "text"},
        {"source": "total", "target": "posted_total", "type": "money",
         "unit": "currency_column:cur"},
        {"source": "cur", "target": "currency", "type": "code"}]}]),
    )
}

fn field<'a>(fields: &'a [StagedField], target: &str) -> &'a StagedValue {
    &fields.iter().find(|f| f.target == target).unwrap().value
}

#[test]
fn fr_mig_02_stage_missing_key_names_the_row() {
    let error = stage(
        &invoices(),
        &[input("inv", "id,total,cur\nA,1.00,EUR\nNULL,2.00,EUR\n")],
    )
    .unwrap_err();
    assert_eq!(
        error,
        StageError::MissingKey {
            table: "inv".to_owned(),
            row: 2
        }
    );
}

#[test]
fn fr_mig_02_stage_duplicate_key_is_refused() {
    let error = stage(
        &invoices(),
        &[input("inv", "id,total,cur\nA,1.00,EUR\nA,2.00,EUR\n")],
    )
    .unwrap_err();
    assert_eq!(
        error,
        StageError::DuplicateKey {
            table: "inv".to_owned(),
            row: 2
        }
    );
}

#[test]
fn fr_mig_02_stage_money_never_rounds() {
    let error = stage(&invoices(), &[input("inv", "id,total,cur\nA,1.005,EUR\n")]).unwrap_err();
    assert_eq!(
        error,
        StageError::BadMoney {
            table: "inv".to_owned(),
            row: 1,
            column: "total".to_owned()
        }
    );
    assert!(!format!("{error:?}").contains("1.005"));
}

#[test]
fn fr_mig_02_stage_unknown_currency_is_refused() {
    let error = stage(&invoices(), &[input("inv", "id,total,cur\nA,1.00,XXX\n")]).unwrap_err();
    assert_eq!(
        error,
        StageError::BadCurrency {
            table: "inv".to_owned(),
            row: 1,
            column: "cur".to_owned()
        }
    );
}

#[test]
fn fr_mig_02_stage_unknown_amount_stays_unknown() {
    let dataset = stage(
        &invoices(),
        &[input("inv", "id,total,cur\nA,?,EUR\nB,NULL,EUR\nC,,EUR\n")],
    )
    .unwrap();
    let kinds: Vec<_> = dataset
        .rows
        .iter()
        .map(|row| field(&row.fields, "posted_total").clone())
        .collect();
    assert!(kinds.iter().all(|v| matches!(v, StagedValue::Unknown(_))));
    assert_ne!(kinds[0], kinds[1]);
    assert_ne!(kinds[1], kinds[2]);
}

#[test]
fn fr_mig_02_stage_unknown_table_is_refused() {
    let error = stage(&invoices(), &[input("other", "id\nA\n")]).unwrap_err();
    assert_eq!(
        error,
        StageError::UnknownTable {
            table: "other".to_owned()
        }
    );
}

#[test]
fn fr_mig_05_skip_denylist_wins_over_the_sheet() {
    // A table whose name says credential is skipped even when the sheet does not know it.
    let dataset = stage(
        &invoices(),
        &[input(
            "smtp_settings",
            "id,password\n1,hunter2\n2,hunter3\n",
        )],
    )
    .unwrap();
    assert!(dataset.rows.is_empty() && dataset.payloads.is_empty());
    assert_eq!(dataset.skipped.len(), 1);
    assert_eq!(dataset.skipped[0].count, 2);
    assert!(!format!("{dataset:?}").contains("hunter"));
}
