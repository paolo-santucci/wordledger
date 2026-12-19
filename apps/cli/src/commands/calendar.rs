//! `calendar`: the dated entries of a range of at most 366 days, which the
//! backend checks (FR-80).

use wl_backend_api::{CalendarBackend, CalendarKind, CalendarQuery, CalendarStatus, CivilDate};

use crate::args::civil_date;
use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Calendar {
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    from: CivilDate,
    /// Not before the start, and at most 366 days from it, both counted.
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    to: CivilDate,
    /// job_deadline, job_assigned, quote_requested, invoice_due, follow_up or
    /// reminder; repeat for more than one. Without it, every kind.
    #[arg(long = "kind", value_name = "KIND", value_parser = calendar_kind)]
    kinds: Vec<CalendarKind>,
    /// open, overdue or done; repeat for more than one. Without it, every status.
    #[arg(long = "status", value_name = "STATUS", value_parser = calendar_status)]
    statuses: Vec<CalendarStatus>,
}

#[cfg(test)]
impl Calendar {
    pub const OPERATIONS: &[wl_backend_api::OperationId] =
        &[wl_backend_api::OperationId::CalendarRange];
}

fn calendar_kind(text: &str) -> Result<CalendarKind, serde_json::Error> {
    serde_json::from_value(text.into())
}

fn calendar_status(text: &str) -> Result<CalendarStatus, serde_json::Error> {
    serde_json::from_value(text.into())
}

pub fn run<B: CalendarBackend>(backend: &B, calendar: Calendar) -> Result<Reply, Failure> {
    let query = CalendarQuery {
        from: calendar.from,
        to: calendar.to,
        kinds: calendar.kinds,
        statuses: calendar.statuses,
    };
    Reply::of(&backend.calendar(&query)?)
}
