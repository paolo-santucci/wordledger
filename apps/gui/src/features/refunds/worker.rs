//! The refund calls, run on the worker thread. Nothing here computes a figure.

use std::collections::BTreeMap;

use wl_backend_api::{
    AllocationInput, CashQuery, CashRow, CashView, CivilDate, ClientId, ClientQuery, CreditNoteId,
    CreditNoteQuery, CreditNoteRow, CrmBackend, Cursor, DocumentStatus, Execution, FinanceBackend,
    IdempotencyKey, InvoiceId, NewCashMovement, Outcome, Page, PageRequest, Plan, RecordKind,
    RefundId, Reversal, SettlementId, SettlementKindView, SettlementView,
};

use crate::messages::Failure;

/// A list row with the name of its client.
pub struct Line {
    pub row: CashRow,
    pub client: String,
}

/// The invoice a refunded credit note corrects and what its payments realized,
/// each on its own: the two differences are never added up (FIN-08).
pub struct Original {
    pub credit_note: String,
    pub invoice: String,
    pub payments: Vec<SettlementView>,
}

/// One refund with the invoices behind its credit.
pub struct Record {
    pub view: CashView,
    pub client: String,
    pub originals: Vec<Original>,
}

/// What the views ask for. A definitive write runs as `DryRun` or `Confirm`
/// only.
#[derive(Debug)]
pub enum Request {
    List {
        cursor: Option<Cursor>,
    },
    Record(RefundId),
    Today,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    /// The issued credit notes of a client with something still to refund.
    Credits {
        client: ClientId,
        search: String,
        cursor: Option<Cursor>,
    },
    Pay(Box<NewCashMovement>, IdempotencyKey, Execution),
    Reverse(RefundId, i64, Reversal, Execution),
    /// The revision of a credit note, for the reversal of an allocation on it.
    Revision(CreditNoteId),
    Allocate(
        RefundId,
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
    Record(Box<Record>),
    Today(CivilDate),
    /// Clients as identifier, name and code.
    Clients(Page<(ClientId, String, String)>),
    Credits(Page<CreditNoteRow>),
    Planned(Box<Plan>),
    /// The refund written.
    Saved(RefundId),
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

/// Whether the text of an amount is not zero.
pub fn is_left(amount: &str) -> bool {
    amount.bytes().any(|digit| matches!(digit, b'1'..=b'9'))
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
        Outcome::Applied(view) => Reply::Saved(RefundId(view.row.id.id)),
    }
}

/// A client that cannot be read is named by its identifier.
fn name_of(backend: &impl CrmBackend, id: ClientId) -> String {
    let name = backend.client(id).map(|client| client.name);
    name.unwrap_or_else(|_| id.0.to_string())
}

/// The invoices behind the credit notes a refund was allocated to (V141). What
/// cannot be read is left out; the refund itself is still shown.
fn originals(backend: &impl FinanceBackend, view: &CashView) -> Vec<Original> {
    let mut found = BTreeMap::new();
    let legs = view.settlements.iter().flat_map(|s| &s.legs);
    for leg in legs.filter(|leg| leg.record.kind == RecordKind::CreditNote) {
        let name = leg.record.number.as_ref().or(leg.record.code.as_ref());
        found.insert(
            leg.record.id.to_string(),
            (
                CreditNoteId(leg.record.id),
                name.cloned().unwrap_or_default(),
            ),
        );
    }
    let read = |(id, credit_note): (CreditNoteId, String)| {
        let note = backend.credit_note(id).ok()?;
        let invoice = backend.invoice(InvoiceId(note.row.invoice.id)).ok()?;
        let payments = invoice
            .settlements
            .iter()
            .filter_map(|record| backend.settlement(SettlementId(record.id)).ok())
            .filter(|found| {
                found.kind == SettlementKindView::PaymentAllocation && found.reversal.is_none()
            })
            .collect();
        Some(Original {
            credit_note,
            invoice: invoice.number.unwrap_or(invoice.code),
            payments,
        })
    };
    found.into_values().filter_map(read).collect()
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List { cursor } => {
            let page = backend.list_refunds(&CashQuery::default(), &page_after(cursor))?;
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
        Request::Record(id) => {
            let view = backend.refund(id)?;
            Reply::Record(Box::new(Record {
                client: name_of(backend, view.row.client),
                originals: originals(backend, &view),
                view,
            }))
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
        Request::Credits {
            client,
            search,
            cursor,
        } => {
            let query = CreditNoteQuery {
                client: Some(client),
                status: Some(DocumentStatus::Issued),
            };
            let page = backend.list_credit_notes(&query, &page_after(cursor))?;
            let search = search.to_lowercase();
            let rows = page.rows.into_iter().filter(|row| {
                let open = row.unrefunded.as_ref();
                let name = row.id.number.as_ref().or(row.id.code.as_ref());
                open.is_some_and(|open| is_left(&open.amount))
                    && name.is_some_and(|name| name.to_lowercase().contains(&search))
            });
            Reply::Credits(Page {
                rows: rows.collect(),
                next: page.next,
                total: None,
            })
        }
        Request::Pay(movement, key, execution) => {
            outcome(backend.record_refund(&movement, Some(&key), execution)?)
        }
        Request::Reverse(id, revision, reversal, execution) => {
            outcome(backend.reverse_refund(id, revision, &reversal, execution)?)
        }
        Request::Revision(id) => Reply::Revision(backend.credit_note(id)?.row.revision),
        Request::Allocate(id, revision, allocations, key, execution) => {
            posted(backend.allocate_refund(id, revision, &allocations, Some(&key), execution)?)
        }
        Request::ReverseAllocation(id, revision, reversal, execution) => {
            posted(backend.reverse_settlement(id, revision, &reversal, execution)?)
        }
    })
}
