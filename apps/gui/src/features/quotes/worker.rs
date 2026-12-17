//! The quotes calls, run on the worker thread.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use wl_backend_api::{
    ArchivedFilter, BackendError, CatalogQuery, ClientId, ClientQuery, Coded, ContactQuery,
    ConversionTarget, CrmBackend, Cursor, ItemPreview, NewQuote, Page, PageRequest, PricingBackend,
    PricingView, QuoteBackend, QuoteDecision, QuoteId, QuotePatch, QuoteQuery, QuoteRow, QuoteView,
    RecordId, ServiceGroupView, ServiceQuery, ServiceView, WorkBackend, WorkflowMode,
};

use crate::forms::pricing_editor::{Choices, all_rows, load_choices, preview};
use crate::messages::Failure;

/// A quote of the list with the name of its client.
pub struct Listed {
    pub row: QuoteRow,
    pub client: String,
}

/// One quote with the names of the records it points at.
pub struct Record {
    pub quote: QuoteView,
    pub client: String,
    pub contact: Option<String>,
    /// The project of a conversion into a project.
    pub project: Option<String>,
    /// The codes of the jobs of a conversion.
    pub jobs: Vec<String>,
    /// The code of the quote this one was cloned from.
    pub cloned_from: Option<String>,
}

/// The services an item can name, archived ones too.
#[derive(Default)]
pub struct Refs {
    pub groups: Vec<ServiceGroupView>,
    pub services: Vec<ServiceView>,
}

/// A write, at the revision last read.
#[derive(Debug, Clone)]
pub enum Write {
    Create(Box<NewQuote>),
    Update(QuoteId, i64, Box<QuotePatch>),
    Decide(QuoteId, i64, QuoteDecision),
    Clone(QuoteId),
    /// Sent only from the V74 review.
    Convert(QuoteId, i64, ConversionTarget),
}

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    List {
        query: QuoteQuery,
        cursor: Option<Cursor>,
    },
    Record(QuoteId),
    Refs,
    /// The units and ratios of the pricing editor.
    Units,
    /// Clients and prospects: a quote may address either.
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    /// The active contacts of one client.
    Contacts {
        client: ClientId,
        cursor: Option<Cursor>,
    },
    Currency(ClientId),
    Preview(Box<ItemPreview>),
    /// The mode that decides which targets a conversion offers.
    Workflow,
    Write(Write),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<Listed>),
    Record(Box<Record>),
    Refs(Box<Refs>),
    Units(Box<Choices>),
    /// Clients or contacts as identifier, name and detail.
    Choices(Page<(RecordId, String, String)>),
    Currency(String),
    Preview(Box<PricingView>),
    Workflow(Coded<WorkflowMode>),
    /// The quote written; a conversion answers with the converted quote.
    Saved(QuoteId),
}

pub fn handle(
    backend: &(impl QuoteBackend + CrmBackend + PricingBackend + WorkBackend),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List { query, cursor } => Reply::Page(list(backend, &query, after(cursor))?),
        Request::Record(id) => Reply::Record(Box::new(record(backend, id)?)),
        Request::Refs => Reply::Refs(Box::new(refs(backend)?)),
        Request::Units => Reply::Units(Box::new(load_choices(backend)?)),
        Request::Clients { search, cursor } => {
            Reply::Choices(clients(backend, search, after(cursor))?)
        }
        Request::Contacts { client, cursor } => {
            Reply::Choices(contacts(backend, client, after(cursor))?)
        }
        Request::Currency(id) => Reply::Currency(backend.client(id)?.currency),
        Request::Preview(request) => Reply::Preview(Box::new(preview(backend, &request)?)),
        Request::Workflow => Reply::Workflow(backend.workflow()?.mode),
        Request::Write(write) => Reply::Saved(apply(backend, write)?),
    })
}

/// Sends one write. A draft allows one save in flight and a record one action,
/// so no idempotency key is needed.
pub fn apply(backend: &impl QuoteBackend, write: Write) -> Result<QuoteId, Failure> {
    let id = match write {
        Write::Create(new) => backend.create_quote(&new, None)?.id,
        Write::Update(id, revision, patch) => backend.update_quote(id, revision, &patch)?.id,
        Write::Decide(id, revision, decision) => backend.decide_quote(id, revision, decision)?.id,
        Write::Clone(id) => backend.clone_quote(id, None)?.id,
        Write::Convert(id, revision, to) => backend.convert_quote(id, revision, to, None)?.quote,
    };
    Ok(id)
}

fn after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

/// Each client of the page is read once.
fn list(
    backend: &(impl QuoteBackend + CrmBackend),
    query: &QuoteQuery,
    page: PageRequest,
) -> wl_backend_api::Result<Page<Listed>> {
    let page = backend.list_quotes(query, &page)?;
    let mut names = BTreeMap::new();
    let mut rows = Vec::with_capacity(page.rows.len());
    for row in page.rows {
        let client = match names.entry(row.client) {
            Entry::Occupied(known) => String::clone(known.get()),
            Entry::Vacant(slot) => slot.insert(backend.client(row.client)?.name).clone(),
        };
        rows.push(Listed { row, client });
    }
    Ok(Page {
        rows,
        next: page.next,
        total: None,
    })
}

fn record(
    backend: &(impl QuoteBackend + CrmBackend + WorkBackend),
    id: QuoteId,
) -> Result<Record, BackendError> {
    let quote = backend.quote(id)?;
    let contact = quote.contact.map(|id| backend.contact(id)).transpose()?;
    let conversion = quote.conversion.as_ref();
    let project = conversion.and_then(|conversion| conversion.project);
    let project = project.map(|id| backend.project(id)).transpose()?;
    let jobs = conversion.map_or(&[][..], |conversion| &conversion.jobs);
    let jobs = jobs
        .iter()
        .map(|&id| Ok(backend.job(id)?.code))
        .collect::<wl_backend_api::Result<_>>()?;
    let source = quote.cloned_from.map(|id| backend.quote(id)).transpose()?;
    Ok(Record {
        client: backend.client(quote.client)?.name,
        contact: contact.map(|contact| contact.name),
        project: project.map(|project| project.name),
        jobs,
        cloned_from: source.map(|source| source.code),
        quote,
    })
}

fn refs(backend: &impl PricingBackend) -> Result<Refs, Failure> {
    let catalog = CatalogQuery {
        archived: ArchivedFilter::All,
    };
    let services = ServiceQuery {
        archived: ArchivedFilter::All,
        ..ServiceQuery::default()
    };
    Ok(Refs {
        groups: all_rows(|page| backend.list_service_groups(&catalog, page))?,
        services: all_rows(|page| backend.list_services(&services, page))?,
    })
}

fn clients(
    backend: &impl CrmBackend,
    search: String,
    page: PageRequest,
) -> wl_backend_api::Result<Page<(RecordId, String, String)>> {
    let query = ClientQuery {
        search: Some(search).filter(|text| !text.is_empty()),
        ..ClientQuery::default()
    };
    let page = backend.list_clients(&query, &page)?;
    let rows = page.rows.into_iter();
    Ok(Page {
        rows: rows.map(|row| (row.id.0, row.name, row.code)).collect(),
        next: page.next,
        total: None,
    })
}

fn contacts(
    backend: &impl CrmBackend,
    client: ClientId,
    page: PageRequest,
) -> wl_backend_api::Result<Page<(RecordId, String, String)>> {
    let query = ContactQuery {
        client,
        archived: ArchivedFilter::Active,
    };
    let page = backend.list_contacts(&query, &page)?;
    let rows = page.rows.into_iter();
    Ok(Page {
        rows: rows
            .map(|row| (row.id.0, row.name, row.role.unwrap_or_default()))
            .collect(),
        next: page.next,
        total: None,
    })
}
