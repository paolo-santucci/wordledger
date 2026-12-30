//! FR-MIG-02, FR-MIG-05: business records made of staged rows, on small
//! synthetic sources that each isolate one case.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wl_backend_api::ReviewReason as R;
use wl_domain::locale_parse::NumberLocale;
use wl_domain::{ImportedRecords, UtcTimestamp};
use wl_migration::decode::{DecodeOptions, SourceValue, decode_table};
use wl_migration::mapping::Mapping;
use wl_migration::records::{Conversion, convert};
use wl_migration::stage::{StageError, StageInput, derive_id, stage};

const CLIENTS: &str = "ID;NAME;CUR\nC-1;Alfa;EUR\nC-2;Beta;USD\n";

fn column(source: &str, target: &str) -> Value {
    match target {
        "posted_total" | "amount" => json!({"source": source, "target": target, "type": "money",
            "unit": "currency_column:CUR"}),
        "posted_base" => {
            json!({"source": source, "target": target, "type": "money", "unit": "EUR"})
        }
        "rate" | "price" | "words" | "settled_total" | "credited_total" | "tax1_total"
        | "tax1_value" | "discount1_total" | "discount1_value" => {
            json!({"source": source, "target": target, "type": "decimal"})
        }
        _ => json!({"source": source, "target": target, "type": "text"}),
    }
}

/// The target each source column of these cases stands for.
fn target(name: &str) -> &str {
    match name {
        "ID" => "source_id",
        "CLIENT" => "client_source_id",
        "INVOICE" => "invoice_source_id",
        "PAYMENT" => "payment_source_id",
        "LIST" => "price_list_source_id",
        "CUR" => "currency",
        "NO" => "number",
        "TOTAL" => "posted_total",
        "BASE" => "posted_base",
        "ISSUED" => "issued_on",
        "DUE" => "due_on",
        "PAID" => "paid_on",
        "FROM" => "valid_from",
        "SETTLED" => "settled_total",
        "CREDITED" => "credited_total",
        "TAX" => "tax1_total",
        "TAXP" => "tax1_value",
        "DISC" => "discount1_total",
        "DISCP" => "discount1_value",
        other => LOWER.iter().find(|l| l.to_uppercase() == other).unwrap(),
    }
}

const LOWER: [&str; 13] = [
    "name", "status", "amount", "rate", "words", "title", "service", "unit", "price", "void",
    "final", "notes", "colour",
];

fn converted(tables: &[(&str, &str)]) -> Result<Conversion, StageError> {
    let locale = NumberLocale::new(',', Some('.')).unwrap();
    let options = DecodeOptions {
        delimiter: b';',
        ..DecodeOptions::default()
    };
    let inputs: Vec<StageInput> = tables
        .iter()
        .map(|(entity, text)| StageInput {
            table: entity.to_uppercase(),
            data: decode_table(text.as_bytes(), &options).unwrap(),
            locale,
        })
        .collect();
    let sheet: Vec<Value> = tables
        .iter()
        .zip(&inputs)
        .map(|((entity, _), input)| {
            let columns: Vec<Value> = input
                .data
                .header
                .iter()
                .map(|name| column(name, target(name)))
                .collect();
            json!({"source": input.table, "target": entity, "key": ["ID"], "columns": columns})
        })
        .collect();
    let mapping = Mapping::from_json(&json!({"version": 1, "tables": sheet}).to_string()).unwrap();
    let dataset = stage(&mapping, &inputs).unwrap();
    let at = UtcTimestamp::parse_rfc3339("2027-01-20T12:00:00.000Z").unwrap();
    convert(&mapping, &inputs, &dataset, at)
}

fn case(tables: &[(&str, &str)]) -> Conversion {
    let mut all = vec![("client", CLIENTS)];
    all.extend_from_slice(tables);
    converted(&all).unwrap()
}

fn doubts(conversion: &Conversion) -> BTreeMap<(&str, R), u64> {
    let lines = conversion.review.iter();
    lines
        .map(|line| ((line.table.as_str(), line.reason), line.count))
        .collect()
}

fn loaded(conversion: &Conversion, table: &str) -> u64 {
    conversion.loaded.counts[table]
}

/// Issued, legacy and draft invoices.
fn places(records: &ImportedRecords) -> (usize, usize, usize) {
    let invoices = &records.business.finance.invoices;
    let issued = invoices.iter().filter(|i| i.issue.is_some()).count();
    (
        issued,
        records.legacy_invoices.len(),
        invoices.len() - issued,
    )
}

#[test]
fn fr_mig_02_posted_amounts_are_kept_and_the_difference_is_an_adjustment() {
    let conversion = case(&[
        (
            "job",
            "ID;CLIENT;INVOICE;TITLE;WORDS;RATE;CUR\nJ-1;C-2;I-1;Uno;100;0,10;USD\n",
        ),
        (
            "invoice",
            "ID;CLIENT;NO;CUR;TOTAL;RATE;BASE;ISSUED;DUE\n\
             I-1;C-2;2020/1;USD;12,50;0,9;11,30;01/02/2020;01/03/2020\n",
        ),
    ]);
    let finance = &conversion.records.business.finance;
    let posting = &finance.invoices[0].issue.as_ref().unwrap().posting;
    assert_eq!(
        (posting.total_minor, posting.base_total_minor),
        (1250, 1130)
    );
    assert_eq!(posting.number_id, derive_id("invoice_number", "C-2/2020/1"));
    assert_eq!(finance.invoice_lines[0].amount_minor, 1000);
    assert_eq!(finance.components[0].amount_minor, Some(250));
    // 12.50 at 0.9 is 11.25, not the posted 11.30.
    let expected = [
        (("INVOICE", R::ConflictingRate), 1),
        (("INVOICE", R::TotalAdjusted), 1),
    ];
    assert_eq!(doubts(&conversion), BTreeMap::from(expected));
}

#[test]
fn fr_mig_02_discounts_and_taxes_are_kept_only_when_they_give_the_posted_total() {
    // I-1 writes the discount as its size and the tax as 0.22. The amounts of
    // I-2 do not add up to 130.00, so they become one adjustment.
    let conversion = case(&[
        (
            "job",
            "ID;CLIENT;INVOICE;TITLE;WORDS;RATE;CUR\n\
             J-1;C-1;I-1;Uno;1000;0,10;EUR\nJ-2;C-1;I-2;Due;1000;0,10;EUR\n",
        ),
        (
            "invoice",
            "ID;CLIENT;NO;CUR;TOTAL;ISSUED;DUE;DISC;DISCP;TAX;TAXP;SETTLED;CREDITED\n\
             I-1;C-1;1;EUR;109,80;01/02/2020;01/03/2020;10,00;10;19,80;0,22;0;0\n\
             I-2;C-1;2;EUR;130,00;01/02/2020;01/03/2020;10,00;10;19,80;0,22;30,00;20,00\n",
        ),
    ]);
    let finance = &conversion.records.business.finance;
    let mut amounts: Vec<Option<i64>> = finance.components.iter().map(|c| c.amount_minor).collect();
    amounts.sort_unstable();
    assert_eq!(amounts, [Some(-1000), Some(1980), Some(3000)]);
    let expected = [
        (("INVOICE", R::TotalAdjusted), 1),
        (("INVOICE", R::PaidWithoutPayment), 1),
        (("INVOICE", R::CreditNotLoaded), 1),
    ];
    assert_eq!(doubts(&conversion), BTreeMap::from(expected));
}

#[test]
fn fr_mig_02_an_invoice_goes_where_its_evidence_allows() {
    let conversion = case(&[(
        "invoice",
        "ID;CLIENT;NO;CUR;TOTAL;RATE;ISSUED;DUE;FINAL;VOID\n\
         I-1;C-1;1;EUR;10,00;;01/02/2020;01/03/2020;1;0\n\
         I-2;C-2;2;USD;10,00;;01/02/2020;01/03/2020;1;0\n\
         I-3;C-1;;EUR;10,00;;01/02/2020;01/03/2020;0;0\n\
         I-4;C-1;4;EUR;NULL;;01/02/2020;01/03/2020;1;0\n\
         I-5;C-1;5;EUR;10,00;;01/02/2020;;1;1\n\
         I-6;C-9;6;EUR;10,00;;01/02/2020;01/03/2020;1;0\n",
    )]);
    assert_eq!(places(&conversion.records), (2, 1, 2));
    let legacy = &conversion.records.legacy_invoices[0];
    assert_eq!((legacy.total_minor, legacy.fx_rate), (1000, None));
    let voided = conversion.records.business.finance.invoices.iter();
    let voided = voided.filter(|i| i.issue.as_ref().is_some_and(|i| i.voided.is_some()));
    assert_eq!(voided.count(), 1);
    let doubts = doubts(&conversion);
    assert_eq!(doubts[&("INVOICE", R::MissingRate)], 1);
    assert_eq!(doubts[&("INVOICE", R::Incomplete)], 1);
    assert_eq!(doubts[&("INVOICE", R::MissingDueDate)], 1);
    assert_eq!(doubts[&("INVOICE", R::UnknownVoidDate)], 1);
    // The row that names no client is not loaded, and the count says so.
    assert_eq!(doubts[&("INVOICE", R::MissingReference)], 1);
    assert_eq!(loaded(&conversion, "INVOICE"), 5);
}

#[test]
fn fr_mig_02_a_repeated_document_number_refuses_the_run() {
    let invoices = "ID;CLIENT;NO;CUR;TOTAL;ISSUED;DUE\n\
         I-1;C-1;7;EUR;10,00;01/02/2020;01/03/2020\n\
         I-2;C-1;7;EUR;20,00;01/02/2020;01/03/2020\n";
    let refused = converted(&[("client", CLIENTS), ("invoice", invoices)]);
    assert!(matches!(
        refused.err(),
        Some(StageError::RepeatedNumber { row: 2, .. })
    ));
}

#[test]
fn fr_mig_02_every_client_may_have_its_own_invoice_number_one() {
    let conversion = case(&[(
        "invoice",
        "ID;CLIENT;NO;CUR;TOTAL;RATE;ISSUED;DUE\n\
         I-1;C-1;0001;EUR;10,00;;01/02/2020;01/03/2020\n\
         I-2;C-2;0001;USD;20,00;0,9;01/02/2020;01/03/2020\n",
    )]);
    assert_eq!(places(&conversion.records), (2, 0, 0));
    let numbers = &conversion.numbers;
    assert_eq!(
        (numbers[0].number.as_str(), numbers[1].number.as_str()),
        ("0001", "0001")
    );
    assert_ne!(numbers[0].id, numbers[1].id);
}

#[test]
fn fr_mig_02_payments_settle_no_more_than_is_open() {
    let conversion = case(&[
        (
            "invoice",
            "ID;CLIENT;NO;CUR;TOTAL;RATE;ISSUED;DUE;STATUS\n\
             I-1;C-2;1;USD;100,00;0,9;01/02/2020;01/03/2020;issued\n\
             I-2;C-1;2;EUR;30,00;;01/02/2020;01/03/2020;paid\n",
        ),
        (
            "payment",
            "ID;CLIENT;CUR;AMOUNT;RATE;PAID\n\
             P-1;C-2;USD;60,00;0,95;01/03/2020\n\
             P-2;C-2;USD;60,00;;02/03/2020\n\
             P-3;C-1;EUR;5,00;;NULL\n",
        ),
        (
            "payment_link",
            "ID;PAYMENT;INVOICE;AMOUNT;CUR\n\
             L-1;P-1;I-1;60,00;USD\n\
             L-2;P-2;I-1;60,00;USD\n\
             L-3;P-2;I-1;40,00;USD\n\
             L-4;P-2;I-2;10,00;USD\n\
             L-5;P-9;I-1;1,00;USD\n",
        ),
    ]);
    let finance = &conversion.records.business.finance;
    let settled: BTreeMap<_, _> = (finance.settlements.iter())
        .map(|s| (s.id, s.difference_minor))
        .collect();
    let id = |key: &str| derive_id("PAYMENT_LINK", key);
    // 60.00 is 57.00 at 0.95 and 54.00 at 0.9; the second payment has no rate.
    let expected = [(id("L-1"), Some(300)), (id("L-3"), None)];
    assert_eq!(settled, BTreeMap::from(expected));
    assert_eq!(finance.payments[1].base_gross_minor, None);
    assert_eq!(finance.invoices[0].ledger_seq, 2);
    let doubts = doubts(&conversion);
    assert_eq!(doubts[&("PAYMENT_LINK", R::LinkNotLoaded)], 2);
    assert_eq!(doubts[&("PAYMENT_LINK", R::MissingReference)], 1);
    assert_eq!(doubts[&("PAYMENT", R::Incomplete)], 1);
    assert_eq!(doubts[&("PAYMENT", R::MissingRate)], 1);
    assert_eq!(doubts[&("INVOICE", R::PaidWithoutPayment)], 1);
    assert_eq!(loaded(&conversion, "PAYMENT"), 2);
    assert_eq!(loaded(&conversion, "PAYMENT_LINK"), 2);
}

#[test]
fn fr_mig_05_what_has_no_place_is_kept_and_named_without_its_value() {
    let conversion = converted(&[(
        "client",
        "ID;NAME;STATUS;COLOUR\nC-1;Alfa;X9;vermilion\nC-2;Beta;active;\n",
    )])
    .unwrap();
    let kept: Vec<_> = (conversion.kept.iter())
        .map(|p| (p.key.as_str(), p.column.as_str(), &p.value))
        .collect();
    let text = |value: &str| SourceValue::Text(value.to_owned());
    assert_eq!(
        kept,
        [
            ("C-1", "COLOUR", &text("vermilion")),
            ("C-1", "STATUS", &text("X9"))
        ]
    );
    let expected = [
        (("CLIENT", R::UnknownCode), 1),
        (("CLIENT", R::UnplacedColumn), 1),
    ];
    assert_eq!(doubts(&conversion), BTreeMap::from(expected));
    assert_eq!(loaded(&conversion, "CLIENT"), 2);
}

#[test]
fn fr_mig_02_the_newest_price_is_the_active_one() {
    let conversion = case(&[
        ("price_list", "ID;NAME;CUR;CLIENT\nL-1;Listino;EUR;C-1\n"),
        (
            "price_item",
            "ID;LIST;SERVICE;UNIT;PRICE;FROM\n\
             A;L-1;Traduzione;parola;0,09;01/01/2022\n\
             B;L-1;Traduzione;parola;0,08;01/01/2020\n\
             C;L-1;Revisione;ora;;01/01/2020\n",
        ),
    ]);
    let records = &conversion.records;
    let ids = |rows: &[wl_domain::PriceRow]| rows.iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(
        ids(&records.business.prices),
        [derive_id("PRICE_ITEM", "A")]
    );
    assert_eq!(
        ids(&records.archived_prices),
        [derive_id("PRICE_ITEM", "B")]
    );
    assert_eq!(records.business.services.len(), 2);
    let expected = [
        (("PRICE_ITEM", R::UnknownAmount), 1),
        (("PRICE_ITEM", R::SupersededPrice), 1),
    ];
    assert_eq!(doubts(&conversion), BTreeMap::from(expected));
}

#[test]
fn fr_mig_02_a_source_number_like_an_internal_code_moves_the_series() {
    let conversion = case(&[(
        "invoice",
        "ID;CLIENT;NO;CUR;TOTAL;ISSUED;DUE\nI-1;C-1;IV-0041;EUR;10,00;01/02/2020;01/03/2020\n",
    )]);
    let code = &conversion.records.business.finance.invoices[0].code;
    assert_eq!(code.to_string(), "IV-000042");
    assert_eq!(conversion.numbers[0].number, "IV-0041");
}
