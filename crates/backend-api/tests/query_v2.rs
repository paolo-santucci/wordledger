//! Typed list queries and the query-bound cursor (FR-23, FR-24, FR-31).

use wl_backend_api::contract::{page_bounds, verify_cursor};
use wl_backend_api::{
    BackendError, CivilDate, ClientId, Cursor, CursorV2, DateRange, Direction, InvoiceDateField,
    InvoiceQuery, InvoiceSortKey, JobDateField, JobQuery, JobSortKey, ListQuery, OperationId, Page,
    PageRequest, QueryHash, RecordId, RequestProblem, SearchText, SortSpec, WorkStatus,
};

/// A stand-in for SHA-256: the contract only needs the first 16 bytes of a digest.
fn digest(text: &str) -> QueryHash {
    let mut bytes = [0u8; 32];
    for (index, byte) in text.bytes().enumerate() {
        let slot = index % 32;
        bytes[slot] = bytes[slot]
            .wrapping_mul(31)
            .wrapping_add(byte)
            .rotate_left(3);
    }
    QueryHash::from_digest(&bytes).expect("32 bytes")
}

fn job_hash(query: &JobQuery) -> QueryHash {
    digest(&query.canonical())
}

fn cursor_for(op: OperationId, query: &impl ListQuery) -> CursorV2 {
    CursorV2::new(op, digest(&query.canonical()), "2026-12-31", "42")
}

fn date(year: i32, month: u8, day: u8) -> CivilDate {
    CivilDate::new(year, month, day).expect("a calendar day")
}

#[test]
fn fr_ux_02_query_defaults() {
    let jobs: JobQuery = serde_json::from_str("{}").expect("empty object");
    assert_eq!(jobs.sort.key, JobSortKey::DeadlineAt);
    assert_eq!(jobs.sort.direction, Direction::Asc);
    assert_eq!(jobs.sort.group, None);
    assert_eq!((jobs.search.clone(), jobs.date), (None, None));
    assert_eq!(jobs, JobQuery::default());

    let invoices: InvoiceQuery = serde_json::from_str("{}").expect("empty object");
    assert_eq!(invoices.sort.key, InvoiceSortKey::IssueOn);
    assert_eq!(invoices.sort.direction, Direction::Desc);
    assert_eq!(invoices, InvoiceQuery::default());

    // A request written before the new fields existed still reads.
    let old: JobQuery = serde_json::from_str(r#"{"status":"open"}"#).expect("old shape");
    assert_eq!(old.sort, SortSpec::<JobSortKey>::default());
}

#[test]
fn fr_ux_02_unknown_sort_keys_are_refused() {
    for text in [
        r#"{"sort":{"key":"nonsense","direction":"asc"}}"#,
        r#"{"sort":{"key":"code","direction":"sideways"}}"#,
        r#"{"sort":{"key":"code","direction":"asc","extra":1}}"#,
        // An invoice key is not a job key.
        r#"{"sort":{"key":"issue_on","direction":"asc"}}"#,
    ] {
        assert!(serde_json::from_str::<JobQuery>(text).is_err(), "{text}");
    }
    let grouped: JobQuery = serde_json::from_str(
        r#"{"sort":{"group":"status","key":"code","direction":"desc"},
            "date":{"field":"completed_at","from":"2026-01-01","to":null},
            "search":" acme "}"#,
    )
    .expect("typed sort, date and search");
    assert_eq!(grouped.sort.group, Some(JobSortKey::Status));
    assert_eq!(
        grouped.date,
        Some(DateRange {
            field: JobDateField::CompletedAt,
            from: Some(date(2026, 1, 1)),
            to: None
        })
    );
    assert_eq!(
        grouped.search.as_ref().map(SearchText::as_str),
        Some("acme")
    );
    let invoice: InvoiceQuery =
        serde_json::from_str(r#"{"date":{"field":"due_on","from":null,"to":"2026-02-01"}}"#)
            .expect("invoice date field");
    assert_eq!(
        invoice.date.map(|range| range.field),
        Some(InvoiceDateField::DueOn)
    );
}

#[test]
fn fr_ux_02_cursor_binding() {
    let q1 = JobQuery::default();
    let mut other_sort = JobQuery::default();
    other_sort.sort.key = JobSortKey::Amount;
    let other_filter = JobQuery {
        status: Some(WorkStatus::Completed),
        ..JobQuery::default()
    };
    let other_client = JobQuery {
        client: Some(ClientId(RecordId::from_bytes([7; 16]))),
        ..JobQuery::default()
    };

    let issued = cursor_for(OperationId::JobList, &q1);
    // The same query round-trips.
    assert_eq!(
        verify_cursor(&issued, OperationId::JobList, &job_hash(&q1)),
        Ok(())
    );
    // Another sort key, filter or client is another query.
    for query in [&other_sort, &other_filter, &other_client] {
        assert_eq!(
            verify_cursor(&issued, OperationId::JobList, &job_hash(query)),
            Err(BackendError::CursorMismatch)
        );
    }
    // A search or a date range is part of the query too.
    let searched = JobQuery {
        search: Some(SearchText::new("acme").expect("text")),
        ..JobQuery::default()
    };
    let dated = JobQuery {
        date: Some(DateRange {
            field: JobDateField::DeadlineAt,
            from: Some(date(2026, 1, 1)),
            to: None,
        }),
        ..JobQuery::default()
    };
    for query in [&searched, &dated] {
        assert_eq!(
            verify_cursor(&issued, OperationId::JobList, &job_hash(query)),
            Err(BackendError::CursorMismatch)
        );
    }
    // A cursor of job.list presented to invoice.list.
    let invoices = InvoiceQuery::default();
    assert_eq!(
        verify_cursor(
            &issued,
            OperationId::InvoiceList,
            &digest(&invoices.canonical())
        ),
        Err(BackendError::CursorMismatch)
    );
    // Even when both lists hash to the same text, the operation decides.
    assert_eq!(
        verify_cursor(&issued, OperationId::InvoiceList, &job_hash(&q1)),
        Err(BackendError::CursorMismatch)
    );
    // A payload of another version is never trusted.
    let mut old = issued.clone();
    old.v = 1;
    assert_eq!(
        verify_cursor(&old, OperationId::JobList, &job_hash(&q1)),
        Err(BackendError::CursorMismatch)
    );
}

#[test]
fn fr_ux_02_the_query_hash_ignores_paging_and_changes_with_the_query() {
    let query = JobQuery::default();
    assert_eq!(query.canonical(), JobQuery::default().canonical());
    assert_eq!(JobQuery::OPERATION, OperationId::JobList);
    assert_eq!(InvoiceQuery::OPERATION, OperationId::InvoiceList);
    let mut descending = JobQuery::default();
    descending.sort.direction = Direction::Desc;
    assert_ne!(query.canonical(), descending.canonical());
    assert_ne!(
        InvoiceQuery::default().canonical(),
        InvoiceQuery {
            overdue_only: true,
            ..InvoiceQuery::default()
        }
        .canonical()
    );
}

#[test]
fn fr_ux_02_cursor_shape_and_size() {
    let hash = digest("x");
    assert_eq!(hash.to_string().len(), 32);
    assert_eq!(hash.to_string().parse::<QueryHash>(), Ok(hash));
    assert!("zz".parse::<QueryHash>().is_err());
    assert!(QueryHash::from_digest(&[0u8; 15]).is_none());

    let issued = CursorV2::new(
        OperationId::InvoiceList,
        hash,
        "2026-12-31",
        "9007199254740991",
    );
    let json = serde_json::to_value(&issued).expect("serialises");
    let keys: Vec<&str> = json
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["id", "key", "op", "qh", "v"]);
    assert_eq!(json["v"], 2);
    assert_eq!(json["op"], "invoice.list");
    assert_eq!(json["qh"], hash.to_string());
    let back: CursorV2 = serde_json::from_value(json.clone()).expect("round trip");
    assert_eq!(back, issued);
    let mut extra = json;
    extra["extra"] = 1.into();
    assert!(serde_json::from_value::<CursorV2>(extra).is_err());

    let page = |cursor: String| PageRequest {
        limit: Some(10),
        cursor: Some(Cursor(cursor)),
    };
    assert_eq!(page_bounds(&page("a".repeat(512))), Ok(10));
    assert_eq!(
        page_bounds(&page("a".repeat(513))),
        Err(BackendError::InvalidRequest(RequestProblem::Cursor))
    );
}

#[test]
fn fr_ux_02_a_page_reports_its_total_only_when_known() {
    let known = Page {
        rows: vec![1u8],
        next: None,
        total: Some(3),
    };
    assert_eq!(serde_json::to_value(&known).expect("json")["total"], 3);
    let unknown = Page {
        rows: vec![1u8],
        next: None,
        total: None,
    };
    let json = serde_json::to_value(&unknown).expect("json");
    assert!(json.get("total").is_none(), "{json}");
}

#[test]
fn fr_ux_02_search_text_is_bounded() {
    assert_eq!(
        SearchText::new("  Acme   srl ").expect("ok").as_str(),
        "Acme   srl"
    );
    for text in ["", "   ", "\t\n"] {
        assert_eq!(
            SearchText::new(text),
            Err(BackendError::SearchQueryInvalid),
            "{text:?}"
        );
    }
    assert!(SearchText::new(&"a".repeat(256)).is_ok());
    assert_eq!(
        SearchText::new(&"a".repeat(257)),
        Err(BackendError::SearchQueryInvalid)
    );
    let sixteen = vec!["t"; 16].join(" ");
    assert!(SearchText::new(&sixteen).is_ok());
    let seventeen = vec!["t"; 17].join(" ");
    assert_eq!(
        SearchText::new(&seventeen),
        Err(BackendError::SearchQueryInvalid)
    );
    assert!(serde_json::from_str::<SearchText>("\"  \"").is_err());
    assert_eq!(
        serde_json::to_string(&SearchText::new("a b").expect("ok")).expect("json"),
        "\"a b\""
    );
}
