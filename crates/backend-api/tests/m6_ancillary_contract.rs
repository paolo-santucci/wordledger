//! Search, dashboard, calendar, reminders and time: the typed contract and its
//! registry rows (FR-59, FR-61, FR-65..68, FR-80..83).

use std::collections::BTreeSet;

use wl_backend_api::registry::mcp_class_ok;
use wl_backend_api::{
    BackendError, CalendarBackend, CalendarKind, CalendarQuery, CalendarStatus, CancelToken,
    CapabilityClass as C, CivilDate, ConsequenceCode, CorrectTimeEntry, DashboardBackend,
    Exposure as E, FieldId, OperationId, ProgressSink, RecordKind, RequestProblem, RevisionRule,
    SaveReminder, SearchAdmin, SearchBackend, SearchKind, SearchQuery, SessionState, TimeAdmin,
    TimeBackend,
};

fn operation(code: &str) -> OperationId {
    *OperationId::ALL
        .iter()
        .find(|operation| operation.code() == code)
        .unwrap_or_else(|| panic!("no operation {code}"))
}

fn spec_of(code: &str) -> (C, E, E, RevisionRule, bool) {
    let spec = operation(code).spec();
    (
        spec.capability,
        spec.cli,
        spec.mcp,
        spec.revision,
        spec.keyed,
    )
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn query(text: &str) -> SearchQuery {
    serde_json::from_str(text).expect("a search query")
}

fn invalid_request(problem: RequestProblem) -> Result<(), BackendError> {
    Err(BackendError::InvalidRequest(problem))
}

#[test]
fn fr_other_02_registry_rows() {
    // Reads: CLI and MCP, no revision, not keyed.
    for code in [
        "search.records",
        "dashboard.get",
        "calendar.range",
        "reminder.list",
        "timer.get",
        "time_entry.list",
    ] {
        assert_eq!(
            spec_of(code),
            (C::Read, E::Read, E::Read, RevisionRule::None, false),
            "{code}"
        );
    }
    // timer.start is a plain write for both interfaces and names no revision.
    assert_eq!(
        spec_of("timer.start"),
        (C::Write, E::Write, E::Write, RevisionRule::None, false)
    );
    for code in [
        "timer.pause",
        "timer.resume",
        "timer.stop",
        "reminder.save",
        "reminder.dismiss",
    ] {
        assert_eq!(
            spec_of(code),
            (C::Write, E::Write, E::Write, RevisionRule::Expected, false),
            "{code}"
        );
    }
    // A correction is confirmed on the command line and never offered to MCP.
    assert_eq!(
        spec_of("time_entry.correct"),
        (
            C::Write,
            E::Confirm,
            E::Hidden,
            RevisionRule::Expected,
            false
        )
    );
    // Only the graphical interface recovers a timer and applies time to a job.
    for code in ["timer.recover", "time_entry.apply"] {
        assert_eq!(
            spec_of(code),
            (
                C::Write,
                E::Hidden,
                E::Hidden,
                RevisionRule::Expected,
                false
            ),
            "{code}"
        );
    }
    assert_eq!(
        spec_of("search.rebuild"),
        (
            C::Maintenance,
            E::Hidden,
            E::Hidden,
            RevisionRule::None,
            false
        )
    );
}

#[test]
fn fr_other_02_field_allowlists() {
    let codes = |code: &str| -> BTreeSet<&'static str> {
        operation(code)
            .spec()
            .cli_fields
            .iter()
            .map(|f| f.code())
            .collect()
    };
    assert_eq!(
        codes("reminder.save"),
        BTreeSet::from(["reminder.subject", "reminder.due_at", "reminder.note"])
    );
    assert_eq!(codes("timer.start"), BTreeSet::from(["timer.job"]));
    assert_eq!(
        codes("time_entry.correct"),
        BTreeSet::from(["time.seconds", "time.reason"])
    );
    for code in [
        "timer.pause",
        "reminder.dismiss",
        "timer.recover",
        "time_entry.apply",
    ] {
        assert!(codes(code).is_empty(), "{code}");
    }
    // The MCP list of a hidden row is empty; reminders and the timer keep theirs.
    assert!(operation("time_entry.correct").spec().mcp_fields.is_empty());
    assert_eq!(
        operation("timer.start").spec().mcp_fields,
        [FieldId::TimerJob]
    );
}

#[test]
fn fr_mcp_02_class_invariant() {
    assert!(mcp_class_ok(OperationId::TABLE));
    for code in [
        "search.records",
        "search.rebuild",
        "dashboard.get",
        "calendar.range",
        "reminder.list",
        "reminder.save",
        "reminder.dismiss",
        "timer.get",
        "timer.start",
        "timer.pause",
        "timer.resume",
        "timer.stop",
        "timer.recover",
        "time_entry.list",
        "time_entry.correct",
        "time_entry.apply",
    ] {
        let spec = operation(code).spec();
        let restricted = matches!(
            spec.capability,
            C::Financial | C::Destructive | C::Maintenance | C::Admin | C::Export
        );
        assert!(!restricted || spec.mcp == E::Hidden, "{code}");
        // Every one of them is audited exactly when it changes something.
        assert_eq!(spec.audited, spec.capability != C::Read, "{code}");
    }
}

#[test]
fn fr_other_01_search_query_contract() {
    let ok = |limit: &str| query(&format!(r#"{{"text":"Rossi","limit":{limit}}}"#)).limit();
    assert_eq!(ok("100"), Ok(100));
    assert_eq!(ok("1"), Ok(1));
    assert_eq!(
        ok("101"),
        Err(BackendError::InvalidRequest(RequestProblem::PageSize))
    );
    assert_eq!(
        ok("0"),
        Err(BackendError::InvalidRequest(RequestProblem::PageSize))
    );
    assert_eq!(query(r#"{"text":"Rossi"}"#).limit(), Ok(50));

    let defaults = query(r#"{"text":"Rossi"}"#);
    assert!(defaults.kinds.is_empty() && !defaults.include_archived);

    let kinds = query(r#"{"text":"x","kinds":["client","article"],"include_archived":true}"#);
    assert_eq!(kinds.kinds, [SearchKind::Client, SearchKind::Article]);
    assert!(kinds.include_archived);

    // Unknown field, unknown kind, and text the search refuses.
    for bad in [
        r#"{"text":"Rossi","sql":"1"}"#,
        r#"{"text":"Rossi","kinds":["invoice_line"]}"#,
        r#"{"text":"   "}"#,
        r#"{"limit":10}"#,
    ] {
        assert!(serde_json::from_str::<SearchQuery>(bad).is_err(), "{bad}");
    }
}

#[test]
fn fr_other_05_calendar_query() {
    let range = |from: &str, to: &str| CalendarQuery {
        from: day(from),
        to: day(to),
        kinds: Vec::new(),
        statuses: Vec::new(),
    };
    // 366 days, both ends counted.
    assert_eq!(range("2026-01-01", "2027-01-01").validate(), Ok(()));
    assert_eq!(range("2026-01-01", "2026-01-01").validate(), Ok(()));
    // 367 days.
    assert_eq!(
        range("2026-01-01", "2027-01-02").validate(),
        invalid_request(RequestProblem::DateRange)
    );
    // Backwards.
    assert_eq!(
        range("2026-01-02", "2026-01-01").validate(),
        invalid_request(RequestProblem::DateRange)
    );
    assert_eq!(
        BackendError::InvalidRequest(RequestProblem::DateRange).code(),
        "INVALID_REQUEST"
    );
    assert_eq!(
        BackendError::InvalidRequest(RequestProblem::DateRange).reason_code(),
        Some("DATE_RANGE")
    );
    // A leap year still holds 366 days.
    assert_eq!(range("2028-01-01", "2028-12-31").validate(), Ok(()));
    assert_eq!(
        range("2028-01-01", "2029-01-01").validate(),
        invalid_request(RequestProblem::DateRange)
    );
}

#[test]
fn fr_other_05_calendar_query_wire_shape() {
    let parsed: CalendarQuery = serde_json::from_str(
        r#"{"from":"2026-01-01","to":"2026-01-31","kinds":["invoice_due","reminder"],"statuses":["overdue"]}"#,
    )
    .expect("a calendar query");
    assert_eq!(
        parsed.kinds,
        [CalendarKind::InvoiceDue, CalendarKind::Reminder]
    );
    assert_eq!(parsed.statuses, [CalendarStatus::Overdue]);
    assert!(
        serde_json::from_str::<CalendarQuery>(r#"{"from":"2026-01-01","to":"2026-01-31","x":1}"#)
            .is_err()
    );
}

#[test]
fn fr_other_05_reminder_save_pairs_id_and_revision() {
    let new = |body: &str| -> SaveReminder {
        serde_json::from_str(&format!(
            r#"{{"subject":{{"kind":"job","id":"{id}","code":null,"number":null}},"due_at":"2026-03-01T09:00:00.000Z"{body}}}"#,
            id = "0".repeat(32)
        ))
        .expect("a reminder")
    };
    assert_eq!(new("").validate(), Ok(()));
    assert_eq!(new(r#","note":"call back""#).validate(), Ok(()));
    let long = format!(r#","note":"{}""#, "x".repeat(2_001));
    assert!(new(&long).validate().is_err());
    // An id without its revision, or the reverse, is not a save.
    let id = format!(r#","id":"{}""#, "1".repeat(32));
    assert!(new(&id).validate().is_err());
    assert!(new(r#","expected_revision":3"#).validate().is_err());
    assert_eq!(
        new(&format!(r#"{id},"expected_revision":3"#)).validate(),
        Ok(())
    );
}

#[test]
fn fr_other_03_time_correction_request() {
    let correction = |seconds: u64, reason: &str| CorrectTimeEntry {
        entry: serde_json::from_str(&format!("\"{}\"", "2".repeat(32))).expect("an id"),
        seconds,
        reason: reason.into(),
        expected_revision: 1,
        execution: wl_backend_api::Execution::DryRun,
    };
    assert_eq!(correction(3_600, "Forgot to stop").validate(), Ok(()));
    assert_eq!(correction(0, "Booked twice").validate(), Ok(()));
    for reason in ["", "   "] {
        assert!(correction(60, reason).validate().is_err(), "{reason:?}");
    }
    assert_eq!(correction(60, &"r".repeat(500)).validate(), Ok(()));
    assert!(correction(60, &"r".repeat(501)).validate().is_err());
}

#[test]
fn fr_other_03_error_codes_and_records() {
    for (error, code) in [
        (
            BackendError::SearchIndexRebuilding,
            "SEARCH_INDEX_REBUILDING",
        ),
        (BackendError::TimerActive, "TIMER_ACTIVE"),
        (BackendError::TimerNotActive, "TIMER_NOT_ACTIVE"),
        (
            BackendError::TimerRecoveryRequired,
            "TIMER_RECOVERY_REQUIRED",
        ),
        (BackendError::UnitNotTime, "UNIT_NOT_TIME"),
        (BackendError::SearchQueryInvalid, "SEARCH_QUERY_INVALID"),
    ] {
        assert_eq!(error.code(), code);
        assert_eq!(error.reason_code(), None);
        assert_eq!(error.to_string(), code);
    }
    for (kind, code) in [
        (RecordKind::TimeSession, "time_session"),
        (RecordKind::TimeEntry, "time_entry"),
        (RecordKind::Reminder, "reminder"),
    ] {
        assert_eq!(kind.code(), code);
    }
    assert_eq!(
        serde_json::to_string(&ConsequenceCode::TimeApplied).expect("json"),
        "\"time_applied\""
    );
    assert_eq!(
        serde_json::to_string(&SessionState::RecoveryRequired).expect("json"),
        "\"recovery_required\""
    );
}

/// The traits are object safe: a window and the mock hold them as `dyn`.
#[test]
fn fr_other_06_traits_are_object_safe() {
    fn _search(_: &dyn SearchBackend) {}
    fn _time(_: &dyn TimeBackend) {}
    fn _calendar(_: &dyn CalendarBackend) {}
    fn _dashboard(_: &dyn DashboardBackend) {}
    fn _search_admin(_: &dyn SearchAdmin, _: &CancelToken, _: &dyn ProgressSink) {}
    fn _time_admin(_: &dyn TimeAdmin) {}
}
