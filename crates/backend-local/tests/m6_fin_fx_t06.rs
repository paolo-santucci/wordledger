//! FIN-FX-T06: the synthetic TO3000 history imported as posted (FR-97, AD-43,
//! AD-44). The oracle is the hand-written entry in
//! `tests/fixtures/financial/fin_fx_t.json`; nothing here recomputes a posted
//! amount with the code under test. What these tests run is the import engine
//! over the committed files: the posted totals, bases and payments are kept to
//! the minor unit as the source wrote them, and an unknown posted base stays
//! unknown and never becomes zero. The signoff, activation, backup and restore
//! of an imported dataset is run in `import_activation_tests.rs` (it needs the
//! crate's composition), and the registry assertion that the command line and
//! MCP have no path to signoff is in `m6_activation.rs`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use wl_domain::locale_parse::NumberLocale;
use wl_migration::decode::{DecodeOptions, decode_table};
use wl_migration::mapping::Mapping;
use wl_migration::stage::{StageInput, StagedDataset, StagedValue, stage};
use wl_tabular::Encoding;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

fn json_file(path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(root().join(path)).unwrap()).unwrap()
}

/// The decimal scale of a currency in the oracle.
fn scale(currency: &str) -> usize {
    if currency == "JPY" { 0 } else { 2 }
}

/// A decimal string of the oracle in minor units: `920.00` is 92000.
fn minor(text: &str, currency: &str) -> i64 {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    assert_eq!(
        fraction.len(),
        scale(currency),
        "{text} at the scale of {currency}"
    );
    format!("{whole}{fraction}").parse().unwrap()
}

/// The three tables T06 reads, decoded as the manifest describes them.
fn inputs() -> Vec<StageInput> {
    let manifest = json_file("fixtures/to3000/manifest.json");
    let expected = json_file("fixtures/to3000/expected.json");
    ["CINVOICE.csv", "CPAYMENT.csv"]
        .into_iter()
        .map(|name| {
            let entry = manifest["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["dir"] == "source" && entry["name"] == name)
                .unwrap();
            let bytes = std::fs::read(root().join("fixtures/to3000/source").join(name)).unwrap();
            let options = DecodeOptions {
                encoding: (entry["encoding"] == "cp1252").then_some(Encoding::Cp1252),
                delimiter: entry["delimiter"].as_str().unwrap().as_bytes()[0],
                ..DecodeOptions::default()
            };
            assert_eq!(expected["files"][name]["locale"], "it");
            StageInput {
                table: name.trim_end_matches(".csv").to_owned(),
                data: decode_table(&bytes, &options).unwrap(),
                locale: NumberLocale::new(',', Some('.')).unwrap(),
            }
        })
        .collect()
}

/// Posted amounts map as money: the document amount in the currency of its
/// row, the posted base in euro. Every other column stays text.
fn sheet() -> Mapping {
    let money = |column: &str, total: &str| match column {
        c if c == total => Some(json!({"unit": "currency_column:CURRENCY",
            "target": if total == "TOTAL" { "posted_total" } else { "amount" }})),
        "TOTAL_B" => Some(json!({"unit": "EUR", "target": "posted_base"})),
        _ => None,
    };
    let table = |name: &str, entity: &str, total: &str, columns: &[&str]| {
        let columns: Vec<Value> = columns
            .iter()
            .map(|column| match money(column, total) {
                Some(spec) => json!({"source": column, "target": spec["target"],
                    "type": "money", "unit": spec["unit"]}),
                None => json!({"source": column, "target": column.to_lowercase(), "type": "text"}),
            })
            .collect();
        json!({"source": name, "target": entity, "key": ["ID"], "columns": columns})
    };
    let sheet = json!({"version": 1, "tables": [
        table("CINVOICE", "invoice", "TOTAL", &["ID", "NUMBER", "CLIENT_ID", "STATUS",
            "CURRENCY", "TOTAL", "RATE", "TOTAL_B", "ISSUED", "DUE"]),
        table("CPAYMENT", "payment", "GROSS", &["ID", "CLIENT_ID", "CURRENCY", "GROSS",
            "RATE", "TOTAL_B", "PAID_ON", "METHOD"]),
    ]});
    Mapping::from_json(&sheet.to_string()).unwrap()
}

fn staged() -> StagedDataset {
    stage(&sheet(), &inputs()).unwrap()
}

/// The staged value of `target` in the row with source key `key`.
fn field(dataset: &StagedDataset, key: &str, target: &str) -> StagedValue {
    dataset
        .rows
        .iter()
        .find(|row| row.key == key)
        .and_then(|row| row.fields.iter().find(|field| field.target == target))
        .unwrap_or_else(|| panic!("{key} {target}"))
        .value
        .clone()
}

fn t06() -> Value {
    json_file("fixtures/financial/fin_fx_t.json")["FIN-FX-T06"].clone()
}

fn posted(oracle: &Value, key: &str, column: &str, currency: &str) -> (StagedValue, bool) {
    // The oracle holds a decimal string, or an object that says why it is unknown.
    let value = &oracle["expected"]["posted_unchanged"][key][column];
    let unknown = value.get("unavailable").is_some();
    let expected = value.as_str().map_or(0, |text| minor(text, currency));
    (
        StagedValue::Money {
            minor: expected,
            currency: currency.to_owned(),
        },
        unknown,
    )
}

#[test]
fn fin_fx_t06_the_oracle_is_the_hand_written_entry() {
    let file = json_file("fixtures/financial/fin_fx_t.json");

    let notice = file["_format"][0].as_str().unwrap();

    assert!(notice.starts_with("Hand-written oracle"), "{notice}");
    assert!(notice.contains("Never regenerate or recompute"), "{notice}");
    assert!(
        file["FIN-FX-T06"]["note"]
            .as_str()
            .unwrap()
            .contains("never changes them")
    );
}

#[test]
fn fin_fx_t06_imported_invoices_and_payments_keep_their_posted_minor_units() {
    let (dataset, oracle) = (staged(), t06());
    let cases = [
        ("INV-0007", "posted_total", "total", "USD"),
        ("INV-0008", "posted_total", "total", "GBP"),
        ("INV-0010", "posted_total", "total", "JPY"),
        ("INV-0017", "posted_total", "total", "USD"),
        ("PAY-0009", "amount", "gross", "USD"),
    ];
    for (key, target, column, currency) in cases {
        let (expected, _) = posted(&oracle, key, column, currency);
        assert_eq!(field(&dataset, key, target), expected, "{key} {column}");
    }
    let bases = [
        ("INV-0007", "EUR"),
        ("INV-0008", "EUR"),
        ("INV-0010", "EUR"),
        ("INV-0017", "EUR"),
        ("PAY-0009", "EUR"),
    ];
    for (key, currency) in bases {
        let (expected, _) = posted(&oracle, key, "posted_base", currency);
        assert_eq!(
            field(&dataset, key, "posted_base"),
            expected,
            "{key} posted_base"
        );
    }
}

#[test]
fn fin_fx_t06_a_posted_base_missing_in_the_source_is_unknown_and_never_zero() {
    let (dataset, oracle) = (staged(), t06());

    let (_, unknown) = posted(&oracle, "INV-0009", "posted_base", "EUR");
    let base = field(&dataset, "INV-0009", "posted_base");

    assert!(unknown, "the oracle says the base is unavailable");
    assert!(matches!(base, StagedValue::Unknown(_)), "{base:?}");
    for row in &dataset.rows {
        for field in &row.fields {
            if field.target == "posted_base" {
                let zero = matches!(field.value, StagedValue::Money { minor: 0, .. });
                assert!(!zero, "{} became zero", row.key);
            }
        }
    }
}

#[test]
fn fin_fx_t06_posted_totals_per_currency_equal_the_oracle() {
    let (dataset, oracle) = (staged(), t06());
    let sums = |table: &str, target: &str| {
        let mut sums: BTreeMap<String, i64> = BTreeMap::new();
        for row in dataset.rows.iter().filter(|row| row.table == table) {
            for field in row.fields.iter().filter(|field| field.target == target) {
                if let StagedValue::Money { minor, currency } = &field.value {
                    *sums.entry(currency.clone()).or_default() += minor;
                }
            }
        }
        sums
    };
    let oracle_sums = |name: &str| -> BTreeMap<String, i64> {
        oracle["expected"]["set"][name]
            .as_object()
            .unwrap()
            .iter()
            .map(|(currency, text)| (currency.clone(), minor(text.as_str().unwrap(), currency)))
            .collect()
    };

    assert_eq!(
        sums("CINVOICE", "posted_total"),
        oracle_sums("posted_invoice_totals")
    );
    assert_eq!(sums("CPAYMENT", "amount"), oracle_sums("payment_gross"));
}
