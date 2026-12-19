//! The dashboard over the local profile (FR-81).
//!
//! Every card is read from the use case that owns its figure, at one business
//! date: the job counts from the job list, the overdue count from the invoice
//! list, the outstanding money from the client accounts, the revenue from the
//! finance summary, the reminders from the calendar service. Only the
//! per-currency sum of the account balances is made here, with the domain's
//! exact money. The dashboard computes nothing of its own, so it
//! cannot show a figure the finance views would not. The use cases run under
//! the graphical interface's gate, after the access check of
//! `dashboard.get` itself: a caller who may read the dashboard needs no grant
//! on the lists it is made of.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use wl_application::dashboard::{DashboardReads, DashboardService};
use wl_application::finance::{accounts, invoices, reports};
use wl_application::{LocalCalendar, work};
use wl_backend_api::{
    AccountQuery, Amount, CivilDate, ClientId, DashboardView, InvoiceQuery, JobQuery,
    MAX_PAGE_SIZE, OperationId, Page, PageRequest, ReminderQuery, ReminderState, Result,
    SummaryQuery,
};
use wl_domain::{Clock, CurrencyTable, Money, WorkStatus};
use wl_persistence::SqliteLocalCalendar;

use super::{Runner, calendar, internal_runner};
use crate::{LocalBackend, SharedClock};

pub(super) fn dashboard(backend: &LocalBackend) -> Result<DashboardView> {
    backend.precheck(OperationId::DashboardGet)?;
    let clock = SharedClock(Arc::clone(&backend.clock));
    let as_of = SqliteLocalCalendar.local_date(clock.now())?;
    DashboardService::new(&Reads { backend }).get(as_of)
}

struct Reads<'a> {
    backend: &'a LocalBackend,
}

impl Reads<'_> {
    fn open_jobs_between(&self, from: Option<CivilDate>, to: Option<CivilDate>) -> Result<u64> {
        let run = internal_runner(self.backend)?;
        let query = JobQuery {
            status: Some(WorkStatus::Open),
            date: (from.is_some() || to.is_some()).then_some(wl_backend_api::DateRange {
                field: wl_backend_api::JobDateField::DeadlineAt,
                from,
                to,
            }),
            ..JobQuery::default()
        };
        // The job list counts its whole result, so one row is all it reads.
        counted(1, |page| work::list_jobs(&run, &query, page))
    }
}

impl DashboardReads for Reads<'_> {
    fn open_jobs(&self) -> Result<u64> {
        self.open_jobs_between(None, None)
    }

    fn jobs_due_between(&self, from: CivilDate, to: CivilDate) -> Result<u64> {
        self.open_jobs_between(Some(from), Some(to))
    }

    fn overdue_invoices(&self, _as_of: CivilDate) -> Result<u64> {
        let run = internal_runner(self.backend)?;
        let query = InvoiceQuery {
            overdue_only: true,
            ..InvoiceQuery::default()
        };
        // Overdue is known per invoice, so the list cannot count it ahead.
        counted(MAX_PAGE_SIZE, |page| invoices::list(&run, &query, page))
    }

    /// What each client's account shows as open receivable, added up per
    /// currency. The valuation reports only the foreign positions, so it
    /// cannot stand for the base currency; the account of each client who has
    /// an invoice is the figure every currency has.
    fn outstanding(&self, as_of: CivilDate) -> Result<Vec<Amount>> {
        let run = internal_runner(self.backend)?;
        let mut totals: BTreeMap<String, Money> = BTreeMap::new();
        for client in invoiced_clients(&run)? {
            let query = AccountQuery {
                client,
                as_of: Some(as_of),
            };
            for balance in accounts::client_account(&run, &query)?.balances {
                let currency = CurrencyTable::builtin().get(&balance.currency)?;
                let open = Money::parse(currency, &balance.open_receivable.amount)?;
                let sum = totals
                    .entry(balance.currency)
                    .or_insert(Money::zero(currency));
                *sum = sum.checked_add(open)?;
            }
        }
        Ok(totals
            .into_iter()
            .map(|(currency, money)| Amount {
                currency,
                amount: money.to_canonical_string(),
            })
            .filter(|amount| !is_zero(amount))
            .collect())
    }

    fn revenue_in_year(&self, year: i32) -> Result<Vec<Amount>> {
        let run = internal_runner(self.backend)?;
        let bound = |month, day| {
            CivilDate::new(year, month, day).map_err(|_| wl_backend_api::BackendError::InvalidValue)
        };
        let query = SummaryQuery {
            from: bound(1, 1)?,
            to: bound(12, 31)?,
            client: None,
        };
        let summary = reports::summary(&run, &query)?;
        Ok(summary
            .net_turnover
            .by_currency
            .into_iter()
            .filter(|amount| !is_zero(amount))
            .collect())
    }

    fn upcoming_reminders(
        &self,
        as_of: CivilDate,
        limit: u32,
    ) -> Result<Vec<wl_backend_api::ReminderView>> {
        let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
        let query = ReminderQuery {
            due_before: None,
            state: Some(ReminderState::Pending),
        };
        let mut page = PageRequest {
            limit: Some(MAX_PAGE_SIZE),
            cursor: None,
        };
        let mut upcoming = Vec::new();
        loop {
            let found = calendar::serving(
                self.backend,
                OperationId::DashboardGet,
                &calendar::NoNotification,
                |service| service.list_reminders(&query, &page),
            )?;
            for reminder in found.rows {
                // Listed by time, so what is before the day is skipped, not
                // what follows.
                if SqliteLocalCalendar.local_date(reminder.due_at)? >= as_of {
                    upcoming.push(reminder);
                }
                if upcoming.len() >= wanted {
                    return Ok(upcoming);
                }
            }
            match found.next {
                Some(cursor) => page.cursor = Some(cursor),
                None => return Ok(upcoming),
            }
        }
    }
}

/// The clients an invoice was written for, each once.
fn invoiced_clients(run: &Runner) -> Result<Vec<ClientId>> {
    let mut clients = BTreeSet::new();
    let query = InvoiceQuery::default();
    let mut page = PageRequest {
        limit: Some(MAX_PAGE_SIZE),
        cursor: None,
    };
    loop {
        let found = invoices::list(run, &query, &page)?;
        clients.extend(found.rows.iter().map(|row| row.client.0));
        match found.next {
            Some(cursor) => page.cursor = Some(cursor),
            None => return Ok(clients.into_iter().map(ClientId).collect()),
        }
    }
}

/// The rows a list matches: its own count when it keeps one, else what its
/// pages hold, `first_page` rows at a time.
fn counted<T>(
    first_page: u16,
    mut fetch: impl FnMut(&PageRequest) -> Result<Page<T>>,
) -> Result<u64> {
    let mut page = PageRequest {
        limit: Some(first_page),
        cursor: None,
    };
    let mut rows = 0_u64;
    loop {
        let found = fetch(&page)?;
        if let Some(total) = found.total {
            return Ok(total);
        }
        rows += u64::try_from(found.rows.len()).unwrap_or(u64::MAX);
        match found.next {
            Some(cursor) => page.cursor = Some(cursor),
            None => return Ok(rows),
        }
    }
}

/// An amount text with no digit other than 0, so a zero total is left out
/// without parsing it.
fn is_zero(amount: &Amount) -> bool {
    !amount.amount.chars().any(|c| matches!(c, '1'..='9'))
}
