//! The credit note calls, run on the worker thread. Nothing here computes a
//! figure: a refusal is only given the facts that explain it.

use std::collections::BTreeMap;

use wl_backend_api::{
    Amount, BackendError, CivilDate, ClientId, CreditNoteId, CreditNotePatch, CreditNoteQuery,
    CreditNoteRow, CreditNoteView, CrmBackend, Cursor, DifferenceKind, DocumentStatus, Execution,
    FinanceBackend, IdempotencyKey, InvoiceDetail, InvoiceId, InvoiceQuery, NewCreditNoteDraft,
    Outcome, Page, PageRequest, Plan, RecordKind, RuleViolation, SettlementId, SettlementKindView,
    SettlementView, VoidDocument,
};

use crate::features::documents::TemplateChoice;
use crate::features::documents::stages::Evidence;
use crate::messages::Failure;

/// A list row with the name of its client.
pub struct Line {
    pub row: CreditNoteRow,
    pub client: String,
}

/// An issued invoice that can be credited.
pub struct Offered {
    pub id: InvoiceId,
    pub name: String,
    pub client: String,
}

/// One credit note with its invoice and what was posted against either.
pub struct Record {
    pub view: CreditNoteView,
    pub invoice: InvoiceDetail,
    pub client: String,
    /// The active refund allocations.
    pub refunds: Vec<SettlementView>,
    /// The payment allocations of the invoice that realized a difference.
    pub payment_fx: Vec<SettlementView>,
}

/// What a refusal is explained with.
pub enum Why {
    /// The credit note to void first.
    Later(String),
    /// Both limits of the invoice.
    Limits {
        outstanding: Amount,
        refundable_capacity: Amount,
    },
}

/// What the views ask for. A definitive write runs as `DryRun` or `Confirm`
/// only.
#[derive(Debug)]
pub enum Request {
    List {
        status: Option<DocumentStatus>,
        cursor: Option<Cursor>,
    },
    Record(CreditNoteId),
    Today,
    Invoices {
        search: String,
        cursor: Option<Cursor>,
    },
    Invoice(InvoiceId),
    Create(Box<NewCreditNoteDraft>, IdempotencyKey),
    /// With the invoice of the draft, to explain a refusal.
    Update(CreditNoteId, i64, InvoiceId, Box<CreditNotePatch>),
    Discard(CreditNoteId, i64),
    /// With the client and the invoice, to find the note to void first.
    Void(
        CreditNoteId,
        i64,
        (ClientId, InvoiceId),
        VoidDocument,
        Execution,
    ),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<Line>),
    Record(Box<Record>),
    Today(CivilDate),
    Invoices(Page<Offered>),
    Invoice(Box<InvoiceDetail>),
    /// The credit note written, at its new revision.
    Saved(CreditNoteId, i64),
    Discarded,
    Planned(Box<Plan>),
    Refused(Failure, Why),
    /// The note issued, at its new revision, with what the backend stored of
    /// its document.
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Issued(CreditNoteId, i64, Box<Evidence>),
    /// The versions the document can be made with.
    Choices(Vec<TemplateChoice>),
}

fn page_after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

fn saved(view: &CreditNoteView) -> Reply {
    Reply::Saved(CreditNoteId(view.row.id.id), view.row.revision)
}

fn outcome(outcome: Outcome<CreditNoteView>) -> Reply {
    match outcome {
        Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
        Outcome::Applied(view) => saved(&view),
    }
}

/// A client that cannot be read is named by its identifier.
fn name_of(backend: &impl CrmBackend, id: ClientId) -> String {
    let name = backend.client(id).map(|client| client.name);
    name.unwrap_or_else(|_| id.0.to_string())
}

fn shown_name(row: &CreditNoteRow) -> String {
    let name = row.id.number.as_ref().or(row.id.code.as_ref());
    name.cloned().unwrap_or_else(|| row.id.id.to_string())
}

/// A refundable excess carries no amounts (OQ-52): the invoice view has both.
fn limits(backend: &impl FinanceBackend, error: BackendError, invoice: InvoiceId) -> Option<Why> {
    if error != BackendError::Rule(RuleViolation::CreditExceedsRefundable) {
        return None;
    }
    let balance = backend.invoice(invoice).ok()?.balance?;
    Some(Why::Limits {
        outstanding: balance.outstanding,
        refundable_capacity: balance.refundable_capacity,
    })
}

/// The reply of a draft or an issue, with the limits it ran into.
pub(crate) fn explained(
    backend: &impl FinanceBackend,
    invoice: InvoiceId,
    result: Result<Reply, BackendError>,
) -> Result<Reply, Failure> {
    match result {
        Ok(reply) => Ok(reply),
        Err(error) => match limits(backend, error, invoice) {
            Some(why) => Ok(Reply::Refused(error.into(), why)),
            None => Err(error.into()),
        },
    }
}

/// The latest issued credit note of the invoice, which is the only one that can
/// be voided. The rows do not say the order of issue, so the backend is asked
/// with dry runs, which write nothing.
fn later_note(
    backend: &impl FinanceBackend,
    id: CreditNoteId,
    (client, invoice): (ClientId, InvoiceId),
    void: &VoidDocument,
) -> Option<String> {
    let query = CreditNoteQuery {
        client: Some(client),
        status: Some(DocumentStatus::Issued),
    };
    let mut others = Vec::new();
    let mut cursor = None;
    loop {
        let page = backend
            .list_credit_notes(&query, &page_after(cursor))
            .ok()?;
        let rows = page.rows.into_iter();
        others.extend(rows.filter(|row| row.invoice.id == invoice.0 && row.id.id != id.0));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    if let [only] = others.as_slice() {
        return Some(shown_name(only));
    }
    let latest = others.iter().find(|row| {
        let probe = VoidDocument {
            voided_on: row.issue_on.unwrap_or(void.voided_on),
            reason: void.reason.clone(),
        };
        let id = CreditNoteId(row.id.id);
        let answer = backend.void_credit_note(id, row.revision, &probe, Execution::DryRun);
        matches!(
            answer,
            Ok(_) | Err(BackendError::Rule(RuleViolation::VoidBlocked))
        )
    });
    latest.map(shown_name)
}

fn record(
    backend: &(impl FinanceBackend + CrmBackend),
    id: CreditNoteId,
) -> Result<Record, Failure> {
    let view = backend.credit_note(id)?;
    let invoice = backend.invoice(InvoiceId(view.row.invoice.id))?;
    let client = match &invoice.client_snapshot {
        Some(snapshot) => snapshot.name.clone(),
        None => name_of(backend, view.row.client),
    };
    let refunds = view
        .void_blockers
        .iter()
        .map(|found| backend.settlement(SettlementId(found.id)))
        .collect::<Result<_, _>>()?;
    let mut payment_fx = Vec::new();
    if view.row.status != DocumentStatus::Draft {
        for found in &invoice.settlements {
            let settlement = backend.settlement(SettlementId(found.id))?;
            if settlement.kind == SettlementKindView::PaymentAllocation
                && settlement.difference_kind == DifferenceKind::RealizedFx
            {
                payment_fx.push(settlement);
            }
        }
    }
    Ok(Record {
        view,
        invoice,
        client,
        refunds,
        payment_fx,
    })
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List { status, cursor } => {
            let query = CreditNoteQuery {
                client: None,
                status,
            };
            let page = backend.list_credit_notes(&query, &page_after(cursor))?;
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
        Request::Record(id) => Reply::Record(Box::new(record(backend, id)?)),
        Request::Today => Reply::Today(backend.finance_today()?),
        Request::Invoices { search, cursor } => {
            let query = InvoiceQuery {
                client: None,
                status: Some(DocumentStatus::Issued),
                overdue_only: false,
                ..Default::default()
            };
            let page = backend.list_invoices(&query, &page_after(cursor))?;
            let search = search.to_lowercase();
            // A legacy invoice takes no credit note.
            let rows = page
                .rows
                .into_iter()
                .filter(|row| row.id.kind == RecordKind::Invoice)
                .filter_map(|row| {
                    let name = row.id.number.or(row.id.code)?;
                    let text = format!("{name} {}", row.client_name).to_lowercase();
                    text.contains(&search).then_some(Offered {
                        id: InvoiceId(row.id.id),
                        name,
                        client: row.client_name,
                    })
                });
            Reply::Invoices(Page {
                rows: rows.collect(),
                next: page.next,
                total: None,
            })
        }
        Request::Invoice(id) => Reply::Invoice(Box::new(backend.invoice(id)?)),
        Request::Create(draft, key) => {
            let written = backend.create_credit_note_draft(&draft, Some(&key));
            explained(backend, draft.invoice, written.map(|view| saved(&view)))?
        }
        Request::Update(id, revision, invoice, patch) => {
            let written = backend.update_credit_note_draft(id, revision, &patch);
            explained(backend, invoice, written.map(|view| saved(&view)))?
        }
        Request::Discard(id, revision) => {
            backend.discard_credit_note_draft(id, revision)?;
            Reply::Discarded
        }
        Request::Void(id, revision, of, void, execution) => {
            match backend.void_credit_note(id, revision, &void, execution) {
                Ok(voided) => outcome(voided),
                Err(error) => {
                    let out_of_order = error == BackendError::Rule(RuleViolation::CreditVoidOrder);
                    let later = out_of_order
                        .then(|| later_note(backend, id, of, &void))
                        .flatten();
                    match later {
                        Some(name) => Reply::Refused(error.into(), Why::Later(name)),
                        None => return Err(error.into()),
                    }
                }
            }
        }
    })
}
