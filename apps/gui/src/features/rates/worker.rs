//! The exchange rate reads and writes, run on the worker thread.

use wl_backend_api::{
    CivilDate, ExchangeRateId, ExchangeRateView, Execution, FinanceBackend, IdempotencyKey,
    NewExchangeRate, Outcome, Plan, RateQuery,
};

use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Today,
    /// Every rate of the filter, superseded ones included.
    List(RateQuery),
    /// A dry run or the confirmation of the plan shown.
    Write {
        write: Write,
        execution: Execution,
    },
}

#[derive(Debug, Clone)]
pub enum Write {
    /// The key names one commit, so that a retry cannot add the rate twice.
    Add(NewExchangeRate, IdempotencyKey),
    /// The old row at the revision last read, and what replaces it.
    Supersede(ExchangeRateId, i64, NewExchangeRate),
}

/// What the backend answered.
pub enum Reply {
    Today(CivilDate),
    Rates(Vec<ExchangeRateView>),
    Planned(Box<Plan>),
    Saved,
}

pub fn handle(backend: &impl FinanceBackend, request: Request) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Today => Reply::Today(backend.finance_today()?),
        // The status of a row needs every row: the catalogue is typed by hand.
        Request::List(query) => Reply::Rates(all_rows(|page| backend.list_rates(&query, page))?),
        Request::Write { write, execution } => {
            let outcome = match write {
                Write::Add(rate, key) => backend.add_rate(&rate, Some(&key), execution)?,
                Write::Supersede(id, revision, rate) => {
                    backend.supersede_rate(id, revision, &rate, execution)?
                }
            };
            match outcome {
                Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
                Outcome::Applied(_) => Reply::Saved,
            }
        }
    })
}
