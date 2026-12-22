//! The batch calls, run on the worker thread. Nothing here computes a figure.

use wl_backend_api::{
    Amount, BatchId, BatchReport, CashQuery, CivilDate, ClientId, ClientQuery, CrmBackend, Cursor,
    DocumentStatus, ExclusionReason, Execution, FinanceBackend, FinancialPreview, IdempotencyKey,
    InvoiceBatchPreview, InvoiceBatchRequest, InvoiceQuery, JobId, Outcome, Page, PageRequest,
    PaymentBatchPreview, PaymentBatchRequest, Plan, ProjectQuery, RecordId, RecordKind,
    WorkBackend,
};

use crate::messages::Failure;

/// What a picker offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Clients,
    Projects,
    Jobs,
    /// Issued invoices with something left to pay.
    Invoices,
    /// Payments with something left to allocate.
    Payments,
}

/// One record of a picker.
#[derive(Debug, Clone)]
pub struct Found {
    pub id: RecordId,
    pub name: String,
    pub detail: String,
    /// Of an invoice or a payment.
    pub client: Option<(ClientId, String)>,
    pub currency: String,
    /// What is left of an invoice or a payment.
    pub amount: Option<Amount>,
}

/// One draft of the preview, with its records named.
#[derive(Debug, Clone)]
pub struct GroupLine {
    pub client_id: ClientId,
    pub client: String,
    pub currency: String,
    pub jobs: Vec<String>,
    pub total: Amount,
}

#[derive(Debug, Clone, Default)]
pub struct InvoiceLines {
    pub groups: Vec<GroupLine>,
    pub excluded: Vec<(JobId, String, ExclusionReason)>,
}

/// What the views ask for. A commit runs as `DryRun` or `Confirm` only, and a
/// retry is the very same request.
#[derive(Debug, Clone)]
pub enum Request {
    Choices {
        pick: Pick,
        client: Option<ClientId>,
        search: String,
        cursor: Option<Cursor>,
    },
    Today,
    PreviewInvoices(InvoiceBatchRequest),
    PreviewPayments(PaymentBatchRequest),
    CommitInvoices(InvoiceBatchRequest, IdempotencyKey, Execution),
    CommitPayments(PaymentBatchRequest, IdempotencyKey, Execution),
    Report(BatchId),
}

pub enum Reply {
    Choices(Page<Found>),
    Today(CivilDate),
    Invoices(Box<InvoiceLines>),
    Payments(Box<PaymentBatchPreview>),
    /// With the drafts of an invoice plan named.
    Planned(Box<Plan>, Option<Box<InvoiceLines>>),
    Done(Box<BatchReport>),
    Report(Box<BatchReport>),
}

fn page_after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

fn client_name(backend: &impl CrmBackend, id: ClientId) -> String {
    let name = backend.client(id).map(|client| client.name);
    name.unwrap_or_else(|_| id.0.to_string())
}

fn job_name(backend: &impl WorkBackend, id: JobId) -> String {
    let name = backend
        .job(id)
        .map(|job| format!("{} · {}", job.code, job.name));
    name.unwrap_or_else(|_| id.0.to_string())
}

fn lines(backend: &(impl CrmBackend + WorkBackend), preview: &InvoiceBatchPreview) -> InvoiceLines {
    let groups = preview.groups.iter().map(|group| GroupLine {
        client_id: group.client,
        client: client_name(backend, group.client),
        currency: group.currency.clone(),
        jobs: group.jobs.iter().map(|&id| job_name(backend, id)).collect(),
        total: group.totals.total.clone(),
    });
    let excluded = preview.excluded.iter();
    InvoiceLines {
        groups: groups.collect(),
        excluded: excluded
            .map(|&(id, why)| (id, job_name(backend, id), why))
            .collect(),
    }
}

/// Whether the text of an amount is above zero.
fn is_left(amount: &str) -> bool {
    !amount.starts_with('-') && amount.bytes().any(|digit| matches!(digit, b'1'..=b'9'))
}

fn matches(search: &str, texts: &[&str]) -> bool {
    let search = search.to_lowercase();
    texts
        .iter()
        .any(|text| text.to_lowercase().contains(&search))
}

fn found(id: RecordId, name: String, detail: String) -> Found {
    Found {
        id,
        name,
        detail,
        client: None,
        currency: String::new(),
        amount: None,
    }
}

fn choices(
    backend: &(impl FinanceBackend + CrmBackend + WorkBackend),
    pick: Pick,
    client: Option<ClientId>,
    search: String,
    cursor: Option<Cursor>,
) -> Result<Page<Found>, Failure> {
    let page = page_after(cursor);
    Ok(match pick {
        Pick::Clients => {
            let query = ClientQuery {
                search: Some(search).filter(|text| !text.is_empty()),
                ..ClientQuery::default()
            };
            let page = backend.list_clients(&query, &page)?;
            let rows = page.rows.into_iter();
            Page {
                rows: rows
                    .map(|row| found(row.id.0, row.name, row.code))
                    .collect(),
                next: page.next,
                total: None,
            }
        }
        Pick::Projects => {
            let page = backend.list_projects(&ProjectQuery::default(), &page)?;
            let rows = page.rows.into_iter();
            let rows = rows.filter(|row| matches(&search, &[&row.name, &row.code]));
            Page {
                rows: rows
                    .map(|row| found(row.id.0, row.name, row.code))
                    .collect(),
                next: page.next,
                total: None,
            }
        }
        Pick::Jobs => {
            let query = wl_backend_api::BillableQuery {
                client,
                include_excluded: true,
                ..Default::default()
            };
            let page = backend.billable_jobs(&query, &page)?;
            let rows = page.rows.into_iter();
            let rows = rows.filter(|row| matches(&search, &[&row.code, &row.client_name]));
            Page {
                rows: rows
                    .map(|row| found(row.job.0, row.code, row.client_name))
                    .collect(),
                next: page.next,
                total: None,
            }
        }
        Pick::Invoices => {
            let query = InvoiceQuery {
                client,
                status: Some(DocumentStatus::Issued),
                overdue_only: false,
                ..Default::default()
            };
            let page = backend.list_invoices(&query, &page)?;
            let rows = page.rows.into_iter().filter_map(|row| {
                let open = row.outstanding?;
                let name = row.id.number.or(row.id.code)?;
                let kept = row.id.kind == RecordKind::Invoice
                    && is_left(&open.amount)
                    && matches(&search, &[&name, &row.client_name]);
                kept.then(|| Found {
                    id: row.id.id,
                    name,
                    detail: row.client_name.clone(),
                    client: Some((row.client, row.client_name)),
                    currency: row.currency,
                    amount: Some(open),
                })
            });
            Page {
                rows: rows.collect(),
                next: page.next,
                total: None,
            }
        }
        Pick::Payments => {
            let page = backend.list_payments(&CashQuery { client }, &page)?;
            let rows = page.rows.into_iter().filter_map(|row| {
                let name = row.id.number.or(row.id.code)?;
                let kept = row.id.kind == RecordKind::Payment
                    && !row.reversed
                    && is_left(&row.unallocated.amount);
                let client = client_name(backend, row.client);
                (kept && matches(&search, &[&name, &client])).then(|| Found {
                    id: row.id.id,
                    name,
                    detail: client.clone(),
                    client: Some((row.client, client)),
                    currency: row.currency,
                    amount: Some(row.unallocated),
                })
            });
            Page {
                rows: rows.collect(),
                next: page.next,
                total: None,
            }
        }
    })
}

fn committed(backend: &(impl CrmBackend + WorkBackend), outcome: Outcome<BatchReport>) -> Reply {
    match outcome {
        Outcome::Planned(plan) => {
            let named = match plan.financial.as_deref() {
                Some(FinancialPreview::InvoiceBatch(preview)) => {
                    Some(Box::new(lines(backend, preview)))
                }
                _ => None,
            };
            Reply::Planned(Box::new(plan), named)
        }
        Outcome::Applied(report) => Reply::Done(Box::new(report)),
    }
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend + WorkBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Choices {
            pick,
            client,
            search,
            cursor,
        } => Reply::Choices(choices(backend, pick, client, search, cursor)?),
        Request::Today => Reply::Today(backend.finance_today()?),
        Request::PreviewInvoices(batch) => {
            let preview = backend.preview_invoice_batch(&batch)?;
            Reply::Invoices(Box::new(lines(backend, &preview)))
        }
        Request::PreviewPayments(batch) => {
            Reply::Payments(Box::new(backend.preview_payment_batch(&batch)?))
        }
        Request::CommitInvoices(batch, key, execution) => committed(
            backend,
            backend.commit_invoice_batch(&batch, &key, execution)?,
        ),
        Request::CommitPayments(batch, key, execution) => committed(
            backend,
            backend.commit_payment_batch(&batch, &key, execution)?,
        ),
        Request::Report(id) => Reply::Report(Box::new(backend.batch(id)?)),
    })
}
