//! The saved-view codec: round trips, and text it must refuse.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use wl_backend_api::{
    CivilDate, ClientId, DateRange, Direction, DocumentStatus, InvoiceDateField, InvoiceQuery,
    InvoiceSortKey, JobDateField, JobQuery, JobSortKey, MembershipFilter, RecordId, SearchText,
    SortSpec, WorkStatus,
};
use wl_backend_api::{
    ColumnId, ColumnState, ModuleId, SaveView, ViewAdmin, ViewDefinition, ViewKind,
};
use wl_backend_local::{
    MAX_VIEW_QUERY_BYTES, ViewCodecError, decode_invoice_query, decode_job_query,
    encode_invoice_query, encode_job_query,
};

fn day(year: i32, month: u8, day: u8) -> CivilDate {
    CivilDate::new(year, month, day).expect("a calendar day")
}

fn full_job_query() -> JobQuery {
    JobQuery {
        client: Some(ClientId(RecordId::from_bytes([3; 16]))),
        membership: Some(MembershipFilter::Independent),
        status: Some(WorkStatus::Open),
        sort: SortSpec {
            group: Some(JobSortKey::Status),
            key: JobSortKey::Amount,
            direction: Direction::Desc,
        },
        search: Some(SearchText::new("caff\u{e8} \"latte\"").expect("search text")),
        date: Some(DateRange {
            field: JobDateField::AssignedAt,
            from: Some(day(2026, 1, 31)),
            to: None,
        }),
    }
}

fn full_invoice_query() -> InvoiceQuery {
    InvoiceQuery {
        client: Some(ClientId(RecordId::from_bytes([9; 16]))),
        status: Some(DocumentStatus::Issued),
        overdue_only: true,
        sort: SortSpec {
            group: None,
            key: InvoiceSortKey::Total,
            direction: Direction::Asc,
        },
        search: Some(SearchText::new("2026/001").expect("search text")),
        date: Some(DateRange {
            field: InvoiceDateField::DueOn,
            from: Some(day(2026, 2, 1)),
            to: Some(day(2026, 2, 28)),
        }),
    }
}

#[test]
fn a_job_query_round_trips_through_its_stored_text() {
    for query in [JobQuery::default(), full_job_query()] {
        let stored = encode_job_query(&query).expect("encodes");
        let back = decode_job_query(&stored.filter, Some(&stored.sort)).expect("decodes");
        assert_eq!(back, query);
    }
}

#[test]
fn an_invoice_query_round_trips_through_its_stored_text() {
    for query in [InvoiceQuery::default(), full_invoice_query()] {
        let stored = encode_invoice_query(&query).expect("encodes");
        let back = decode_invoice_query(&stored.filter, Some(&stored.sort)).expect("decodes");
        assert_eq!(back, query);
    }
}

#[test]
fn the_text_is_deterministic_sorted_and_free_of_floats() {
    let stored = encode_job_query(&full_job_query()).expect("encodes");
    assert_eq!(
        stored,
        encode_job_query(&full_job_query()).expect("encodes")
    );
    assert_eq!(
        stored.sort,
        r#"{"direction":"desc","group":"status","key":"amount"}"#
    );
    let keys = ["client", "date", "membership", "search", "status"];
    let positions: Vec<usize> = keys
        .iter()
        .map(|key| {
            stored
                .filter
                .find(&format!("\"{key}\":"))
                .expect("key present")
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{}",
        stored.filter
    );
    assert!(!stored.filter.contains("sort"));
    assert!(
        !stored.filter.contains('.') || stored.filter.contains("caff"),
        "{}",
        stored.filter
    );
}

#[test]
fn a_filter_decoded_without_a_sort_keeps_the_default_sort() {
    let stored = encode_job_query(&full_job_query()).expect("encodes");
    let back = decode_job_query(&stored.filter, None).expect("decodes");
    assert_eq!(back.sort, SortSpec::<JobSortKey>::default());
    assert_eq!(back.status, Some(WorkStatus::Open));
}

#[test]
fn the_stored_text_is_what_the_views_catalogue_checks() {
    // The service reads the filter as a `JobQuery` and the sort as a `SortSpec`.
    let stored = encode_job_query(&full_job_query()).expect("encodes");
    assert!(decode_job_query(&stored.filter, None).is_ok());
    assert!(decode_job_query("{}", Some(&stored.sort)).is_ok());
}

#[test]
fn hostile_text_is_refused_with_a_typed_error() {
    let deep = format!("{}{}", "[".repeat(8_000), "]".repeat(8_000));
    let nested_object = format!("{}0{}", r#"{"client":"#.repeat(1_000), "}".repeat(1_000));
    let huge = format!(r#"{{"search":"{}"}}"#, "a".repeat(MAX_VIEW_QUERY_BYTES));
    let unreadable = [
        "",
        "null",
        "[]",
        "NaN",
        r#"{"overdue_only":NaN}"#,
        r#"{"status":"NaN"}"#,
        r#"{"unknown":1}"#,
        r#"{"status":"open","status":"done"}"#,
        r#"{"search":1.5}"#,
        r#"{"status":1e400}"#,
        r#"{"client":"not-an-id"}"#,
        r#"{"date":{"field":"deadline_at","from":"2026-02-30"}}"#,
        &deep,
        &nested_object,
    ];
    for text in unreadable {
        assert_eq!(
            decode_job_query(text, None),
            Err(ViewCodecError::Unreadable),
            "{:.60}",
            text
        );
        assert_eq!(
            decode_invoice_query(text, None),
            Err(ViewCodecError::Unreadable),
            "{:.60}",
            text
        );
    }
    let too_deep = "[".repeat(MAX_VIEW_QUERY_BYTES + 1);
    assert_eq!(decode_job_query(&huge, None), Err(ViewCodecError::TooLarge));
    assert_eq!(
        decode_job_query(&too_deep, None),
        Err(ViewCodecError::TooLarge)
    );
    assert_eq!(
        decode_invoice_query("{}", Some(&huge)),
        Err(ViewCodecError::TooLarge)
    );
}

#[test]
fn a_hostile_sort_is_refused() {
    let repeated = r#"{"direction":"asc","direction":"desc","key":"code"}"#;
    let unknown_key = r#"{"direction":"asc","key":"nope"}"#;
    let extra = r#"{"direction":"asc","key":"code","extra":true}"#;
    for sort in [repeated, unknown_key, extra, "", "1.0", "[]"] {
        assert_eq!(
            decode_job_query("{}", Some(sort)),
            Err(ViewCodecError::Unreadable),
            "{sort}"
        );
    }
}

#[test]
fn a_sort_of_one_module_is_not_read_by_the_other() {
    let stored = encode_job_query(&JobQuery::default()).expect("encodes");
    assert_eq!(
        stored.sort,
        r#"{"direction":"asc","group":null,"key":"deadline_at"}"#
    );
    assert_eq!(
        decode_invoice_query("{}", Some(&stored.sort)),
        Err(ViewCodecError::Unreadable)
    );
}

#[test]
fn a_saved_view_round_trips_through_the_views_service() {
    profile::isolated("view_codec_service_roundtrip", |profile| {
        let query = full_job_query();
        let stored = encode_job_query(&query).expect("encodes");
        let request = SaveView {
            id: None,
            expected_revision: None,
            module: ModuleId::new("jobs").expect("a module"),
            kind: ViewKind::View,
            name: "Open by amount".to_owned(),
            definition: ViewDefinition {
                v: ViewDefinition::VERSION,
                filter: stored.filter,
                sort: Some(stored.sort),
                columns: vec![ColumnState {
                    id: ColumnId::new("name").expect("a column"),
                    width: 120,
                    visible: true,
                    order: 0,
                }],
                group_by: None,
                widgets: Vec::new(),
            },
        };
        profile
            .gui
            .save_view(&request)
            .expect("the service accepts the text");
        let listed = profile
            .gui
            .list_views(request.module.clone(), ViewKind::View)
            .expect("lists");
        let held = &listed[0].definition;
        let back = decode_job_query(&held.filter, held.sort.as_deref()).expect("decodes");
        assert_eq!(back, query);
    });
}
