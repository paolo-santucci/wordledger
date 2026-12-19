//! The calendar and its reminders over the local profile (FR-80..FR-83).
//!
//! Every operation turns an external caller the policy refuses away first, then
//! runs the application's `CalendarService` over the profile's store with the
//! dataset held shared, like the other owner-side stores. The reminders are
//! stored in the dataset, so the notifier is a port the caller injects:
//! `GuiBackend::tick_reminders` takes the one the desktop provides, and every
//! other operation tells nobody.

use std::sync::Arc;

use wl_application::calendar::{
    CalendarService, NotifyOutcome, ReminderNotifier, StoredReminder, Tick,
};
use wl_application::{LockKind, ProfileLock};
use wl_backend_api::{
    CalendarEntry, CalendarQuery, OperationId, Page, PageRequest, ReminderId, ReminderQuery,
    ReminderView, Result, SaveReminder,
};
use wl_persistence::SqliteLocalCalendar;
use wl_platform::RandomIdSource;

use crate::{GuiBackend, LocalBackend, SharedClock};

/// The notifier of every operation that is not a tick: nothing is shown, and
/// nothing is recorded as shown.
pub(super) struct NoNotification;

impl ReminderNotifier for NoNotification {
    fn notify(&self, _: &StoredReminder) -> Result<NotifyOutcome> {
        Ok(NotifyOutcome::Unavailable)
    }
}

/// Runs `action` as `operation` with the dataset held shared, over the calendar
/// service composed for this backend and telling `notifier` what is due.
pub(super) fn serving<T>(
    backend: &LocalBackend,
    operation: OperationId,
    notifier: &dyn ReminderNotifier,
    action: impl FnOnce(&CalendarService<'_>) -> Result<T>,
) -> Result<T> {
    backend.precheck(operation)?;
    let _held = backend.locks()?.acquire(LockKind::DatasetShared)?;
    let store = backend.store();
    let clock = SharedClock(Arc::clone(&backend.clock));
    action(&CalendarService {
        reminders: &store,
        source: &store,
        notifier,
        local_calendar: &SqliteLocalCalendar,
        clock: &clock,
        ids: &RandomIdSource,
        actor: backend.actor(),
    })
}

pub(super) fn calendar(backend: &LocalBackend, q: &CalendarQuery) -> Result<Vec<CalendarEntry>> {
    serving(backend, OperationId::CalendarRange, &NoNotification, |s| {
        s.range(q)
    })
}

pub(super) fn list_reminders(
    backend: &LocalBackend,
    q: &ReminderQuery,
    p: &PageRequest,
) -> Result<Page<ReminderView>> {
    serving(backend, OperationId::ReminderList, &NoNotification, |s| {
        s.list_reminders(q, p)
    })
}

pub(super) fn save_reminder(backend: &LocalBackend, r: &SaveReminder) -> Result<ReminderView> {
    serving(backend, OperationId::ReminderSave, &NoNotification, |s| {
        s.save(r)
    })
}

pub(super) fn dismiss_reminder(
    backend: &LocalBackend,
    id: ReminderId,
    expected_revision: i64,
) -> Result<ReminderView> {
    serving(
        backend,
        OperationId::ReminderDismiss,
        &NoNotification,
        |s| s.dismiss(id, expected_revision),
    )
}

impl GuiBackend {
    /// Tells `notifier` about each reminder that is due by the clock and that
    /// it was not told about yet, and returns the reminders that are due now.
    /// A notifier that cannot show them leaves them due in the application.
    /// Only the graphical interface owns the desktop, so no external
    /// interface is offered this.
    pub fn tick_reminders(&self, notifier: &dyn ReminderNotifier) -> Result<Tick> {
        serving(self.local(), OperationId::ReminderList, notifier, |s| {
            s.tick()
        })
    }
}
