//! The ports of the calendar and its reminders. The clock is
//! `wl_domain::Clock`: the service reads it and never the system time.

use wl_backend_api::{
    CalendarEntry, CalendarQuery, CivilDate, Page, PageRequest, RecordRef, ReminderId,
    ReminderQuery, ReminderState, Result,
};
use wl_domain::UtcTimestamp;

use crate::AuditEntry;

/// What a save replaces in a reminder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderRecord {
    pub subject: RecordRef,
    pub due_at: UtcTimestamp,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredReminder {
    pub id: ReminderId,
    pub revision: i64,
    pub record: ReminderRecord,
    pub state: ReminderState,
    pub notified_at: Option<UtcTimestamp>,
}

/// Reminder persistence. Writes are revision-checked (`REVISION_CONFLICT`) and
/// commit with their audit row.
pub trait ReminderStore: Send + Sync {
    /// `NOT_FOUND` if there is no such reminder.
    fn get(&self, id: ReminderId) -> Result<StoredReminder>;
    fn list(&self, query: &ReminderQuery, page: &PageRequest) -> Result<Page<StoredReminder>>;
    fn insert(
        &self,
        id: ReminderId,
        record: &ReminderRecord,
        audit: AuditEntry,
    ) -> Result<StoredReminder>;
    fn replace(
        &self,
        id: ReminderId,
        expected_revision: i64,
        record: &ReminderRecord,
        audit: AuditEntry,
    ) -> Result<StoredReminder>;
    fn dismiss(
        &self,
        id: ReminderId,
        expected_revision: i64,
        audit: AuditEntry,
    ) -> Result<StoredReminder>;
    /// Pending reminders due at `now` or before that the desktop was not told
    /// about, oldest first, at most `limit`.
    fn due(&self, now: UtcTimestamp, limit: u32) -> Result<Vec<StoredReminder>>;
    /// Records that the desktop was told. `true` the first time only, so a
    /// second tick sends nothing.
    fn mark_notified(&self, id: ReminderId, at: UtcTimestamp) -> Result<bool>;
}

/// Reads the dated records: jobs, quotes, invoices and follow-ups.
pub trait CalendarSource: Send + Sync {
    /// The entries of the query in date order, with their status as of `as_of`.
    /// More than `limit` entries are not returned: the service reports it.
    fn dated(
        &self,
        query: &CalendarQuery,
        as_of: CivilDate,
        limit: usize,
    ) -> Result<Vec<CalendarEntry>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyOutcome {
    Delivered,
    /// The desktop cannot show a notification; the in-app flag remains.
    Unavailable,
}

/// Tells the desktop that a reminder is due.
pub trait ReminderNotifier: Send + Sync {
    fn notify(&self, reminder: &StoredReminder) -> Result<NotifyOutcome>;
}
