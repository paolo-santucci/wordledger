use std::sync::Mutex;

use wl_backend_api::{
    BackendError, CalendarEntry, CalendarKind, CalendarQuery, CalendarStatus, CivilDate,
    MAX_CALENDAR_ENTRIES, Page, PageRequest, RecordKind, RecordRef, ReminderId, ReminderQuery,
    ReminderState, RequestProblem, Result, SaveReminder,
};
use wl_domain::{FixedClock, IdSource, RecordId, UtcTimestamp};

use super::{
    CalendarService, CalendarSource, NotifyOutcome, ReminderNotifier, ReminderRecord,
    ReminderStore, StoredReminder, TickOutcome,
};
use crate::{AuditActor, AuditEntry, LocalCalendar};

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn job(n: u8) -> RecordRef {
    RecordRef {
        kind: RecordKind::Job,
        id: RecordId::from_bytes([n; 16]),
        code: None,
        number: None,
    }
}

/// Keeps reminders in memory with the rules of the port.
#[derive(Default)]
struct Memory(Mutex<Vec<StoredReminder>>);

impl ReminderStore for Memory {
    fn get(&self, id: ReminderId) -> Result<StoredReminder> {
        let all = self.0.lock().unwrap();
        all.iter()
            .find(|stored| stored.id == id)
            .cloned()
            .ok_or(BackendError::NotFound)
    }
    fn list(&self, _: &ReminderQuery, _: &PageRequest) -> Result<Page<StoredReminder>> {
        Ok(Page {
            rows: self.0.lock().unwrap().clone(),
            next: None,
            total: None,
        })
    }
    fn insert(
        &self,
        id: ReminderId,
        record: &ReminderRecord,
        _: AuditEntry,
    ) -> Result<StoredReminder> {
        let stored = StoredReminder {
            id,
            revision: 0,
            record: record.clone(),
            state: ReminderState::Pending,
            notified_at: None,
        };
        self.0.lock().unwrap().push(stored.clone());
        Ok(stored)
    }
    fn replace(
        &self,
        id: ReminderId,
        expected_revision: i64,
        record: &ReminderRecord,
        _: AuditEntry,
    ) -> Result<StoredReminder> {
        let mut all = self.0.lock().unwrap();
        let stored = all
            .iter_mut()
            .find(|stored| stored.id == id)
            .ok_or(BackendError::NotFound)?;
        if stored.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        stored.revision += 1;
        stored.record = record.clone();
        Ok(stored.clone())
    }
    fn dismiss(
        &self,
        id: ReminderId,
        expected_revision: i64,
        _: AuditEntry,
    ) -> Result<StoredReminder> {
        let mut all = self.0.lock().unwrap();
        let stored = all
            .iter_mut()
            .find(|stored| stored.id == id)
            .ok_or(BackendError::NotFound)?;
        if stored.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        stored.revision += 1;
        stored.state = ReminderState::Dismissed;
        Ok(stored.clone())
    }
    fn due(&self, now: UtcTimestamp, limit: u32) -> Result<Vec<StoredReminder>> {
        let all = self.0.lock().unwrap();
        let mut due: Vec<_> = all
            .iter()
            .filter(|s| {
                s.state == ReminderState::Pending
                    && s.record.due_at <= now
                    && s.notified_at.is_none()
            })
            .cloned()
            .collect();
        due.sort_by_key(|s| s.record.due_at);
        due.truncate(limit as usize);
        Ok(due)
    }
    fn mark_notified(&self, id: ReminderId, when: UtcTimestamp) -> Result<bool> {
        let mut all = self.0.lock().unwrap();
        let stored = all
            .iter_mut()
            .find(|stored| stored.id == id)
            .ok_or(BackendError::NotFound)?;
        if stored.notified_at.is_some() {
            return Ok(false);
        }
        stored.notified_at = Some(when);
        Ok(true)
    }
}

/// Answers with one outcome and counts what it was asked to show.
struct Desktop {
    outcome: NotifyOutcome,
    shown: Mutex<Vec<ReminderId>>,
}

impl Desktop {
    fn answering(outcome: NotifyOutcome) -> Self {
        Self {
            outcome,
            shown: Mutex::default(),
        }
    }
    fn shown(&self) -> usize {
        self.shown.lock().unwrap().len()
    }
}

impl ReminderNotifier for Desktop {
    fn notify(&self, reminder: &StoredReminder) -> Result<NotifyOutcome> {
        self.shown.lock().unwrap().push(reminder.id);
        Ok(self.outcome)
    }
}

/// Records what it was asked and answers with fixed entries.
struct Source {
    entries: usize,
    asked: Mutex<Vec<(CivilDate, usize)>>,
}

impl CalendarSource for Source {
    fn dated(
        &self,
        query: &CalendarQuery,
        as_of: CivilDate,
        limit: usize,
    ) -> Result<Vec<CalendarEntry>> {
        self.asked.lock().unwrap().push((as_of, limit));
        let entry = CalendarEntry {
            kind: CalendarKind::JobDeadline,
            record: job(1),
            on: query.from,
            at: None,
            title: "t".into(),
            status: CalendarStatus::Open,
        };
        Ok(vec![entry; self.entries.min(limit)])
    }
}

struct Utc;

impl LocalCalendar for Utc {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate> {
        Ok(at.date())
    }
}

struct Counter(Mutex<u8>);

impl IdSource for Counter {
    fn next_id(&self) -> RecordId {
        let mut next = self.0.lock().unwrap();
        *next += 1;
        RecordId::from_bytes([*next; 16])
    }
}

struct World {
    store: Memory,
    desktop: Desktop,
    source: Source,
    clock: FixedClock,
    ids: Counter,
}

impl World {
    fn new(outcome: NotifyOutcome) -> Self {
        Self {
            store: Memory::default(),
            desktop: Desktop::answering(outcome),
            source: Source {
                entries: 0,
                asked: Mutex::default(),
            },
            clock: FixedClock::new(at("2026-03-10T09:00:00.000Z")),
            ids: Counter(Mutex::new(0)),
        }
    }

    fn service(&self) -> CalendarService<'_> {
        CalendarService {
            reminders: &self.store,
            source: &self.source,
            notifier: &self.desktop,
            local_calendar: &Utc,
            clock: &self.clock,
            ids: &self.ids,
            actor: AuditActor::Gui,
        }
    }

    fn remind_at_ten(&self) -> ReminderId {
        let request = SaveReminder {
            id: None,
            expected_revision: None,
            subject: job(1),
            due_at: at("2026-03-10T10:00:00.000Z"),
            note: Some("call".into()),
        };
        self.service().save(&request).unwrap().id
    }
}

#[test]
fn fr_other_05_due() {
    let world = World::new(NotifyOutcome::Delivered);
    let id = world.remind_at_ten();

    world.clock.set(at("2026-03-10T09:59:59.000Z"));
    let early = world.service().tick().unwrap();
    assert!(early.due.is_empty());
    assert_eq!(early.outcome, TickOutcome::Idle);
    assert_eq!(world.desktop.shown(), 0);

    world.clock.set(at("2026-03-10T10:00:00.000Z"));
    let on_time = world.service().tick().unwrap();
    assert_eq!(
        on_time.due.iter().map(|view| view.id).collect::<Vec<_>>(),
        [id]
    );
    assert_eq!(on_time.outcome, TickOutcome::Notified(1));
    assert_eq!(world.desktop.shown(), 1);

    let again = world.service().tick().unwrap();
    assert_eq!(again.outcome, TickOutcome::Idle);
    assert_eq!(world.desktop.shown(), 1, "notified_at is written once");
    let stored = world.store.get(id).unwrap();
    assert_eq!(stored.notified_at, Some(at("2026-03-10T10:00:00.000Z")));
}

#[test]
fn fr_other_05_due_dismissed_is_never_due() {
    let world = World::new(NotifyOutcome::Delivered);
    let id = world.remind_at_ten();
    let dismissed = world.service().dismiss(id, 0).unwrap();
    assert_eq!(dismissed.state, ReminderState::Dismissed);

    world.clock.set(at("2026-03-11T00:00:00.000Z"));
    let tick = world.service().tick().unwrap();
    assert!(tick.due.is_empty());
    assert_eq!(world.desktop.shown(), 0);
}

#[test]
fn fr_other_05_due_while_closed_is_still_due_once() {
    let world = World::new(NotifyOutcome::Delivered);
    world.remind_at_ten();
    world.clock.set(at("2026-03-12T08:00:00.000Z"));
    assert_eq!(world.service().tick().unwrap().due.len(), 1);
    assert!(world.service().tick().unwrap().due.is_empty());
}

#[test]
fn fr_other_05_notify_unavailable() {
    let world = World::new(NotifyOutcome::Unavailable);
    let id = world.remind_at_ten();
    world.clock.set(at("2026-03-10T10:00:00.000Z"));

    let tick = world.service().tick().unwrap();
    assert_eq!(tick.outcome, TickOutcome::NotifyUnavailable);
    assert_eq!(tick.due.len(), 1, "the in-app flag stays");
    assert_eq!(world.store.get(id).unwrap().notified_at, None);

    let next = world.service().tick().unwrap();
    assert_eq!(next.due.len(), 1, "still shown in the application");
}

#[test]
fn fr_other_05_range_is_bounded_and_dated_by_the_clock() {
    let mut world = World::new(NotifyOutcome::Delivered);
    world.source.entries = 3;
    let query = |from: &str, to: &str| CalendarQuery {
        from: day(from),
        to: day(to),
        kinds: vec![],
        statuses: vec![],
    };

    let year = world
        .service()
        .range(&query("2026-01-01", "2026-12-31"))
        .unwrap();
    assert_eq!(year.len(), 3);
    let asked = world.source.asked.lock().unwrap().clone();
    assert_eq!(asked, [(day("2026-03-10"), MAX_CALENDAR_ENTRIES + 1)]);

    let long = world.service().range(&query("2026-01-01", "2027-01-02"));
    assert_eq!(
        long,
        Err(BackendError::InvalidRequest(RequestProblem::DateRange))
    );
    let backwards = world.service().range(&query("2026-02-01", "2026-01-01"));
    assert_eq!(
        backwards,
        Err(BackendError::InvalidRequest(RequestProblem::DateRange))
    );
}

#[test]
fn fr_other_05_range_refuses_more_than_the_cap() {
    let mut world = World::new(NotifyOutcome::Delivered);
    world.source.entries = MAX_CALENDAR_ENTRIES;
    let query = CalendarQuery {
        from: day("2026-03-01"),
        to: day("2026-03-31"),
        kinds: vec![],
        statuses: vec![],
    };
    assert_eq!(
        world.service().range(&query).unwrap().len(),
        MAX_CALENDAR_ENTRIES
    );

    world.source.entries = MAX_CALENDAR_ENTRIES + 1;
    assert_eq!(
        world.service().range(&query),
        Err(BackendError::InvalidRequest(RequestProblem::DateRange))
    );
}

#[test]
fn fr_other_05_save_checks_the_revision_pair_and_the_subject_kind() {
    let world = World::new(NotifyOutcome::Delivered);
    let lone_id = SaveReminder {
        id: Some(ReminderId(RecordId::from_bytes([9; 16]))),
        expected_revision: None,
        subject: job(1),
        due_at: at("2026-03-10T10:00:00.000Z"),
        note: None,
    };
    assert_eq!(
        world.service().save(&lone_id),
        Err(BackendError::InvalidValue)
    );

    let not_dated = SaveReminder {
        id: None,
        expected_revision: None,
        subject: RecordRef {
            kind: RecordKind::Proposal,
            ..job(1)
        },
        due_at: at("2026-03-10T10:00:00.000Z"),
        note: None,
    };
    assert!(matches!(
        world.service().save(&not_dated),
        Err(BackendError::Validation(_))
    ));

    let id = world.remind_at_ten();
    let stale = SaveReminder {
        id: Some(id),
        expected_revision: Some(5),
        subject: job(1),
        due_at: at("2026-03-10T11:00:00.000Z"),
        note: None,
    };
    assert_eq!(world.service().save(&stale), Err(BackendError::Conflict));
    let moved = SaveReminder {
        expected_revision: Some(0),
        ..stale
    };
    let saved = world.service().save(&moved).unwrap();
    assert_eq!(
        (saved.revision, saved.due_at),
        (1, at("2026-03-10T11:00:00.000Z"))
    );
}
