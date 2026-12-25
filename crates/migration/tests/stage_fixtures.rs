//! FR-MIG-02, FR-MIG-03, FR-MIG-05: staging the synthetic TO3000 set.
//!
//! The oracle is `tests/fixtures/to3000/expected.json`, written by hand; nothing here
//! recomputes a posted amount with the code under test.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wl_backend_api::{Discrepancy, MigrationRunId, MigrationSkipReason};
use wl_domain::RecordId;
use wl_domain::locale_parse::NumberLocale;
use wl_migration::decode::{DecodeOptions, decode_table};
use wl_migration::mapping::Mapping;
use wl_migration::reconcile::{reconcile, summarize_source};
use wl_migration::stage::{StageInput, StagedDataset, StagedValue, derive_id, reason_code, stage};
use wl_tabular::Encoding;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/to3000")
}

fn json_file(name: &str) -> Value {
    let bytes = std::fs::read(fixture_dir().join(name)).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn locale(label: &str) -> NumberLocale {
    match label {
        "it" => NumberLocale::new(',', Some('.')).unwrap(),
        _ => NumberLocale::new('.', None).unwrap(),
    }
}

/// The 14 committed files, decoded as the manifest describes them.
fn inputs() -> Vec<StageInput> {
    let manifest = json_file("manifest.json");
    let expected = json_file("expected.json");
    manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["dir"] == "source")
        .map(|entry| {
            let name = entry["name"].as_str().unwrap();
            let bytes = std::fs::read(fixture_dir().join("source").join(name)).unwrap();
            let options = DecodeOptions {
                encoding: (entry["encoding"] == "cp1252").then_some(Encoding::Cp1252),
                delimiter: entry["delimiter"].as_str().unwrap().as_bytes()[0],
                ..DecodeOptions::default()
            };
            let table = name.trim_end_matches(".csv").to_owned();
            let label = expected["files"][name]["locale"].as_str().unwrap_or("iso");
            StageInput {
                data: decode_table(&bytes, &options).unwrap(),
                table,
                locale: locale(label),
            }
        })
        .collect()
}

const MAPPED: [(&str, &str); 9] = [
    ("CCLIENT", "client"),
    ("CCONTACT", "contact"),
    ("CJOB", "job"),
    ("CQUOTE", "quote"),
    ("CINVOICE", "invoice"),
    ("CPAYMENT", "payment"),
    ("CFINLINKS", "payment_link"),
    ("CPRICELIST", "price_list"),
    ("CPRICEITEM", "price_list"),
];

/// A sheet over the committed files: every column maps as text except the
/// posted amounts, and the legacy custom column stays unmapped.
fn sheet(inputs: &[StageInput]) -> Mapping {
    let money = |table: &str, column: &str| match (table, column) {
        ("CINVOICE", "TOTAL") => Some("posted_total"),
        ("CQUOTE", "TOTAL") => Some("total"),
        ("CPAYMENT", "GROSS") => Some("amount"),
        ("CFINLINKS", "AMOUNT") => Some("amount"),
        _ => None,
    };
    let tables: Vec<Value> = inputs
        .iter()
        .map(|input| {
            let name = input.table.as_str();
            let key = json!([input.data.header[0]]);
            if let Some((_, entity)) = MAPPED.iter().find(|(table, _)| *table == name) {
                let columns: Vec<Value> = input
                    .data
                    .header
                    .iter()
                    .filter(|column| column.as_str() != "XCUSTOM1")
                    .map(|column| match money(name, column) {
                        Some(target) => json!({"source": column, "target": target,
                            "type": "money", "unit": "currency_column:CURRENCY"}),
                        None => json!({"source": column, "target": column.to_lowercase(),
                            "type": "text"}),
                    })
                    .collect();
                json!({"source": name, "target": entity, "key": key, "columns": columns})
            } else if name == "CMAILACCOUNT" || name == "CACCESSPOLICY" {
                json!({"source": name, "target": {"excluded": "never imported"}})
            } else {
                json!({"source": name, "target": "opaque", "key": key})
            }
        })
        .collect();
    Mapping::from_json(&json!({"version": 1, "tables": tables}).to_string()).unwrap()
}

fn staged() -> (Mapping, Vec<StageInput>, StagedDataset) {
    let inputs = inputs();
    let mapping = sheet(&inputs);
    let dataset = stage(&mapping, &inputs).unwrap();
    (mapping, inputs, dataset)
}

fn eur_invoice_total(dataset: &mut StagedDataset) -> &mut i64 {
    dataset
        .rows
        .iter_mut()
        .filter(|row| row.table == "CINVOICE")
        .flat_map(|row| row.fields.iter_mut())
        .find_map(|field| match &mut field.value {
            StagedValue::Money { minor, currency } if currency == "EUR" => Some(minor),
            _ => None,
        })
        .unwrap()
}

#[test]
fn fr_mig_02_stage_deterministic() {
    let (mapping, mut inputs, first) = staged();
    inputs.reverse();
    let second = stage(&mapping, &inputs).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.sha256(), second.sha256());
    assert!(!first.rows.is_empty());
    let ids: BTreeSet<RecordId> = first.rows.iter().map(|row| row.id).collect();
    assert_eq!(ids.len(), first.rows.len(), "ids do not collide");
    for row in &first.rows {
        assert_eq!(row.id, derive_id(&row.table, &row.key));
    }
    let client = first.rows.iter().find(|row| row.key == "C-0001").unwrap();
    assert_eq!(client.table, "CCLIENT");
    assert_eq!(client.entity, "client");
}

#[test]
fn fr_mig_02_stage_row_counts_match_the_oracle() {
    let (_, _, dataset) = staged();
    let expected = json_file("expected.json");
    for (table, rows) in expected["staged_rows"].as_object().unwrap() {
        let staged = dataset
            .rows
            .iter()
            .filter(|row| &row.table == table)
            .count();
        assert_eq!(Some(staged as u64), rows.as_u64(), "{table}");
    }
    for (table, rows) in expected["opaque_rows"].as_object().unwrap() {
        let staged = dataset
            .rows
            .iter()
            .filter(|row| &row.table == table)
            .count();
        assert_eq!(Some(staged as u64), rows.as_u64(), "{table}");
    }
}

#[test]
fn fr_mig_05_skipped() {
    let (_, _, dataset) = staged();
    let mail = dataset
        .skipped
        .iter()
        .find(|line| line.table == "CMAILACCOUNT")
        .unwrap();
    assert_eq!(mail.count, 3);
    assert_eq!(reason_code(mail.reason), "SKIPPED_CREDENTIAL");
    assert_eq!(mail.reason, MigrationSkipReason::MailCredential);
    let policy = dataset
        .skipped
        .iter()
        .find(|line| line.table == "CACCESSPOLICY")
        .unwrap();
    assert_eq!(
        (policy.count, reason_code(policy.reason)),
        (2, "SKIPPED_ACCESS_POLICY")
    );
    assert_eq!(dataset.skipped.len(), 2);

    let printed = format!("{dataset:?}");
    for secret in ["NOT-A-SECRET", "mail.example.invalid", "synthetic-user"] {
        assert!(!printed.contains(secret), "{secret} leaked");
    }
    assert!(dataset.rows.iter().all(|row| row.table != "CMAILACCOUNT"));
    assert!(dataset.payloads.iter().all(|p| p.table != "CACCESSPOLICY"));
}

#[test]
fn fr_mig_03_opaque() {
    let (_, _, dataset) = staged();
    let payload = dataset
        .payloads
        .iter()
        .find(|p| p.table == "CCLIENT" && p.key == "C-0001" && p.column == "XCUSTOM1")
        .unwrap();
    assert_eq!(payload.blob(), b"legacy-flag-0001");
    assert_eq!(
        payload.blob_sha256(),
        Sha256::digest(b"legacy-flag-0001")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    let expected = json_file("expected.json");
    let per_client = dataset
        .payloads
        .iter()
        .filter(|p| p.table == "CCLIENT")
        .count();
    let columns = expected["opaque_columns"]["CCLIENT"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(per_client, columns * 40);
    // A deferred table keeps every non-key column, keyed by (table, key, column).
    let filters = dataset
        .payloads
        .iter()
        .filter(|p| p.table == "CSAVEDFILTER" && p.key == "SF-001")
        .map(|p| p.column.as_str())
        .collect::<Vec<_>>();
    assert_eq!(filters, ["NAME", "QUERY", "OWNER"]);
}

#[test]
fn fr_mig_02_reconcile() {
    let (mapping, inputs, mut dataset) = staged();
    let oracle = json_file("expected.json")["posted_invoice_totals_minor"].clone();
    let source = summarize_source(&mapping, &inputs).unwrap();
    let run = MigrationRunId(RecordId::from_bytes([7; 16]));

    let report = reconcile(
        run,
        &source,
        &dataset.summary().unwrap(),
        &dataset.skipped,
        &[],
    );
    assert!(!report.has_discrepancies());
    for line in &report.totals {
        let stored = oracle[&line.currency].as_i64();
        assert_eq!(Some(line.staged_minor), stored, "{}", line.currency);
        assert_eq!(Some(line.source_minor), stored, "{}", line.currency);
    }
    let eur = report.totals.iter().find(|l| l.currency == "EUR").unwrap();
    assert_eq!(eur.staged_minor, 123_456);
    assert_eq!(report.skipped.len(), 2);

    let again = reconcile(
        run,
        &source,
        &dataset.summary().unwrap(),
        &dataset.skipped,
        &[],
    );
    assert_eq!(report.report_sha256, again.report_sha256);
    assert_eq!(report.report_sha256.len(), 64);

    *eur_invoice_total(&mut dataset) += 1;
    let seeded = reconcile(
        run,
        &source,
        &dataset.summary().unwrap(),
        &dataset.skipped,
        &[],
    );
    assert_eq!(
        seeded.discrepancies,
        vec![Discrepancy::Total {
            currency: "EUR".to_owned(),
            source_minor: 123_456,
            staged_minor: 123_457,
        }]
    );
    assert_ne!(seeded.report_sha256, report.report_sha256);
}

#[test]
fn fr_mig_02_reconcile_lists_a_missing_row() {
    let (mapping, inputs, mut dataset) = staged();
    let source = summarize_source(&mapping, &inputs).unwrap();
    let position = dataset.rows.iter().position(|r| r.table == "CJOB").unwrap();
    dataset.rows.remove(position);
    let run = MigrationRunId(RecordId::from_bytes([7; 16]));
    let report = reconcile(
        run,
        &source,
        &dataset.summary().unwrap(),
        &dataset.skipped,
        &[],
    );
    assert_eq!(
        report.discrepancies,
        vec![Discrepancy::Count {
            table: "CJOB".to_owned(),
            source: 120,
            staged: 119,
        }]
    );
}

#[test]
fn fr_mig_02_posted_amounts_are_stored_not_recomputed() {
    // JPY has no minor unit: the posted 100.000 is 100000, and the base-currency
    // column and the rate never take part.
    let (_, _, dataset) = staged();
    let row = dataset
        .rows
        .iter()
        .find(|row| row.key == "INV-0010")
        .unwrap();
    let total = row
        .fields
        .iter()
        .find(|f| f.target == "posted_total")
        .unwrap();
    assert_eq!(
        total.value,
        StagedValue::Money {
            minor: 100_000,
            currency: "JPY".to_owned()
        }
    );
    let base = row.fields.iter().find(|f| f.target == "total_b").unwrap();
    assert_eq!(base.value, StagedValue::Text("610,00".to_owned()));
}
