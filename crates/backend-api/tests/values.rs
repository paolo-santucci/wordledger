//! Paging, confirmation, idempotency and value types of SP-spec 5.1.3 to 5.1.5.

use serde::{Deserialize, Serialize};
use wl_backend_api::{
    Amount, ArchivedFilter, BackendError, CONTRACT_VERSION, ChannelInput, ClientQuery, Coded,
    Consequence, ConsequenceCode, Cursor, IdempotencyKey, JobQuery, Language, MembershipFilter,
    OperationId, Outcome, Page, PageRequest, Patch, Plan, PlanToken, PlannedRecord, PriceQuery,
    PriceScope, RecordId, RecordKind, RequestProblem, input,
};

fn invalid(problem: RequestProblem) -> BackendError {
    BackendError::InvalidRequest(problem)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Probe {
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    note: Patch<String>,
}

#[test]
fn patch_distinguishes_absent_null_and_value() {
    for (json, expected) in [
        ("{}", Patch::Keep),
        (r#"{"note":null}"#, Patch::Clear),
        (r#"{"note":""}"#, Patch::Set(String::new())),
    ] {
        let probe: Probe = serde_json::from_str(json).expect(json);
        assert_eq!(probe.note, expected, "{json}");
        assert_eq!(serde_json::to_string(&probe).expect(json), json);
    }
    assert!(Patch::<u8>::default().is_keep());
    assert!(!Patch::<u8>::Clear.is_keep());
    // Without the skip attribute a kept value would read back as a clear.
    assert!(serde_json::to_string(&Patch::<u8>::Keep).is_err());
}

#[test]
fn page_limit_defaults_to_100_and_is_bounded() {
    let limit = |limit| {
        PageRequest {
            limit,
            cursor: None,
        }
        .limit()
    };
    assert_eq!(limit(None), Ok(100));
    assert_eq!(limit(Some(1)), Ok(1));
    assert_eq!(limit(Some(500)), Ok(500));
    for refused in [0, 501, u16::MAX] {
        assert_eq!(limit(Some(refused)), Err(invalid(RequestProblem::PageSize)));
    }
}

#[test]
fn a_cursor_is_ascii_of_at_most_512_bytes() {
    assert_eq!(Cursor("a".repeat(512)).validate(), Ok(()));
    for refused in [String::new(), "a".repeat(513), "é".to_owned()] {
        let refused = Cursor(refused).validate();
        assert_eq!(refused, Err(invalid(RequestProblem::Cursor)));
    }
}

#[test]
fn an_idempotency_key_has_1_to_64_safe_characters() {
    let check = |key: &str| IdempotencyKey(key.to_owned()).validate();
    for accepted in ["a", "AZ_az-09", &"k".repeat(64)] {
        assert_eq!(check(accepted), Ok(()), "{accepted}");
    }
    for refused in ["", &"k".repeat(65), "a b", "a.b", "é"] {
        let error = invalid(RequestProblem::IdempotencyKey);
        assert_eq!(check(refused), Err(error), "{refused}");
    }
}

#[test]
fn a_plan_token_is_64_lowercase_hex_digits() {
    let check = |token: String| PlanToken(token).validate();
    assert_eq!(check("0123456789abcdef".repeat(4)), Ok(()));
    for refused in [
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        "g".repeat(64),
    ] {
        assert_eq!(check(refused), Err(invalid(RequestProblem::PlanToken)));
    }
}

#[test]
fn a_plan_serializes_with_stable_codes() {
    let plan = Plan {
        operation: OperationId::ClientArchive,
        affected: vec![PlannedRecord {
            kind: RecordKind::HistoryEntry,
            id: RecordId::from_bytes([0; 16]),
            code: None,
            revision: 3,
        }],
        consequences: vec![Consequence {
            code: ConsequenceCode::OpenItemsReferencing,
            count: 2,
        }],
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("0".repeat(64)),
    };
    let planned: Outcome<()> = Outcome::Planned(plan);
    let json = serde_json::to_value(planned).expect("serializable");
    let plan = &json["planned"];
    assert_eq!(plan["operation"], "client.archive");
    assert_eq!(plan["affected"][0]["kind"], "history_entry");
    assert_eq!(plan["consequences"][0]["code"], "open_items_referencing");
    assert_eq!(plan["token"], "0".repeat(64));
    assert_eq!(RecordKind::HistoryEntry.code(), "history_entry");
}

#[test]
fn a_page_ends_without_a_cursor() {
    let page = Page::<u8> {
        rows: Vec::new(),
        next: None,
        total: None,
    };
    let json = serde_json::to_string(&page).expect("serializable");
    assert_eq!(json, r#"{"rows":[],"next":null}"#);
}

#[test]
fn queries_reject_unknown_fields_and_default_to_no_filter() {
    let clients: ClientQuery = serde_json::from_str("{}").expect("empty");
    assert_eq!(clients.archived, ArchivedFilter::Active);
    assert_eq!(PriceQuery::default().scope, PriceScope::All);
    let jobs: JobQuery = serde_json::from_str(r#"{"membership":"independent"}"#).expect("jobs");
    assert_eq!(jobs.membership, Some(MembershipFilter::Independent));
    assert!(serde_json::from_str::<ClientQuery>(r#"{"actor":"gui"}"#).is_err());
    assert!(serde_json::from_str::<PageRequest>(r#"{"offset":1}"#).is_err());
}

#[test]
fn amounts_and_channels_are_closed_shapes() {
    let amount: Amount =
        serde_json::from_str(r#"{"currency":"EUR","amount":"1.50"}"#).expect("an amount");
    assert_eq!(amount.amount, "1.50");
    for refused in [
        r#"{"currency":"EUR","amount":1.5}"#,
        r#"{"currency":"EUR","amount":"1","minor":1}"#,
    ] {
        assert!(
            serde_json::from_str::<Amount>(refused).is_err(),
            "{refused}"
        );
    }
    let channel = r#"{"value":"a@example.invalid","primary":true}"#;
    let channel: ChannelInput = serde_json::from_str(channel).expect("a channel");
    assert_eq!(channel.label, None);
}

#[test]
fn an_unknown_stored_code_has_no_value() {
    let coded = Coded::<u8> {
        value: None,
        code: "later".to_owned(),
        needs_review: true,
    };
    let json = serde_json::to_value(coded).expect("serializable");
    assert_eq!(
        json,
        serde_json::json!({ "value": null, "code": "later", "needs_review": true })
    );
}

#[test]
fn the_contract_is_versioned_and_reads_regional_input() {
    use input::ForLanguage;
    assert_eq!(CONTRACT_VERSION, 4);
    let italian = input::RegionalFormat::for_language(Language::It);
    assert_eq!(italian, input::RegionalFormat::It);
    let english = input::RegionalFormat::for_language(Language::En);
    assert_eq!(english, input::RegionalFormat::En);
    assert_eq!(
        input::parse_decimal(italian, "1.234,5"),
        Ok("1234.5".to_owned())
    );
}
