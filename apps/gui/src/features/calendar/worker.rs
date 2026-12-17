//! The calendar and reminder requests, run on the worker thread.

use wl_backend_api::{
    BackendError, CalendarBackend, CalendarEntry, CalendarQuery, CivilDate, FinanceBackend,
    ReminderId, ReminderQuery, ReminderState, ReminderView, SaveReminder, UtcTimestamp,
};

use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Today,
    /// The entries of a span; the status filter is applied to what comes back.
    Range(CalendarQuery),
    /// Every pending reminder.
    Reminders,
    /// The pending reminders due by the end of the backend's today: the tick of
    /// 60 seconds. The window has no clock of its own (the system time is read in
    /// the platform crate only), so the day is the backend's and not the minute.
    Due,
    Save(SaveReminder),
    /// The reminder at the revision last read.
    Dismiss(ReminderId, i64),
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Today(CivilDate),
    Range(Vec<CalendarEntry>),
    Reminders(Vec<ReminderView>),
    Due(Vec<ReminderView>),
    Saved,
    Dismissed(ReminderId),
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    matches!(
        request,
        Request::Today | Request::Range(_) | Request::Reminders | Request::Due
    )
}

fn pending(due_before: Option<UtcTimestamp>) -> ReminderQuery {
    ReminderQuery {
        due_before,
        state: Some(ReminderState::Pending),
    }
}

/// The last millisecond of a day.
fn end_of(day: CivilDate) -> Result<UtcTimestamp, Failure> {
    UtcTimestamp::parse_rfc3339(&format!("{day}T23:59:59.999Z"))
        .map_err(|_| Failure::Backend(BackendError::InvalidValue))
}

pub fn handle(
    backend: &(impl CalendarBackend + FinanceBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Today => Reply::Today(backend.finance_today()?),
        Request::Range(query) => Reply::Range(backend.calendar(&query)?),
        Request::Reminders => {
            let query = pending(None);
            Reply::Reminders(all_rows(|page| backend.list_reminders(&query, page))?)
        }
        Request::Due => {
            let query = pending(Some(end_of(backend.finance_today()?)?));
            Reply::Due(all_rows(|page| backend.list_reminders(&query, page))?)
        }
        Request::Save(reminder) => {
            backend.save_reminder(&reminder)?;
            Reply::Saved
        }
        Request::Dismiss(id, revision) => {
            backend.dismiss_reminder(id, revision)?;
            Reply::Dismissed(id)
        }
    })
}
