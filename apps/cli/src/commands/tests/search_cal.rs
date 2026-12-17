//! The search, dashboard, calendar and reminder commands reach the backend
//! with the typed request their arguments name (FR-59, FR-61, FR-80, FR-81,
//! FR-83); the real backend answers them in `tests/m6_cli_search_cal.rs`.

use super::*;
use wl_backend_api::RecordId;

/// The one call the command made, as `method(arguments)`: nothing is queued on
/// the mock, so a list or a read answers `UNSUPPORTED`.
fn call(arguments: &[&str]) -> String {
    call_of(arguments)
}

/// The exit status of a command the mock never gets to answer.
fn status_of(arguments: &[&str]) -> u8 {
    let mock = MockBackend::new();
    parse_and_run(&mock, arguments).unwrap_err().status()
}

#[test]
fn a_search_reaches_the_backend_with_its_kinds_and_limit() {
    let call = call(&[
        "search", "Rossi", "--kind", "client", "--kind", "job", "--limit", "7",
    ]);

    assert!(call.starts_with("search("), "{call}");
    assert!(call.contains("Rossi"), "{call}");
    assert!(call.contains("Client") && call.contains("Job"), "{call}");
    assert!(call.contains("limit: Some(7)"), "{call}");
    assert!(call.contains("include_archived: false"), "{call}");
}

#[test]
fn a_search_text_over_256_characters_exits_5_and_calls_nothing() {
    let mock = MockBackend::new();
    let text = "a".repeat(257);

    let failure = parse_and_run(&mock, &["search", &text]).unwrap_err();

    assert_eq!(failure.status(), 5);
    assert!(mock.calls().is_empty());
}

#[test]
fn an_unknown_search_kind_is_a_usage_error() {
    assert_eq!(status_of(&["search", "x", "--kind", "nope"]), 2);
}

#[test]
fn the_dashboard_takes_no_argument_and_asks_for_the_dashboard() {
    assert!(call(&["dashboard"]).starts_with("dashboard("));
    assert_eq!(status_of(&["dashboard", "extra"]), 2);
}

#[test]
fn a_calendar_range_carries_its_dates_kinds_and_statuses() {
    let call = call(&[
        "calendar",
        "--from",
        "2027-01-01",
        "--to",
        "2027-01-31",
        "--kind",
        "invoice_due",
        "--status",
        "overdue",
        "--status",
        "open",
    ]);

    assert!(call.starts_with("calendar("), "{call}");
    assert!(call.contains("InvoiceDue"), "{call}");
    assert!(call.contains("Overdue") && call.contains("Open"), "{call}");
}

#[test]
fn a_calendar_needs_both_dates() {
    for arguments in [
        &["calendar", "--from", "2027-01-01"][..],
        &["calendar", "--to", "2027-01-01"],
        &["calendar", "--from", "2027-13-01", "--to", "2027-01-01"],
    ] {
        assert_eq!(status_of(arguments), 2, "{arguments:?}");
    }
}

#[test]
fn reminders_list_and_dismiss_reach_the_backend() {
    let list = call(&["reminder", "list", "--state", "pending"]);
    assert!(list.starts_with("list_reminders("), "{list}");
    assert!(list.contains("Pending"), "{list}");
    let mock = MockBackend::new();
    mock.know(RecordId::parse(ID).unwrap(), 3);
    let failure = parse_and_run(
        &mock,
        &["reminder", "dismiss", ID, "--expected-revision", "3"],
    )
    .unwrap_err();
    assert_eq!(failure.status(), 10);
    let dismiss = format!("{}{}", mock.calls()[0].method, mock.calls()[0].arguments);
    assert!(dismiss.starts_with("dismiss_reminder("), "{dismiss}");
    assert!(dismiss.ends_with(", 3)"), "{dismiss}");
}

#[test]
fn a_reminder_is_saved_from_a_typed_input_file() {
    let file = input_file(
        r#"{"subject":{"kind":"client","id":"000000000000000000000000000000aa","code":null,"number":null},
            "due_at":"2027-03-01T09:00:00.000Z","note":"Call back"}"#,
    );
    let path = file.path().to_str().unwrap();

    let call = call(&["reminder", "save", "--input", path]);

    assert!(call.starts_with("save_reminder("), "{call}");
    assert!(call.contains("Call back"), "{call}");
}

#[test]
fn a_reminder_input_with_an_unknown_field_exits_2() {
    let file = input_file(r#"{"synthetic_marker":"synthetic value"}"#);
    let path = file.path().to_str().unwrap();

    assert_eq!(status_of(&["reminder", "save", "--input", path]), 2);
}
