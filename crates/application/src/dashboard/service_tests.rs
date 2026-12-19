use std::sync::Mutex;

use wl_backend_api::{
    Amount, BackendError, CivilDate, DashboardView, RecordId, RecordKind, RecordRef, ReminderId,
    ReminderState, ReminderView, Result, UtcTimestamp, Widget,
};

use super::{DashboardReads, DashboardService};

fn day(year: i32, month: u8, d: u8) -> CivilDate {
    CivilDate::new(year, month, d).expect("valid fixture date")
}

fn amount(currency: &str, text: &str) -> Amount {
    Amount {
        currency: currency.to_owned(),
        amount: text.to_owned(),
    }
}

/// Answers with fixed figures and records every date it was asked at.
#[derive(Default)]
struct FakeReads {
    outstanding: Vec<Amount>,
    revenue: Vec<Amount>,
    reminders: Vec<ReminderView>,
    fail_outstanding: bool,
    calls: Mutex<Vec<String>>,
}

impl FakeReads {
    fn note(&self, call: String) {
        self.calls.lock().expect("calls lock").push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl DashboardReads for FakeReads {
    fn open_jobs(&self) -> Result<u64> {
        self.note("open_jobs".into());
        Ok(7)
    }

    fn jobs_due_between(&self, from: CivilDate, to: CivilDate) -> Result<u64> {
        self.note(format!("jobs_due_between {from} {to}"));
        Ok(3)
    }

    fn overdue_invoices(&self, as_of: CivilDate) -> Result<u64> {
        self.note(format!("overdue_invoices {as_of}"));
        Ok(2)
    }

    fn outstanding(&self, as_of: CivilDate) -> Result<Vec<Amount>> {
        self.note(format!("outstanding {as_of}"));
        if self.fail_outstanding {
            return Err(BackendError::InvalidValue);
        }
        Ok(self.outstanding.clone())
    }

    fn revenue_in_year(&self, year: i32) -> Result<Vec<Amount>> {
        self.note(format!("revenue_in_year {year}"));
        Ok(self.revenue.clone())
    }

    fn upcoming_reminders(&self, as_of: CivilDate, limit: u32) -> Result<Vec<ReminderView>> {
        self.note(format!("upcoming_reminders {as_of} {limit}"));
        Ok(self.reminders.clone())
    }
}

fn get(reads: &FakeReads, as_of: CivilDate) -> Result<DashboardView> {
    DashboardService::new(reads).get(as_of)
}

#[test]
fn fr_other_01_dashboard_authoritative() {
    let reads = FakeReads {
        outstanding: vec![amount("EUR", "1200.00"), amount("USD", "300.00")],
        revenue: vec![amount("EUR", "5000.50"), amount("USD", "10.00")],
        ..FakeReads::default()
    };
    let view = get(&reads, day(2026, 12, 16)).expect("dashboard");

    assert_eq!(view.as_of, day(2026, 12, 16));
    assert_eq!(
        view.widgets[3],
        Widget::Outstanding {
            totals: vec![amount("EUR", "1200.00"), amount("USD", "300.00")]
        }
    );
    assert_eq!(
        view.widgets[4],
        Widget::RevenueThisYear {
            totals: vec![amount("EUR", "5000.50"), amount("USD", "10.00")]
        }
    );
}

#[test]
fn fr_other_01_dashboard_widget_order_and_counts() {
    let view = get(&FakeReads::default(), day(2026, 12, 16)).expect("dashboard");
    assert_eq!(
        view.widgets,
        vec![
            Widget::OpenJobs { count: 7 },
            Widget::DueThisWeek { count: 3 },
            Widget::OverdueInvoices { count: 2 },
            Widget::Outstanding { totals: vec![] },
            Widget::RevenueThisYear { totals: vec![] },
            Widget::UpcomingReminders { reminders: vec![] },
        ]
    );
}

#[test]
fn fr_other_01_dashboard_uses_the_injected_as_of_date() {
    let reads = FakeReads::default();
    get(&reads, day(2026, 12, 30)).expect("dashboard");
    assert_eq!(
        reads.calls(),
        vec![
            "open_jobs",
            "jobs_due_between 2026-12-30 2027-01-05",
            "overdue_invoices 2026-12-30",
            "outstanding 2026-12-30",
            "revenue_in_year 2026",
            "upcoming_reminders 2026-12-30 5",
        ]
    );
}

#[test]
fn fr_other_01_dashboard_passes_reminders_through() {
    let reminder = ReminderView {
        id: ReminderId(RecordId::from_bytes([1; 16])),
        revision: 1,
        subject: RecordRef {
            kind: RecordKind::Project,
            id: RecordId::from_bytes([2; 16]),
            code: None,
            number: None,
        },
        due_at: UtcTimestamp::from_unix_millis(1_797_000_000_000).expect("timestamp"),
        note: Some("call".into()),
        state: ReminderState::Pending,
        notified_at: None,
    };
    let reads = FakeReads {
        reminders: vec![reminder.clone()],
        ..FakeReads::default()
    };
    let view = get(&reads, day(2026, 12, 16)).expect("dashboard");
    assert_eq!(
        view.widgets[5],
        Widget::UpcomingReminders {
            reminders: vec![reminder]
        }
    );
}

#[test]
fn fr_other_01_dashboard_failure_of_one_read_fails_the_dashboard() {
    let reads = FakeReads {
        fail_outstanding: true,
        ..FakeReads::default()
    };
    let error = get(&reads, day(2026, 12, 16)).expect_err("no zero in place of a failed figure");
    assert_eq!(error, BackendError::InvalidValue);
}

#[test]
fn fr_other_01_dashboard_week_past_the_last_supported_day_is_refused() {
    let error = get(&FakeReads::default(), day(9999, 12, 30)).expect_err("out of range");
    assert!(matches!(error, BackendError::InvalidRequest(_)));
}

#[test]
fn fr_other_01_dashboard_service_performs_no_arithmetic_on_money() {
    let source = include_str!("service.rs");
    for token in [
        "Decimal",
        "Money",
        "Quantity",
        ".sum",
        "fold(",
        "checked_add(",
        "checked_mul",
        " + ",
        " * ",
        "parse::<",
        "+=",
    ] {
        assert!(
            !source.contains(token),
            "service.rs must not contain {token:?}"
        );
    }
}
