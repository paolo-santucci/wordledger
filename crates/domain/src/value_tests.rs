use super::*;

fn assert_known<T: CodeSet + PartialEq + std::fmt::Debug>(codes: &[(&str, T)]) {
    for &(raw, expected) in codes {
        let coded = Coded::<T>::from_stored(raw);
        assert_eq!(coded.require_known(), Ok(expected), "{raw}");
        assert!(!coded.needs_review());
        assert_eq!(coded.as_stored(), raw);
    }
}

#[test]
fn every_known_code_maps_to_its_value_and_back() {
    assert_known(&[
        ("open", JobStatus::Open),
        ("delivered", JobStatus::Delivered),
        ("cancelled", JobStatus::Cancelled),
    ]);
    assert_known(&[
        ("draft", InvoiceStatus::Draft),
        ("issued", InvoiceStatus::Issued),
        ("paid", InvoiceStatus::Paid),
        ("void", InvoiceStatus::Void),
    ]);
    assert_known(&[
        ("bank", FeeKind::Bank),
        ("card", FeeKind::Card),
        ("other", FeeKind::Other),
    ]);
}

#[test]
fn unrecognised_codes_stay_byte_identical_and_read_only() {
    let long = "x".repeat(257);
    let exactly = "x".repeat(256);
    for raw in [
        "legacy-x", "Open", " open", "open\0", "", "x", &exactly, &long,
    ] {
        let coded = Coded::<JobStatus>::from_stored(raw);
        assert!(coded.needs_review(), "{raw:?}");
        assert_eq!(coded.as_stored().as_bytes(), raw.as_bytes());
        assert_eq!(coded.require_known(), Err(DomainError::NeedsReview));
        assert_eq!(coded, Coded::Unknown(RawCode::from(raw)));
    }
}

#[test]
fn stored_money_keeps_an_unknown_currency_and_its_minor_units() {
    let known = StoredMoney::from_stored("EUR", -5);
    let eur = CurrencyTable::builtin().get("EUR").expect("built-in");
    assert_eq!(known, StoredMoney::Known(Money::from_minor(eur, -5)));
    assert!(!known.needs_review());
    assert_eq!((known.currency_code(), known.minor()), ("EUR", -5));

    let unknown = StoredMoney::from_stored("eur", i64::MIN);
    assert_eq!(
        unknown,
        StoredMoney::UnknownCurrency {
            raw: RawCode::from("eur"),
            minor: i64::MIN,
        }
    );
    assert!(unknown.needs_review());
    assert_eq!(
        (unknown.currency_code(), unknown.minor()),
        ("eur", i64::MIN)
    );
}

#[test]
fn totals_sum_per_raw_code_in_code_order() {
    let mut totals = TotalsByCurrency::default();
    for (code, minor) in [
        ("USD", 5),
        ("??", i64::MAX),
        ("EUR", 2),
        ("??", i64::MAX),
        ("eur", 1),
        ("EUR", -7),
    ] {
        totals.add(code, minor.into()).expect("fits");
    }
    assert_eq!(
        totals.iter().collect::<Vec<_>>(),
        [
            ("??", 2 * i128::from(i64::MAX)),
            ("EUR", -5),
            ("USD", 5),
            ("eur", 1),
        ]
    );
}

#[test]
fn one_currency_overflowing_leaves_every_total_unchanged() {
    let mut totals = TotalsByCurrency::default();
    totals.add("EUR", i128::MAX).expect("fits");
    totals.add("USD", 3).expect("fits");
    assert_eq!(totals.add("EUR", 1), Err(DomainError::Overflow));
    totals.add("USD", 4).expect("still usable");
    assert_eq!(
        totals.iter().collect::<Vec<_>>(),
        [("EUR", i128::MAX), ("USD", 7)]
    );
}

fn summary() -> DatasetSummary {
    let mut summary = DatasetSummary {
        counts: RecordCounts {
            client: 20,
            job: 200,
            invoice: 40,
            invoice_line: 160,
            payment: 30,
            allocation: 36,
            file: 60,
            audit_event: 512,
            ..RecordCounts::default()
        },
        files: FileSummary {
            count: 60,
            bytes: 48_211,
            digest: "ab".repeat(32),
        },
        unknown_values: u64::MAX,
        ..DatasetSummary::default()
    };
    for (column, currency, minor) in [
        ("job.amount_minor", "USD", 1),
        ("invoice.total_minor", "EUR", 123_456),
        ("job.amount_minor", "??", -2),
    ] {
        summary.totals.add(column, currency, minor).expect("fits");
    }
    summary
}

/// The counters schemas 4 and 5 add, as a dataset without any of those rows writes
/// them.
const NEW_COUNTS_JSON: &str = concat!(
    r#","contact":"0","party_channel":"0","client_category":"0","client_history":"0","#,
    r#""service_group":"0","service":"0","unit":"0","unit_ratio":"0","price":"0","#,
    r#""special_status":"0","project":"0","quote":"0","quote_item":"0","#,
    r#""job_special_status":"0","project_special_status":"0","job_membership_change":"0","#,
    r#""idempotency_record":"0","#,
    r#""fin_bank_fee":"0","fin_batch_item":"0","fin_batch_run":"0","fin_cash_reversal":"0","#,
    r#""fin_component":"0","fin_credit_note":"0","fin_credit_note_line":"0","#,
    r#""fin_document_number":"0","fin_exchange_rate":"0","fin_invoice":"0","#,
    r#""fin_invoice_line":"0","fin_job_billing":"0","fin_numbering_counter":"0","#,
    r#""fin_numbering_sequence":"0","fin_payment":"0","fin_rate_snapshot":"0","fin_refund":"0","#,
    r#""fin_reversal":"0","fin_settlement":"0","fin_settlement_leg":"0","#,
    r#""fin_share_adjustment":"0","#,
    r#""doc_facts":"0","doc_issue_journal":"0","doc_issuer":"0","doc_rendition":"0","#,
    r#""fs_entry":"0","fs_entry_version":"0","fs_folder_template":"0","fs_incident":"0","#,
    r#""fs_operation":"0","fs_operation_step":"0","fs_record_folder":"0","tpl_default":"0","#,
    r#""tpl_legacy_source":"0","tpl_template":"0","tpl_version":"0","tpl_version_file":"0","#,
    r#""act_proposal":"0","act_proposal_target":"0","ui_saved_view":"0","time_session":"0","#,
    r#""time_interval":"0","time_entry":"0","time_entry_correction":"0","kb_article":"0","#,
    r#""kb_attachment":"0","cal_reminder":"0","imp_run":"0","imp_row":"0","mig_run":"0","#,
    r#""mig_source_file":"0","mig_id_map":"0","mig_payload":"0","mig_skipped":"0","#,
    r#""mig_signoff":"0""#,
);

const SUMMARY_JSON: &str = concat!(
    r#"{"counts":{"client":"20","job":"200","invoice":"40","invoice_line":"160","#,
    r#""payment":"30","allocation":"36","file":"60","audit_event":"512"},"#,
    r#""totals":[{"column":"invoice.total_minor","currency":"EUR","sum_minor":"123456"},"#,
    r#"{"column":"job.amount_minor","currency":"??","sum_minor":"-2"},"#,
    r#"{"column":"job.amount_minor","currency":"USD","sum_minor":"1"}],"#,
    r#""files":{"count":"60","bytes":"48211","#,
    r#""digest":"abababababababababababababababababababababababababababababababab"},"#,
    r#""unknown_values":"18446744073709551615"}"#,
);

#[test]
fn dataset_summary_serializes_integers_as_strings_in_manifest_order() {
    let json = serde_json::to_string(&summary()).expect("serializes");
    let written = SUMMARY_JSON.replacen(
        r#""audit_event":"512""#,
        &format!(r#""audit_event":"512"{NEW_COUNTS_JSON}"#),
        1,
    );
    assert_eq!(json, written);
    assert_eq!(
        serde_json::from_str::<DatasetSummary>(&json).ok(),
        Some(summary())
    );
}

/// REG-2: `SUMMARY_JSON` is what a schema-3 manifest holds.
/// A schema-4 manifest likewise has no `fin_*` counter.
#[test]
fn a_schema_3_summary_decodes_its_missing_counters_to_zero() {
    let decoded: DatasetSummary = serde_json::from_str(SUMMARY_JSON).expect("decodes");
    assert_eq!(decoded, summary());
    assert_eq!(decoded.counts.contact, 0);
    assert_eq!(decoded.counts.idempotency_record, 0);
    assert_eq!(decoded.counts.fin_invoice, 0);
    assert_eq!(decoded.counts.fin_share_adjustment, 0);
}

#[test]
fn dataset_summary_rejects_numbers_non_canonical_text_and_duplicate_totals() {
    for (from, to) in [
        (r#""client":"20""#, r#""client":20"#),
        (r#""client":"20""#, r#""client":"+20""#),
        (r#""client":"20""#, r#""client":"020""#),
        (r#""client":"20""#, r#""client":"-1""#),
        (r#""sum_minor":"-2""#, r#""sum_minor":"-02""#),
        (r#""currency":"USD""#, r#""currency":"??""#),
        (r#""job":"200""#, r#""job":"200","extra":"1""#),
    ] {
        let json = SUMMARY_JSON.replacen(from, to, 1);
        assert_ne!(json, SUMMARY_JSON);
        assert!(
            serde_json::from_str::<DatasetSummary>(&json).is_err(),
            "{to}"
        );
    }
}
