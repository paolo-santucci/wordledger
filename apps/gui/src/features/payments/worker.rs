//! The payments calls, run on the worker thread.

use std::collections::BTreeMap;

use wl_backend_api::{
    AllocationInput, Amount, CashQuery, CashRow, CashView, CivilDate, ClientId, ClientQuery,
    CrmBackend, Cursor, DocumentStatus, Execution, FinanceBackend, IdempotencyKey, InvoiceId,
    InvoiceQuery, LegacyPaymentId, LegacyPaymentView, NewCashMovement, Outcome, Page, PageRequest,
    PaymentId, Plan, RecordKind, Reversal, SettlementId,
};

use crate::messages::Failure;

/// A payment of either schema; a legacy one has its own read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Payment(PaymentId),
    Legacy(LegacyPaymentId),
}

/// A list row with the name of its client.
pub struct Line {
    pub row: CashRow,
    pub client: String,
}

/// An issued invoice that can be chosen for an allocation.
pub struct Offered {
    pub id: InvoiceId,
    pub name: String,
    pub currency: String,
    pub outstanding: Option<Amount>,
}

pub enum Record {
    Payment(Box<CashView>),
    Legacy(Box<LegacyPaymentView>),
}

/// What the views ask for. A definitive write runs as `DryRun` or `Confirm`
/// only.
#[derive(Debug)]
pub enum Request {
    List {
        cursor: Option<Cursor>,
    },
    Record(Target),
    Today,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Pay(Box<NewCashMovement>, IdempotencyKey, Execution),
    Reverse(PaymentId, i64, Reversal, Execution),
    /// The issued invoices of a client.
    Invoices {
        client: ClientId,
        search: String,
        cursor: Option<Cursor>,
    },
    /// The revision of an invoice, for the reversal of an allocation on it.
    Revision(InvoiceId),
    Allocate(
        PaymentId,
        i64,
        Vec<AllocationInput>,
        IdempotencyKey,
        Execution,
    ),
    ReverseAllocation(SettlementId, i64, Reversal, Execution),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<Line>),
    /// The record and the name of its client.
    Record(Record, String),
    Today(CivilDate),
    /// Clients as identifier, name and code.
    Clients(Page<(ClientId, String, String)>),
    Planned(Box<Plan>),
    /// The payment written.
    Saved(PaymentId),
    Invoices(Page<Offered>),
    Revision(i64),
    /// The allocations or the reversal written.
    Posted,
}

fn page_after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

fn posted<T>(outcome: Outcome<T>) -> Reply {
    match outcome {
        Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
        Outcome::Applied(_) => Reply::Posted,
    }
}

fn outcome(outcome: Outcome<CashView>) -> Reply {
    match outcome {
        Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
        Outcome::Applied(view) => Reply::Saved(PaymentId(view.row.id.id)),
    }
}

/// A client that cannot be read is named by its identifier.
fn name_of(backend: &impl CrmBackend, id: ClientId) -> String {
    let name = backend.client(id).map(|client| client.name);
    name.unwrap_or_else(|_| id.0.to_string())
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List { cursor } => {
            let page = backend.list_payments(&CashQuery::default(), &page_after(cursor))?;
            let mut names = BTreeMap::new();
            let rows = page.rows.into_iter().map(|row| {
                let name = names
                    .entry(row.client.0.to_string())
                    .or_insert_with(|| name_of(backend, row.client));
                Line {
                    client: name.clone(),
                    row,
                }
            });
            Reply::Page(Page {
                rows: rows.collect(),
                next: page.next,
                total: None,
            })
        }
        Request::Record(Target::Payment(id)) => {
            let view = backend.payment(id)?;
            let name = name_of(backend, view.row.client);
            Reply::Record(Record::Payment(Box::new(view)), name)
        }
        Request::Record(Target::Legacy(id)) => {
            let view = backend.legacy_payment(id)?;
            let name = name_of(backend, view.client);
            Reply::Record(Record::Legacy(Box::new(view)), name)
        }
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
        Request::Pay(movement, key, execution) => {
            outcome(backend.record_payment(&movement, Some(&key), execution)?)
        }
        Request::Reverse(id, revision, reversal, execution) => {
            outcome(backend.reverse_payment(id, revision, &reversal, execution)?)
        }
        Request::Invoices {
            client,
            search,
            cursor,
        } => {
            let query = InvoiceQuery {
                client: Some(client),
                status: Some(DocumentStatus::Issued),
                overdue_only: false,
                ..Default::default()
            };
            let page = backend.list_invoices(&query, &page_after(cursor))?;
            let search = search.to_lowercase();
            // A legacy invoice takes no allocation.
            let rows = page
                .rows
                .into_iter()
                .filter(|row| row.id.kind == RecordKind::Invoice)
                .filter_map(|row| {
                    let name = row.id.number.or(row.id.code)?;
                    name.to_lowercase().contains(&search).then_some(Offered {
                        id: InvoiceId(row.id.id),
                        name,
                        currency: row.currency,
                        outstanding: row.outstanding,
                    })
                });
            Reply::Invoices(Page {
                rows: rows.collect(),
                next: page.next,
                total: None,
            })
        }
        Request::Revision(id) => Reply::Revision(backend.invoice(id)?.revision),
        Request::Allocate(id, revision, allocations, key, execution) => {
            posted(backend.allocate_payment(id, revision, &allocations, Some(&key), execution)?)
        }
        Request::ReverseAllocation(id, revision, reversal, execution) => {
            posted(backend.reverse_settlement(id, revision, &reversal, execution)?)
        }
    })
}
