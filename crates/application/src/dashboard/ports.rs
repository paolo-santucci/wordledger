//! The reads behind the dashboard cards. They are the figures the finance
//! views show, not a second computation: an implementation takes them from the
//! same use cases.

use wl_backend_api::{Amount, CivilDate, ReminderView, Result};

pub trait DashboardReads: Send + Sync {
    fn open_jobs(&self) -> Result<u64>;
    /// Open jobs with a deadline from `from` to `to`, both counted.
    fn jobs_due_between(&self, from: CivilDate, to: CivilDate) -> Result<u64>;
    fn overdue_invoices(&self, as_of: CivilDate) -> Result<u64>;
    /// Unpaid, per currency; a currency with nothing unpaid has no entry.
    fn outstanding(&self, as_of: CivilDate) -> Result<Vec<Amount>>;
    /// Invoiced in `year`, per currency; a currency with nothing has no entry.
    fn revenue_in_year(&self, year: i32) -> Result<Vec<Amount>>;
    /// Pending reminders due from `as_of` on, soonest first, at most `limit`.
    fn upcoming_reminders(&self, as_of: CivilDate, limit: u32) -> Result<Vec<ReminderView>>;
}
