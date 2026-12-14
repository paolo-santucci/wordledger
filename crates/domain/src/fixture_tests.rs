use crate::{
    CivilDate, FileRow, FinInvoiceRow, FinanceRows, FixtureBatch, FixtureSize, HumanCode, JobRow,
    KnownValueProbe, PaymentRow, ProbeEntity, ProbeField, Quantity, RecordId, UtcTimestamp,
};

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn job() -> JobRow {
    JobRow {
        id: id(1),
        code: HumanCode::new("JB", 1).expect("code"),
        client_id: id(2),
        title: "Perizia".to_owned(),
        status: "LEGACY_STATUS_7".to_owned(),
        currency: "ZZQ".to_owned(),
        quantity: Quantity::parse("1.5").expect("quantity"),
        unit_price_minor: 1_000,
        amount_minor: i64::MAX,
        created_at: UtcTimestamp::from_unix_millis(0).expect("time"),
    }
}

const JOB_JSON: &str = concat!(
    r#"{"id":"01010101010101010101010101010101","code":"JB-000001","#,
    r#""client_id":"02020202020202020202020202020202","title":"Perizia","#,
    r#""status":"LEGACY_STATUS_7","currency":"ZZQ","quantity":"1.5","#,
    r#""unit_price_minor":"1000","amount_minor":"9223372036854775807","#,
    r#""created_at":"1970-01-01T00:00:00.000Z"}"#
);

#[test]
fn job_row_round_trips_with_numbers_as_strings() {
    let batch = FixtureBatch {
        lineage_id: id(9),
        clients: Vec::new(),
        jobs: vec![job()],
        invoices: Vec::new(),
        invoice_lines: Vec::new(),
        payments: Vec::new(),
        allocations: Vec::new(),
        files: Vec::new(),
        business: Default::default(),
    };
    let json = serde_json::to_string(&batch).expect("serialize");
    assert!(json.contains(JOB_JSON), "{json}");
    assert_eq!(
        serde_json::from_str::<FixtureBatch>(&json).ok(),
        Some(batch)
    );
}

#[test]
fn numbers_in_rows_are_rejected_unless_canonical_strings() {
    for bad in [r#""amount_minor":1"#, r#""amount_minor":"01""#] {
        let json = JOB_JSON.replace(r#""amount_minor":"9223372036854775807""#, bad);
        assert!(serde_json::from_str::<JobRow>(&json).is_err(), "{bad}");
    }
}

#[test]
fn finance_rows_round_trip_and_keep_a_draft_apart_from_a_posted_document() {
    let draft = FinInvoiceRow {
        id: id(4),
        code: HumanCode::new("IV", 1).expect("code"),
        client_id: id(2),
        currency: "EUR".to_owned(),
        corrects_invoice_id: None,
        notes: None,
        entered_due_on: None,
        ledger_seq: 0,
        credit_seq: 0,
        created_at: UtcTimestamp::from_unix_millis(0).expect("time"),
        issue: None,
    };
    let rows = FinanceRows {
        invoices: vec![draft],
        ..FinanceRows::default()
    };
    let json = serde_json::to_string(&rows).expect("serialize");
    assert!(
        json.contains(r#""ledger_seq":"0","credit_seq":"0""#),
        "{json}"
    );
    assert!(json.contains(r#""issue":null"#), "{json}");
    assert_eq!(serde_json::from_str::<FinanceRows>(&json).ok(), Some(rows));
}

#[test]
fn optional_values_and_dates_round_trip() {
    let payment = PaymentRow {
        id: id(3),
        code: HumanCode::new("PM", 12).expect("code"),
        client_id: id(2),
        currency: "EUR".to_owned(),
        amount_minor: -5,
        received_on: CivilDate::new(2025, 2, 3).expect("date"),
        fee_kind: None,
        fee_minor: Some(25),
        created_at: UtcTimestamp::from_unix_millis(0).expect("time"),
    };
    let json = serde_json::to_string(&payment).expect("serialize");
    assert!(json.contains(r#""received_on":"2025-02-03","fee_kind":null,"fee_minor":"25""#));
    assert_eq!(
        serde_json::from_str::<PaymentRow>(&json).ok(),
        Some(payment)
    );

    let file = FileRow {
        id: id(4),
        sha256: "0".repeat(64),
        byte_len: 7,
        media_type: "text/plain".to_owned(),
        original_name: "nota.txt".to_owned(),
        owner_kind: None,
        owner_id: None,
        created_at: UtcTimestamp::from_unix_millis(0).expect("time"),
    };
    let json = serde_json::to_string(&file).expect("serialize");
    assert!(json.contains(r#""byte_len":"7""#));
    assert_eq!(serde_json::from_str::<FileRow>(&json).ok(), Some(file));
}

#[test]
fn human_codes_read_back_only_in_their_canonical_form() {
    for good in ["CL-000001", "IV-1000000"] {
        assert_eq!(HumanCode::parse(good).expect(good).as_str(), good);
    }
    for bad in [
        "",
        "CL-1",
        "cl-000001",
        "CL-000000",
        "CL-0000001",
        "CL-+00001",
        "000001",
    ] {
        assert!(HumanCode::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_known_value_probe_names_only_fields_that_exist() {
    let probe = KnownValueProbe {
        field: ProbeField::JobQuantity,
        code: HumanCode::new("JB", 1).expect("code"),
    };
    assert_eq!(probe.field.entity(), ProbeEntity::Job);
    let json = serde_json::to_string(&probe).expect("serialize");
    assert_eq!(
        json,
        r#"{"entity":"job","code":"JB-000001","field":"quantity"}"#
    );
    assert_eq!(
        serde_json::from_str::<KnownValueProbe>(&json).ok(),
        Some(probe)
    );
    let wrong = json.replace("quantity", "fee_kind");
    assert!(serde_json::from_str::<KnownValueProbe>(&wrong).is_err());
}

#[test]
fn every_probe_field_round_trips() {
    for field in ProbeField::ALL {
        let parsed = ProbeField::parse(field.entity(), field.name());
        assert_eq!(parsed, Some(field));
    }
}

#[test]
fn fixture_sizes_serialize_as_their_command_line_names() {
    let sizes = [FixtureSize::Small, FixtureSize::Medium, FixtureSize::Large];
    let json = serde_json::to_string(&sizes).expect("serialize");
    assert_eq!(json, r#"["small","medium","large"]"#);
}
