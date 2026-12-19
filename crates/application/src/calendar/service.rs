//! Range reads, reminders and the due tick (FR-80..FR-84).
//!
//! The service owns the rules: a bounded range, who may be reminded of what, the
//! revision check, one audit row per write, and what "due" means by the injected
//! clock. Stores only store; the desktop is told through a port, and a desktop
//! that cannot show a notification leaves the in-app flag as it was.

use wl_backend_api::{
    BackendError, CalendarEntry, CalendarQuery, FieldError, FieldId, FieldReason,
    MAX_CALENDAR_ENTRIES, OperationId, Page, PageRequest, RecordKind, ReminderId, ReminderQuery,
    ReminderView, RequestProblem, Result, SaveReminder,
};
use wl_domain::{Clock, IdSource};

use super::{
    CalendarSource, NotifyOutcome, ReminderNotifier, ReminderRecord, ReminderStore, StoredReminder,
};
use crate::{AuditAction, AuditActor, AuditEntry, AuditSubject, LocalCalendar};

/// Most due reminders one tick reports or notifies. The rest wait for the next
/// tick, so a long absence cannot flood the desktop.
const TICK_BATCH: u32 = 100;

/// The records a reminder may be attached to: the ones the calendar dates.
const SUBJECTS: [RecordKind; 7] = [
    RecordKind::Client,
    RecordKind::Project,
    RecordKind::Job,
    RecordKind::Quote,
    RecordKind::Invoice,
    RecordKind::LegacyInvoice,
    RecordKind::HistoryEntry,
];

/// What a tick told the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickOutcome {
    /// Nothing was due that the desktop had not been told about.
    Idle,
    /// This many notifications were delivered and recorded.
    Notified(u32),
    /// The desktop cannot show a notification; the reminders stay due in the
    /// application and nothing was recorded as notified.
    NotifyUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tick {
    /// The reminders due now that the desktop has not been told about, oldest
    /// first. With no desktop notification they are the in-app ones.
    pub due: Vec<ReminderView>,
    pub outcome: TickOutcome,
}

pub struct CalendarService<'a> {
    pub reminders: &'a dyn ReminderStore,
    pub source: &'a dyn CalendarSource,
    pub notifier: &'a dyn ReminderNotifier,
    pub local_calendar: &'a dyn LocalCalendar,
    pub clock: &'a dyn Clock,
    pub ids: &'a dyn IdSource,
    pub actor: AuditActor,
}

impl CalendarService<'_> {
    /// The dated entries of the range, in date order. A range that runs
    /// backwards or spans more than 366 days, and an answer of more than 5 000
    /// entries, are `INVALID_REQUEST`: narrow the range or the filters.
    pub fn range(&self, query: &CalendarQuery) -> Result<Vec<CalendarEntry>> {
        query.validate()?;
        let as_of = self.local_calendar.local_date(self.clock.now())?;
        let entries = self.source.dated(query, as_of, MAX_CALENDAR_ENTRIES + 1)?;
        if entries.len() > MAX_CALENDAR_ENTRIES {
            return Err(BackendError::InvalidRequest(RequestProblem::DateRange));
        }
        Ok(entries)
    }

    pub fn list_reminders(
        &self,
        query: &ReminderQuery,
        page: &PageRequest,
    ) -> Result<Page<ReminderView>> {
        let stored = self.reminders.list(query, page)?;
        Ok(Page {
            rows: stored.rows.into_iter().map(view_of).collect(),
            next: stored.next,
            total: stored.total,
        })
    }

    /// Creates a reminder, or moves the one `request.id` names.
    pub fn save(&self, request: &SaveReminder) -> Result<ReminderView> {
        request.validate()?;
        if !SUBJECTS.contains(&request.subject.kind) {
            return Err(BackendError::Validation(FieldError {
                field: FieldId::ReminderSubject,
                reason: FieldReason::Malformed,
            }));
        }
        let record = ReminderRecord {
            subject: request.subject.clone(),
            due_at: request.due_at,
            note: request.note.clone(),
        };
        let stored = match (request.id, request.expected_revision) {
            (None, None) => {
                let id = ReminderId(self.ids.next_id());
                let audit = self.audit(OperationId::ReminderSave, id);
                self.reminders.insert(id, &record, audit)?
            }
            (Some(id), Some(revision)) => {
                let audit = self.audit(OperationId::ReminderSave, id);
                self.reminders.replace(id, revision, &record, audit)?
            }
            _ => return Err(BackendError::InvalidValue),
        };
        Ok(view_of(stored))
    }

    pub fn dismiss(&self, id: ReminderId, expected_revision: i64) -> Result<ReminderView> {
        let audit = self.audit(OperationId::ReminderDismiss, id);
        self.reminders
            .dismiss(id, expected_revision, audit)
            .map(view_of)
    }

    /// Asks which reminders are due by the injected clock, tells the desktop
    /// about each once, and records that it did. A reminder the desktop was told
    /// about is not reported again; one it could not be told about is reported
    /// on every tick, so the application keeps showing it.
    pub fn tick(&self) -> Result<Tick> {
        let now = self.clock.now();
        let due = self.reminders.due(now, TICK_BATCH)?;
        let mut delivered = 0_u32;
        let mut unavailable = false;
        for reminder in &due {
            // A desktop that fails is a desktop that cannot notify: the
            // reminder is still due in the application.
            match self.notifier.notify(reminder) {
                Ok(NotifyOutcome::Delivered) => {
                    if self.reminders.mark_notified(reminder.id, now)? {
                        delivered += 1;
                    }
                }
                Ok(NotifyOutcome::Unavailable) | Err(_) => {
                    unavailable = true;
                    break;
                }
            }
        }
        let outcome = match (unavailable, delivered) {
            (true, _) => TickOutcome::NotifyUnavailable,
            (false, 0) => TickOutcome::Idle,
            (false, count) => TickOutcome::Notified(count),
        };
        Ok(Tick {
            due: due.into_iter().map(view_of).collect(),
            outcome,
        })
    }

    fn audit(&self, operation: OperationId, id: ReminderId) -> AuditEntry {
        AuditEntry {
            subject: Some(AuditSubject {
                kind: RecordKind::Reminder.code(),
                id: id.0,
            }),
            ..AuditEntry::succeeded(
                self.clock.now(),
                self.actor,
                AuditAction::Business(operation),
            )
        }
    }
}

fn view_of(stored: StoredReminder) -> ReminderView {
    ReminderView {
        id: stored.id,
        revision: stored.revision,
        subject: stored.record.subject,
        due_at: stored.record.due_at,
        note: stored.record.note,
        state: stored.state,
        notified_at: stored.notified_at,
    }
}
