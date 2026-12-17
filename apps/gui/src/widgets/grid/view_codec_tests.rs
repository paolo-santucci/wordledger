//! The production codec of the saved-view bar, through the bar's own calls.

use wl_backend_api::{
    CivilDate, ClientId, DateRange, Direction, DocumentStatus, InvoiceDateField, InvoiceQuery,
    InvoiceSortKey, JobQuery, JobSortKey, ModuleId, RecordId, SavedView, SearchText, SortSpec,
    ViewId, ViewKind, WorkStatus,
};

use super::view_bar::ViewCodec;
use super::view_codec::StoredQueryCodec;

fn job_query() -> JobQuery {
    JobQuery {
        client: Some(ClientId(RecordId::from_bytes([5; 16]))),
        status: Some(WorkStatus::Open),
        sort: SortSpec {
            group: Some(JobSortKey::Status),
            key: JobSortKey::Name,
            direction: Direction::Desc,
        },
        search: Some(SearchText::new("rossi").expect("search text")),
        ..JobQuery::default()
    }
}

fn invoice_query() -> InvoiceQuery {
    InvoiceQuery {
        status: Some(DocumentStatus::Issued),
        overdue_only: true,
        sort: SortSpec {
            group: None,
            key: InvoiceSortKey::Total,
            direction: Direction::Asc,
        },
        date: Some(DateRange {
            field: InvoiceDateField::DueOn,
            from: Some(CivilDate::new(2026, 3, 1).expect("a day")),
            to: None,
        }),
        ..InvoiceQuery::default()
    }
}

#[test]
fn fr_ux_02_view_codec_a_job_query_survives_the_stored_text() {
    let codec = StoredQueryCodec;
    let encoded = ViewCodec::<JobQuery>::encode(&codec, &job_query());
    let back = ViewCodec::<JobQuery>::decode(&codec, &encoded.filter, encoded.sort.as_deref());
    assert_eq!(back, Some(job_query()));
}

#[test]
fn fr_ux_02_view_codec_an_invoice_query_survives_the_stored_text() {
    let codec = StoredQueryCodec;
    let encoded = ViewCodec::<InvoiceQuery>::encode(&codec, &invoice_query());
    let back = ViewCodec::<InvoiceQuery>::decode(&codec, &encoded.filter, encoded.sort.as_deref());
    assert_eq!(back, Some(invoice_query()));
}

#[test]
fn fr_ux_02_view_codec_unreadable_text_is_none_not_a_panic() {
    let codec = StoredQueryCodec;
    let huge = format!("{{\"search\":\"{}\"}}", "a".repeat(100_000));
    for text in [
        "",
        "nonsense",
        "{\"unknown\":1}",
        "{\"overdue_only\":1.5}",
        "[[[[",
        huge.as_str(),
    ] {
        assert_eq!(
            ViewCodec::<JobQuery>::decode(&codec, text, None),
            None,
            "{:.40}",
            text
        );
        assert_eq!(
            ViewCodec::<InvoiceQuery>::decode(&codec, text, None),
            None,
            "{:.40}",
            text
        );
    }
}

#[test]
fn fr_ux_02_view_codec_a_saved_view_is_what_the_service_would_hold() {
    // The same value as the bar stores it, read back from a `SavedView`.
    let codec = StoredQueryCodec;
    let encoded = ViewCodec::<JobQuery>::encode(&codec, &job_query());
    let view = SavedView {
        id: ViewId(RecordId::from_bytes([1; 16])),
        revision: 1,
        module: ModuleId::new("jobs").expect("a module"),
        kind: ViewKind::View,
        name: "Open by name".to_owned(),
        definition: wl_backend_api::ViewDefinition {
            v: wl_backend_api::ViewDefinition::VERSION,
            filter: encoded.filter,
            sort: encoded.sort,
            columns: Vec::new(),
            group_by: None,
            widgets: Vec::new(),
        },
        dropped_columns: Vec::new(),
    };
    view.definition.validate().expect("a valid definition");
    let back = ViewCodec::<JobQuery>::decode(
        &codec,
        &view.definition.filter,
        view.definition.sort.as_deref(),
    );
    assert_eq!(back, Some(job_query()));
}
