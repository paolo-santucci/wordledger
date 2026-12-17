//! The calendar, its reminders and nothing else that is dated (FR-80..FR-83).

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, RecordId, UtcTimestamp};

use crate::{
    BackendError, FieldError, FieldId, FieldReason, Fields, Page, PageRequest, RecordRef,
    RequestProblem, Result,
};

/// Most days one calendar query spans, both ends counted.
pub const MAX_CALENDAR_DAYS: i64 = 366;
/// Most entries one calendar answer holds.
pub const MAX_CALENDAR_ENTRIES: usize = 5_000;
/// Longest reminder note, in characters.
pub const MAX_REMINDER_NOTE_CHARS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReminderId(pub RecordId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarKind {
    JobDeadline,
    JobAssigned,
    QuoteRequested,
    InvoiceDue,
    FollowUp,
    Reminder,
}

/// Where an entry stands today: open, past its day and not done, or done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarStatus {
    Open,
    Overdue,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarQuery {
    pub from: CivilDate,
    /// Not before `from`, and at most 366 days from it, both counted.
    pub to: CivilDate,
    /// Empty means every kind.
    #[serde(default)]
    pub kinds: Vec<CalendarKind>,
    /// Empty means every status.
    #[serde(default)]
    pub statuses: Vec<CalendarStatus>,
}

impl CalendarQuery {
    /// `INVALID_REQUEST` for a range that runs backwards or spans more days
    /// than a view ever asks for.
    pub fn validate(&self) -> Result<()> {
        let last_allowed = self.from.checked_add_days(MAX_CALENDAR_DAYS - 1);
        match last_allowed {
            Some(last) if self.from <= self.to && self.to <= last => Ok(()),
            _ => Err(BackendError::InvalidRequest(RequestProblem::DateRange)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalendarEntry {
    pub kind: CalendarKind,
    pub record: RecordRef,
    pub on: CivilDate,
    /// The time of day, for the entries that have one.
    pub at: Option<UtcTimestamp>,
    pub title: String,
    pub status: CalendarStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderState {
    Pending,
    Dismissed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReminderView {
    pub id: ReminderId,
    pub revision: i64,
    pub subject: RecordRef,
    pub due_at: UtcTimestamp,
    pub note: Option<String>,
    pub state: ReminderState,
    /// When the desktop was told, if it was.
    pub notified_at: Option<UtcTimestamp>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReminderQuery {
    #[serde(default)]
    pub due_before: Option<UtcTimestamp>,
    #[serde(default)]
    pub state: Option<ReminderState>,
}

/// Create a reminder, or change one: `id` and `expected_revision` go together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveReminder {
    #[serde(default)]
    pub id: Option<ReminderId>,
    #[serde(default)]
    pub expected_revision: Option<i64>,
    pub subject: RecordRef,
    pub due_at: UtcTimestamp,
    #[serde(default)]
    pub note: Option<String>,
}

impl SaveReminder {
    pub fn validate(&self) -> Result<()> {
        if self.id.is_some() != self.expected_revision.is_some() {
            return Err(BackendError::InvalidValue);
        }
        let too_long = self
            .note
            .as_ref()
            .is_some_and(|note| note.chars().count() > MAX_REMINDER_NOTE_CHARS);
        if too_long {
            return Err(BackendError::Validation(FieldError {
                field: FieldId::ReminderNote,
                reason: FieldReason::TooLong,
            }));
        }
        Ok(())
    }
}

impl Fields for SaveReminder {
    fn fields(&self) -> Vec<FieldId> {
        crate::reported(
            &[FieldId::ReminderSubject, FieldId::ReminderDueAt],
            &[(self.note.is_some(), FieldId::ReminderNote)],
        )
    }
}

/// `OperationId::CalendarRange`, `ReminderList`, `ReminderSave` and
/// `ReminderDismiss`.
pub trait CalendarBackend {
    /// At most 5 000 entries; more is `INVALID_REQUEST`.
    fn calendar(&self, q: &CalendarQuery) -> Result<Vec<CalendarEntry>>;
    fn list_reminders(&self, q: &ReminderQuery, p: &PageRequest) -> Result<Page<ReminderView>>;
    fn save_reminder(&self, req: &SaveReminder) -> Result<ReminderView>;
    fn dismiss_reminder(&self, id: ReminderId, expected_revision: i64) -> Result<ReminderView>;
}
