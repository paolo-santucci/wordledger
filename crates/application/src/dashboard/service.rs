//! `dashboard.get`: the cards, read from the same use cases the finance
//! views use. The service chooses the dates each read is made at and puts the
//! answers in card order. It computes no figure of its own: every amount is
//! passed through exactly as the read returned it, one entry per currency.

use wl_backend_api::{BackendError, CivilDate, DashboardView, RequestProblem, Result, Widget};

use super::DashboardReads;

/// Days of "this week", the first one being the as-of date.
const WEEK_DAYS_AFTER_TODAY: i64 = 6;
/// Most reminders the card lists.
const UPCOMING_REMINDER_LIMIT: u32 = 5;

pub struct DashboardService<'a> {
    reads: &'a dyn DashboardReads,
}

impl<'a> DashboardService<'a> {
    pub fn new(reads: &'a dyn DashboardReads) -> Self {
        Self { reads }
    }

    /// Every card is read at `as_of`; a failing read fails the dashboard, so
    /// a figure that cannot be known is never shown as zero.
    pub fn get(&self, as_of: CivilDate) -> Result<DashboardView> {
        let week_end = as_of
            .checked_add_days(WEEK_DAYS_AFTER_TODAY)
            .ok_or(BackendError::InvalidRequest(RequestProblem::DateRange))?;
        let widgets = vec![
            Widget::OpenJobs {
                count: self.reads.open_jobs()?,
            },
            Widget::DueThisWeek {
                count: self.reads.jobs_due_between(as_of, week_end)?,
            },
            Widget::OverdueInvoices {
                count: self.reads.overdue_invoices(as_of)?,
            },
            Widget::Outstanding {
                totals: self.reads.outstanding(as_of)?,
            },
            Widget::RevenueThisYear {
                totals: self.reads.revenue_in_year(as_of.year())?,
            },
            Widget::UpcomingReminders {
                reminders: self
                    .reads
                    .upcoming_reminders(as_of, UPCOMING_REMINDER_LIMIT)?,
            },
        ];
        Ok(DashboardView { widgets, as_of })
    }
}
