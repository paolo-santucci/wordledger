//! The dashboard: counts and per-currency totals, read from the same figures
//! as the finance summary (FR-81).

use serde::Serialize;
use wl_domain::CivilDate;

use crate::{Amount, ReminderView, Result};

/// One card of the dashboard. A currency with no amount has no total: the
/// card then holds an empty list, never a zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "widget", rename_all = "snake_case")]
pub enum Widget {
    OpenJobs {
        count: u64,
    },
    DueThisWeek {
        count: u64,
    },
    OverdueInvoices {
        count: u64,
    },
    /// Unpaid, per currency.
    Outstanding {
        totals: Vec<Amount>,
    },
    /// Invoiced this year, per currency.
    RevenueThisYear {
        totals: Vec<Amount>,
    },
    UpcomingReminders {
        reminders: Vec<ReminderView>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DashboardView {
    pub widgets: Vec<Widget>,
    /// The business date every card is read at.
    pub as_of: CivilDate,
}

/// `OperationId::DashboardGet`
pub trait DashboardBackend {
    fn dashboard(&self) -> Result<DashboardView>;
}
