//! The calendar and its reminders through the composed backends over a real
//! store and an injected clock (FR-59, FR-80..FR-84): what a month holds, the
//! record an entry names, when a reminder is due, what the notifier is told and
//! what an interface that may only read is refused. Synthetic data only.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{
    env,
    sync::{Arc, Mutex},
};

use profile::{Profile, isolated};
use wl_application::calendar::{NotifyOutcome, ReminderNotifier, StoredReminder, TickOutcome};
use wl_backend_api::{
    AccessMode, BackendError, CalendarBackend, CalendarEntry, CalendarKind, CalendarQuery,
    CalendarStatus, CancelToken, CivilDate, CivilDateTime, ClientId, CrmBackend, Execution,
    ExternalInterface, FinanceBackend, InvoiceDetail, IssueInvoice, ItemPricing, JobView,
    NewClient, NewHistoryEntry, NewInvoiceDraft, NewJob, Outcome, PageRequest, PartyKind,
    PricingMode, RateChoice, RateInput, RecordKind, ReminderId, ReminderQuery, ReminderState,
    ReminderView, RequestProblem, Result, SaveReminder, WorkBackend,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_domain::{Clock, FixedClock, HistoryKind, RecordId, UtcTimestamp};

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// The owner's backend over the profile of this test, reading `clock`.
fn owner(_profile: &Profile, clock: &Arc<FixedClock>) -> GuiBackend {
    let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).expect("a test profile");
    let clock: Arc<dyn Clock> = Arc::clone(clock) as Arc<dyn Clock>;
    GuiBackend::open_profile(&name).unwrap().with_clock(clock)
}

fn client(gui: &GuiBackend) -> ClientId {
    let request = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic".into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&request, None).unwrap().id
}

fn job(gui: &GuiBackend, client: ClientId, deadline: Option<&str>) -> JobView {
    job_in(gui, client, "EUR", "100.00", deadline)
}

fn job_in(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    amount: &str,
    deadline: Option<&str>,
) -> JobView {
    let request = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some(currency.into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(amount.into()),
        },
        assigned_at: None,
        deadline_at: deadline.map(|text| CivilDateTime::parse(text).unwrap()),
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    gui.create_job(&request, None).unwrap()
}

fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let plan = match run(Execution::DryRun) {
        Ok(Outcome::Planned(plan)) => plan,
        other => panic!("no plan: {other:?}"),
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

/// An issued invoice of one completed flat job of `amount`. `rate` is given
/// for a currency other than the base one.
fn issued(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    amount: &str,
    dates: (&str, &str),
    rate: Option<&str>,
) -> InvoiceDetail {
    let created = job_in(gui, client, currency, amount, None);
    let completed = CivilDateTime::parse("2026-11-30T09:00").unwrap();
    gui.complete_job(created.id, created.revision, completed)
        .unwrap();
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs: vec![created.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        issue_on: day(dates.0),
        due_on: Some(day(dates.1)),
        rate: rate.map(|rate| RateInput {
            rate: rate.into(),
            rate_on: day(dates.0),
            catalogue_rate: None,
        }),
        document: profile::issuing::options(),
    };
    confirmed(|execution| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            execution,
            &CancelToken::default(),
        )
    })
}

fn month() -> CalendarQuery {
    CalendarQuery {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
        kinds: Vec::new(),
        statuses: Vec::new(),
    }
}

fn kinds(entries: &[CalendarEntry]) -> Vec<CalendarKind> {
    let mut kinds: Vec<_> = entries.iter().map(|entry| entry.kind).collect();
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    kinds
}

fn reminder_for(subject: &wl_backend_api::RecordRef, due: &str) -> SaveReminder {
    SaveReminder {
        id: None,
        expected_revision: None,
        subject: subject.clone(),
        due_at: at(due),
        note: Some("Call the client".into()),
    }
}

/// Records whom the desktop was told about, and answers as it was told to.
struct Desktop {
    answer: NotifyOutcome,
    told: Mutex<Vec<ReminderId>>,
}

impl Desktop {
    fn answering(answer: NotifyOutcome) -> Self {
        Self {
            answer,
            told: Mutex::default(),
        }
    }

    fn told(&self) -> usize {
        self.told.lock().unwrap().len()
    }
}

impl ReminderNotifier for Desktop {
    fn notify(&self, reminder: &StoredReminder) -> Result<NotifyOutcome> {
        self.told.lock().unwrap().push(reminder.id);
        Ok(self.answer)
    }
}

fn due_ids(gui: &GuiBackend, now: &str) -> Vec<ReminderView> {
    let query = ReminderQuery {
        due_before: Some(at(now)),
        state: Some(ReminderState::Pending),
    };
    gui.list_reminders(&query, &PageRequest::default())
        .unwrap()
        .rows
}

/// FR-80, FR-81, FR-84: a job with a deadline, an invoice due the same day and
/// a follow-up are three entries of the month, each naming its record; a
/// reminder saved for the job is due at its time and not before, and dismissing
/// it takes it out of what is due.
#[test]
fn fr_other_05_real_store() {
    isolated("fr_other_05_real_store", |profile| {
        let clock = Arc::new(FixedClock::new(at("2026-12-01T08:00:00.000Z")));
        let gui = owner(profile, &clock);
        let client = client(&gui);
        let open = job(&gui, client, Some("2026-12-10T09:00"));
        let invoice = issued(
            &gui,
            client,
            "EUR",
            "100.00",
            ("2026-12-01", "2026-12-10"),
            None,
        );
        let follow_up = gui
            .create_history_entry(
                &NewHistoryEntry {
                    client,
                    kind: HistoryKind::FollowUp,
                    occurred_on: day("2026-12-01"),
                    text: "Ask about the brief".into(),
                    due_on: Some(day("2026-12-10")),
                },
                None,
            )
            .unwrap();

        let entries = gui.calendar(&month()).unwrap();
        assert_eq!(
            kinds(&entries),
            [
                CalendarKind::FollowUp,
                CalendarKind::InvoiceDue,
                CalendarKind::JobDeadline
            ]
        );
        assert!(entries.iter().all(|entry| entry.on == day("2026-12-10")));
        assert!(
            entries
                .iter()
                .all(|entry| entry.status == CalendarStatus::Open)
        );
        let named = |kind| {
            entries
                .iter()
                .find(|entry| entry.kind == kind)
                .unwrap()
                .record
                .clone()
        };
        let job_entry = named(CalendarKind::JobDeadline);
        assert_eq!((job_entry.kind, job_entry.id), (RecordKind::Job, open.id.0));
        let invoice_entry = named(CalendarKind::InvoiceDue);
        assert_eq!(
            (invoice_entry.kind, invoice_entry.id),
            (RecordKind::Invoice, invoice.id.0)
        );
        let follow_entry = named(CalendarKind::FollowUp);
        assert_eq!(
            (follow_entry.kind, follow_entry.id),
            (RecordKind::HistoryEntry, follow_up.id.0)
        );

        // A reminder is one more dated entry, and it is not a record's own.
        let saved = gui
            .save_reminder(&reminder_for(&job_entry, "2026-12-10T10:00:00.000Z"))
            .unwrap();
        assert_eq!(
            (saved.subject.kind, saved.subject.id),
            (RecordKind::Job, open.id.0)
        );
        assert_eq!(saved.state, ReminderState::Pending);
        assert!(saved.notified_at.is_none());
        assert_eq!(gui.calendar(&month()).unwrap().len(), 4);

        // Not before 10:00, and then until it is dismissed.
        let quiet = Desktop::answering(NotifyOutcome::Unavailable);
        clock.set(at("2026-12-10T09:59:59.999Z"));
        assert!(due_ids(&gui, "2026-12-10T09:59:59.999Z").is_empty());
        let before = gui.tick_reminders(&quiet).unwrap();
        assert!(before.due.is_empty());
        assert_eq!(before.outcome, TickOutcome::Idle);
        assert_eq!(quiet.told(), 0);

        clock.set(at("2026-12-10T10:00:00.000Z"));
        assert_eq!(due_ids(&gui, "2026-12-10T10:00:00.000Z").len(), 1);
        let on_time = gui.tick_reminders(&quiet).unwrap();
        assert_eq!(on_time.due.len(), 1);
        assert_eq!(on_time.due[0].id, saved.id);
        // The desktop could not show it: it stays due in the application.
        assert_eq!(on_time.outcome, TickOutcome::NotifyUnavailable);
        assert_eq!(gui.tick_reminders(&quiet).unwrap().due.len(), 1);

        let dismissed = gui.dismiss_reminder(saved.id, saved.revision).unwrap();
        assert_eq!(dismissed.state, ReminderState::Dismissed);
        assert!(due_ids(&gui, "2026-12-10T10:00:00.000Z").is_empty());
        assert!(gui.tick_reminders(&quiet).unwrap().due.is_empty());
        let after = gui.calendar(&month()).unwrap();
        let entry = after
            .iter()
            .find(|e| e.kind == CalendarKind::Reminder)
            .unwrap();
        assert_eq!(entry.status, CalendarStatus::Done);
    });
}

/// FR-83: a desktop that was told once is not told again; a stale revision
/// does not change a reminder; a reminder attaches only to a record that
/// exists and a range is bounded.
#[test]
fn fr_other_05_notifier_and_rules() {
    isolated("fr_other_05_notifier_and_rules", |profile| {
        let clock = Arc::new(FixedClock::new(at("2026-12-01T08:00:00.000Z")));
        let gui = owner(profile, &clock);
        let open = job(&gui, client(&gui), Some("2026-12-10T09:00"));
        let subject = gui.calendar(&month()).unwrap()[0].record.clone();
        assert_eq!(subject.id, open.id.0);

        let saved = gui
            .save_reminder(&reminder_for(&subject, "2026-12-02T10:00:00.000Z"))
            .unwrap();
        clock.set(at("2026-12-02T10:00:00.000Z"));
        let desktop = Desktop::answering(NotifyOutcome::Delivered);
        let first = gui.tick_reminders(&desktop).unwrap();
        assert_eq!(first.outcome, TickOutcome::Notified(1));
        assert_eq!(desktop.told(), 1);
        assert_eq!(
            gui.tick_reminders(&desktop).unwrap().outcome,
            TickOutcome::Idle
        );
        assert_eq!(desktop.told(), 1);

        // Moving it tells the desktop again, but only with the right revision.
        let moved = SaveReminder {
            id: Some(saved.id),
            expected_revision: Some(saved.revision + 7),
            ..reminder_for(&subject, "2026-12-03T10:00:00.000Z")
        };
        assert_eq!(gui.save_reminder(&moved), Err(BackendError::Conflict));

        // The record must exist.
        let mut missing = subject.clone();
        missing.id = RecordId::from_bytes([7; 16]);
        assert_eq!(
            gui.save_reminder(&reminder_for(&missing, "2026-12-03T10:00:00.000Z")),
            Err(BackendError::NotFound)
        );

        let backwards = CalendarQuery {
            from: day("2026-12-31"),
            to: day("2026-12-01"),
            ..month()
        };
        assert_eq!(
            gui.calendar(&backwards),
            Err(BackendError::InvalidRequest(RequestProblem::DateRange))
        );
    });
}

/// FR-82: Read-only may read the calendar and the reminders, not change them.
#[test]
fn fr_other_05_access() {
    isolated("fr_other_05_access", |profile| {
        let gui = &profile.gui;
        let open = job(gui, client(gui), Some("2026-12-10T09:00"));
        let subject = gui.calendar(&month()).unwrap()[0].record.clone();
        assert_eq!(subject.id, open.id.0);
        let saved = gui
            .save_reminder(&reminder_for(&subject, "2026-12-10T10:00:00.000Z"))
            .unwrap();

        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadOnly);
        let mcp = LocalBackend::mcp().unwrap();
        assert_eq!(mcp.calendar(&month()).unwrap().len(), 2);
        let listed = mcp
            .list_reminders(&ReminderQuery::default(), &PageRequest::default())
            .unwrap();
        assert_eq!(listed.rows.len(), 1);
        assert_eq!(
            mcp.save_reminder(&reminder_for(&subject, "2026-12-11T10:00:00.000Z")),
            Err(BackendError::AccessDenied)
        );
        assert_eq!(
            mcp.dismiss_reminder(saved.id, saved.revision),
            Err(BackendError::AccessDenied)
        );

        profile.set_mode(ExternalInterface::Mcp, AccessMode::Disabled);
        assert_eq!(mcp.calendar(&month()), Err(BackendError::AccessDenied));
    });
}
