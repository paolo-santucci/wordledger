//! The calendar, reminder and dashboard operations of the mock. The mock holds
//! no dated record: a method checks the shared contract (the date range, the
//! page, a known reminder and its revision) and answers what a test queued,
//! else `UNSUPPORTED`.

use super::*;

impl CalendarBackend for MockBackend {
    fn calendar(&self, q: &CalendarQuery) -> Result<Vec<CalendarEntry>> {
        q.validate()?;
        self.scripted("calendar", &(q,))
    }

    fn list_reminders(&self, q: &ReminderQuery, p: &PageRequest) -> Result<Page<ReminderView>> {
        self.scripted_page("list_reminders", p, &(q, p))
    }

    fn save_reminder(&self, req: &SaveReminder) -> Result<ReminderView> {
        req.validate()?;
        if let (Some(id), Some(revision)) = (req.id, req.expected_revision) {
            self.at_revision(id.0, revision)?;
        }
        self.scripted("save_reminder", &(req,))
    }

    by_revision! {
        fn dismiss_reminder(id: ReminderId, expected_revision: i64) -> ReminderView;
    }
}

impl DashboardBackend for MockBackend {
    scripted! {
        fn dashboard() -> DashboardView;
    }
}
