//! The invoices calls, run on the worker thread.

use wl_backend_api::{
    BillableJob, BillableQuery, CancelToken, CivilDate, ClientId, ClientQuery, CrmBackend, Cursor,
    ExclusionReason, Execution, FinanceBackend, IdempotencyKey, InvoiceDetail, InvoiceDraftPatch,
    InvoiceId, InvoiceQuery, InvoiceRow, IssueInvoice, LegacyInvoiceId, LegacyInvoiceView,
    NewInvoiceDraft, Outcome, Page, PageRequest, Plan, SettlementId, SettlementView, VoidDocument,
    WorkBackend,
};

use crate::messages::Failure;

/// An invoice of either schema; a legacy one has its own read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Invoice(InvoiceId),
    Legacy(LegacyInvoiceId),
}

/// One invoice with the settlements it names.
pub struct Invoice {
    pub detail: InvoiceDetail,
    pub settlements: Vec<SettlementView>,
    /// The codes of the jobs a correction could not take over.
    pub excluded: Vec<(String, ExclusionReason)>,
}

pub enum Record {
    Invoice(Box<Invoice>),
    Legacy(Box<LegacyInvoiceView>),
}

/// What the views ask for. A definitive write runs as `DryRun` or `Confirm`
/// only.
#[derive(Debug)]
pub enum Request {
    List {
        query: InvoiceQuery,
        cursor: Option<Cursor>,
    },
    Record(Target),
    Today,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Currency(ClientId),
    Jobs {
        query: BillableQuery,
        cursor: Option<Cursor>,
    },
    Create(Box<NewInvoiceDraft>, IdempotencyKey),
    Update(InvoiceId, i64, Box<InvoiceDraftPatch>),
    Discard(InvoiceId, i64),
    Issue(InvoiceId, i64, Box<IssueInvoice>, IdempotencyKey, Execution),
    Void(InvoiceId, i64, VoidDocument, Execution),
    Correct(InvoiceId, i64, IdempotencyKey),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<InvoiceRow>),
    Record(Record),
    Today(CivilDate),
    /// Clients as identifier, name and code.
    Clients(Page<(ClientId, String, String)>),
    Currency(String),
    Jobs(Page<BillableJob>),
    /// The invoice written.
    Saved(InvoiceId),
    Discarded,
    Planned(Box<Plan>),
}

fn page_after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

fn outcome(outcome: Outcome<InvoiceDetail>) -> Reply {
    match outcome {
        Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
        Outcome::Applied(detail) => Reply::Saved(detail.id),
    }
}

fn record(backend: &(impl FinanceBackend + WorkBackend), id: InvoiceId) -> Result<Record, Failure> {
    let detail = backend.invoice(id)?;
    let settlements = detail
        .settlements
        .iter()
        .map(|found| backend.settlement(SettlementId(found.id)))
        .collect::<Result<_, _>>()?;
    let excluded = detail
        .excluded_jobs
        .iter()
        .map(|&(job, reason)| {
            // A job that cannot be read is named by its identifier.
            let code = backend.job(job).map(|job| job.code);
            (code.unwrap_or_else(|_| job.0.to_string()), reason)
        })
        .collect();
    Ok(Record::Invoice(Box::new(Invoice {
        detail,
        settlements,
        excluded,
    })))
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend + WorkBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List { query, cursor } => {
            Reply::Page(backend.list_invoices(&query, &page_after(cursor))?)
        }
        Request::Record(Target::Invoice(id)) => Reply::Record(record(backend, id)?),
        Request::Record(Target::Legacy(id)) => {
            Reply::Record(Record::Legacy(Box::new(backend.legacy_invoice(id)?)))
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
            })
        }
        Request::Currency(id) => Reply::Currency(backend.client(id)?.currency),
        Request::Jobs { query, cursor } => {
            Reply::Jobs(backend.billable_jobs(&query, &page_after(cursor))?)
        }
        Request::Create(draft, key) => {
            Reply::Saved(backend.create_invoice_draft(&draft, Some(&key))?.id)
        }
        Request::Update(id, revision, patch) => {
            Reply::Saved(backend.update_invoice_draft(id, revision, &patch)?.id)
        }
        Request::Discard(id, revision) => {
            backend.discard_invoice_draft(id, revision)?;
            Reply::Discarded
        }
        Request::Issue(id, revision, issue, key, execution) => outcome(backend.issue_invoice(
            id,
            revision,
            &issue,
            Some(&key),
            execution,
            &CancelToken::default(),
        )?),
        Request::Void(id, revision, void, execution) => {
            outcome(backend.void_invoice(id, revision, &void, execution)?)
        }
        Request::Correct(id, revision, key) => {
            Reply::Saved(backend.correct_invoice(id, revision, Some(&key))?.id)
        }
    })
}
