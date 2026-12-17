//! The rows of an export, from the list operation of the module they belong to.
//!
//! The list runs as the caller that asked for the export, so a module or a
//! column the caller may not list is refused there, and the rows are the ones
//! the module shows. Each module has a catalogue of columns; naming none
//! exports all of them in catalogue order.

use wl_application::transfer::{ExportCell, ExportColumn, ExportKind, ExportSource, ExportTable};
use wl_backend_api::{
    Amount, BackendError, CancelToken, ClientRow, ColumnId, CreditNoteRow, CrmBackend, ExportQuery,
    FinanceBackend, InvoiceRow, JobRow, MAX_PAGE_SIZE, Page, PageRequest, ProjectRow, QuoteBackend,
    QuoteRow, Result, Serialize, WorkBackend,
};

use crate::LocalBackend;

/// Most rows one export reads; the writers refuse more in any case.
const MAX_EXPORT_ROWS: usize = 1_000_000;

pub(super) struct ListSource<'a>(&'a LocalBackend);

impl<'a> ListSource<'a> {
    pub(super) fn new(backend: &'a LocalBackend) -> Self {
        Self(backend)
    }
}

/// One column of a module: its code, its type and how a row fills it.
struct Field<R> {
    id: &'static str,
    kind: ExportKind,
    cell: fn(&R) -> ExportCell,
}

const fn field<R>(id: &'static str, kind: ExportKind, cell: fn(&R) -> ExportCell) -> Field<R> {
    Field { id, kind, cell }
}

fn text(value: &str) -> ExportCell {
    ExportCell::Text(value.to_owned())
}

fn optional_text(value: Option<&str>) -> ExportCell {
    value.map_or(ExportCell::Empty, text)
}

fn displayed(value: impl ToString) -> ExportCell {
    ExportCell::Text(value.to_string())
}

fn optional_displayed(value: Option<impl ToString>) -> ExportCell {
    value.map_or(ExportCell::Empty, displayed)
}

fn flag(value: bool) -> ExportCell {
    text(if value { "true" } else { "false" })
}

fn money(amount: &Amount) -> ExportCell {
    ExportCell::Money {
        amount: amount.amount.clone(),
        currency: amount.currency.clone(),
    }
}

fn optional_money(amount: Option<&Amount>) -> ExportCell {
    amount.map_or(ExportCell::Empty, money)
}

fn optional_date(date: Option<impl ToString>) -> ExportCell {
    date.map_or(ExportCell::Empty, |date| ExportCell::Date(date.to_string()))
}

/// The stable code a value serializes to.
fn code_of(value: &impl Serialize) -> ExportCell {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(code)) => ExportCell::Text(code),
        _ => ExportCell::Empty,
    }
}

const CLIENT_FIELDS: &[Field<ClientRow>] = &[
    field("code", ExportKind::Text, |r| text(&r.code)),
    field("name", ExportKind::Text, |r| text(&r.name)),
    field("company", ExportKind::Text, |r| {
        optional_text(r.company.as_deref())
    }),
    field("kind", ExportKind::Text, |r| text(&r.kind.code)),
    field("country", ExportKind::Text, |r| {
        optional_text(r.country.as_deref())
    }),
    field("archived", ExportKind::Text, |r| flag(r.archived)),
];

const PROJECT_FIELDS: &[Field<ProjectRow>] = &[
    field("code", ExportKind::Text, |r| text(&r.code)),
    field("name", ExportKind::Text, |r| text(&r.name)),
    field("client", ExportKind::Text, |r| displayed(r.client.0)),
    field("deadline_at", ExportKind::Text, |r| {
        optional_displayed(r.deadline_at)
    }),
    field("status", ExportKind::Text, |r| text(&r.status.code)),
];

const JOB_FIELDS: &[Field<JobRow>] = &[
    field("code", ExportKind::Text, |r| text(&r.code)),
    field("name", ExportKind::Text, |r| text(&r.name)),
    field("client", ExportKind::Text, |r| displayed(r.client.0)),
    field("project", ExportKind::Text, |r| {
        optional_displayed(r.project.map(|project| project.0))
    }),
    field("deadline_at", ExportKind::Text, |r| {
        optional_displayed(r.deadline_at)
    }),
    field("status", ExportKind::Text, |r| text(&r.status.code)),
    field("total", ExportKind::Money, |r| money(&r.total)),
];

const QUOTE_FIELDS: &[Field<QuoteRow>] = &[
    field("code", ExportKind::Text, |r| text(&r.code)),
    field("title", ExportKind::Text, |r| text(&r.title)),
    field("client", ExportKind::Text, |r| displayed(r.client.0)),
    field("status", ExportKind::Text, |r| text(&r.status.code)),
    field("total", ExportKind::Money, |r| money(&r.total)),
];

const INVOICE_FIELDS: &[Field<InvoiceRow>] = &[
    field("number", ExportKind::Text, |r| {
        optional_text(r.id.number.as_deref())
    }),
    field("code", ExportKind::Text, |r| {
        optional_text(r.id.code.as_deref())
    }),
    field("client", ExportKind::Text, |r| displayed(r.client.0)),
    field("client_name", ExportKind::Text, |r| text(&r.client_name)),
    field("status", ExportKind::Text, |r| code_of(&r.status)),
    field("settlement", ExportKind::Text, |r| match &r.settlement {
        Some(state) => code_of(state),
        None => ExportCell::Empty,
    }),
    field("overdue", ExportKind::Text, |r| flag(r.overdue)),
    field("currency", ExportKind::Text, |r| text(&r.currency)),
    field("issue_on", ExportKind::Date, |r| optional_date(r.issue_on)),
    field("due_on", ExportKind::Date, |r| optional_date(r.due_on)),
    field("total", ExportKind::Money, |r| {
        optional_money(r.total.as_ref())
    }),
    field("outstanding", ExportKind::Money, |r| {
        optional_money(r.outstanding.as_ref())
    }),
];

const CREDIT_NOTE_FIELDS: &[Field<CreditNoteRow>] = &[
    field("number", ExportKind::Text, |r| {
        optional_text(r.id.number.as_deref())
    }),
    field("code", ExportKind::Text, |r| {
        optional_text(r.id.code.as_deref())
    }),
    field("invoice", ExportKind::Text, |r| {
        optional_text(r.invoice.number.as_deref())
    }),
    field("client", ExportKind::Text, |r| displayed(r.client.0)),
    field("status", ExportKind::Text, |r| code_of(&r.status)),
    field("issue_on", ExportKind::Date, |r| optional_date(r.issue_on)),
    field("total", ExportKind::Money, |r| {
        optional_money(r.total.as_ref())
    }),
    field("reduction", ExportKind::Money, |r| {
        optional_money(r.reduction.as_ref())
    }),
    field("refundable", ExportKind::Money, |r| {
        optional_money(r.refundable.as_ref())
    }),
    field("unrefunded", ExportKind::Money, |r| {
        optional_money(r.unrefunded.as_ref())
    }),
];

/// The fields named, in the order named; all of them when none is named.
fn selected<'f, R>(fields: &'f [Field<R>], requested: &[ColumnId]) -> Result<Vec<&'f Field<R>>> {
    if requested.is_empty() {
        return Ok(fields.iter().collect());
    }
    requested
        .iter()
        .map(|column| {
            fields
                .iter()
                .find(|field| field.id == column.as_str())
                .ok_or(BackendError::InvalidValue)
        })
        .collect()
}

fn table_of<R>(fields: &[&Field<R>], rows: &[R]) -> ExportTable {
    ExportTable {
        columns: fields
            .iter()
            .map(|field| ExportColumn {
                name: field.id.to_owned(),
                kind: field.kind,
            })
            .collect(),
        rows: rows
            .iter()
            .map(|row| fields.iter().map(|field| (field.cell)(row)).collect())
            .collect(),
    }
}

/// Every page of a list, in order.
fn drain<R>(
    cancel: &CancelToken,
    mut fetch: impl FnMut(&PageRequest) -> Result<Page<R>>,
) -> Result<Vec<R>> {
    let mut request = PageRequest {
        limit: Some(MAX_PAGE_SIZE),
        cursor: None,
    };
    let mut rows = Vec::new();
    loop {
        if cancel.is_cancelled() {
            return Err(BackendError::Cancelled);
        }
        let page = fetch(&request)?;
        rows.extend(page.rows);
        if rows.len() > MAX_EXPORT_ROWS {
            return Err(BackendError::InvalidValue);
        }
        match page.next {
            Some(cursor) => request.cursor = Some(cursor),
            None => return Ok(rows),
        }
    }
}

/// The columns are checked before the list is read.
fn export<R>(
    fields: &[Field<R>],
    requested: &[ColumnId],
    cancel: &CancelToken,
    fetch: impl FnMut(&PageRequest) -> Result<Page<R>>,
) -> Result<ExportTable> {
    let fields = selected(fields, requested)?;
    let rows = drain(cancel, fetch)?;
    Ok(table_of(&fields, &rows))
}

impl ExportSource for ListSource<'_> {
    fn table(
        &self,
        query: &ExportQuery,
        columns: &[ColumnId],
        cancel: &CancelToken,
    ) -> Result<ExportTable> {
        let backend = self.0;
        match query {
            ExportQuery::Clients(q) => export(CLIENT_FIELDS, columns, cancel, |p| {
                backend.list_clients(q, p)
            }),
            ExportQuery::Projects(q) => export(PROJECT_FIELDS, columns, cancel, |p| {
                backend.list_projects(q, p)
            }),
            ExportQuery::Jobs(q) => {
                export(JOB_FIELDS, columns, cancel, |p| backend.list_jobs(q, p))
            }
            ExportQuery::Quotes(q) => {
                export(QUOTE_FIELDS, columns, cancel, |p| backend.list_quotes(q, p))
            }
            ExportQuery::Invoices(q) => export(INVOICE_FIELDS, columns, cancel, |p| {
                backend.list_invoices(q, p)
            }),
            ExportQuery::CreditNotes(q) => export(CREDIT_NOTE_FIELDS, columns, cancel, |p| {
                backend.list_credit_notes(q, p)
            }),
        }
    }
}
