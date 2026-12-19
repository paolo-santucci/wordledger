//! The account and report reads, and the export, run on the worker thread.
//! Every figure is the one the backend sent; nothing here computes one.

use std::path::PathBuf;

use wl_backend_api::{
    AccountEntry, AccountQuery, CivilDate, ClientAccountView, ClientId, ClientQuery, CrmBackend,
    Cursor, ExportRequest, ExportSaved, FinanceBackend, FinanceSettingsAdmin, FinancialSummaryView,
    Page, PageRequest, RealizedFxRow, SummaryQuery, ValuationQuery, ValuationView,
};

use crate::messages::Failure;

/// What the views ask for. Only `Export` writes, and only a file.
#[derive(Debug)]
pub enum Request {
    Today,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Account(AccountQuery),
    Activity {
        query: AccountQuery,
        cursor: Option<Cursor>,
    },
    Summary(SummaryQuery),
    Realized {
        query: SummaryQuery,
        cursor: Option<Cursor>,
    },
    Valuation(ValuationQuery),
    /// The report and the absolute path the owner chose.
    Export(ExportRequest, PathBuf),
}

/// What the backend answered.
pub enum Reply {
    Today(CivilDate),
    /// Clients as identifier, name and code.
    Clients(Page<(ClientId, String, String)>),
    Account(Box<ClientAccountView>),
    Activity(Page<AccountEntry>),
    Summary(Box<FinancialSummaryView>),
    Realized(Page<RealizedFxRow>),
    Valuation(Box<ValuationView>),
    Exported(ExportSaved),
}

fn page_after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend),
    owner: &impl FinanceSettingsAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Today => Reply::Today(backend.finance_today()?),
        Request::Clients { search, cursor } => {
            let query = ClientQuery {
                search: Some(search).filter(|text| !text.is_empty()),
                ..ClientQuery::default()
            };
            let page = backend.list_clients(&query, &page_after(cursor))?;
            let rows = page.rows.into_iter();
            Reply::Clients(Page {
                rows: rows.map(|row| (row.id, row.name, row.code)).collect(),
                next: page.next,
                total: None,
            })
        }
        Request::Account(query) => Reply::Account(Box::new(backend.client_account(&query)?)),
        Request::Activity { query, cursor } => {
            Reply::Activity(backend.account_activity(&query, &page_after(cursor))?)
        }
        Request::Summary(query) => Reply::Summary(Box::new(backend.financial_summary(&query)?)),
        Request::Realized { query, cursor } => {
            Reply::Realized(backend.realized_fx(&query, &page_after(cursor))?)
        }
        Request::Valuation(query) => Reply::Valuation(Box::new(backend.valuation(&query)?)),
        Request::Export(request, destination) => {
            Reply::Exported(owner.save_export(&request, &destination)?)
        }
    })
}
