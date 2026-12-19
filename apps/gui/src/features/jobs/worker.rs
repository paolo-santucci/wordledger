//! The jobs calls, run on the worker thread.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use wl_backend_api::{
    AppliesTo, ArchivedFilter, BackendError, CatalogQuery, CivilDateTime, ClientId, ClientQuery,
    ContactQuery, CrmBackend, Cursor, Execution, ItemPreview, JobId, JobPatch, JobQuery, JobRow,
    JobView, Membership, NewJob, Outcome, Page, PageRequest, PartyKind, PricingBackend,
    PricingView, ProjectQuery, RecordId, ServiceGroupView, ServiceQuery, ServiceView,
    SpecialStatusId, SpecialStatusView, UserConfirmed, WorkBackend,
};

use crate::forms::pricing_editor::{Choices, all_rows, load_choices, preview};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::special_status;

/// A job of the list with the name of its client.
pub struct Listed {
    pub row: JobRow,
    pub client: String,
}

/// One job with the names of the records it points at.
pub struct Record {
    pub job: JobView,
    pub client: String,
    pub project: Option<String>,
    pub contact: Option<String>,
}

/// The services a job can name, archived ones too.
#[derive(Default)]
pub struct Refs {
    pub groups: Vec<ServiceGroupView>,
    pub services: Vec<ServiceView>,
    /// Every special status, archived ones too: jobs may still hold them.
    pub statuses: Vec<SpecialStatusView>,
}

impl Refs {
    /// The statuses a job form offers: the active ones for jobs and those the
    /// job already holds (FR-25).
    pub fn offered_statuses(&self, held: &[&[SpecialStatusId]]) -> Vec<SpecialStatusView> {
        let assignable = |status: &SpecialStatusView| {
            let applies = status.applies_to.value;
            status.archived_at.is_none()
                && matches!(applies, Some(AppliesTo::Jobs | AppliesTo::Both))
        };
        let held = |id| held.iter().any(|ids| ids.contains(&id));
        let all = self.statuses.iter();
        all.filter(|status| assignable(status) || held(status.id))
            .cloned()
            .collect()
    }

    /// The name of one status; its identifier while it is not known.
    pub fn status_name(&self, id: SpecialStatusId, texts: &'static Catalog) -> String {
        let found = self.statuses.iter().find(|status| status.id == id);
        found.map_or_else(
            || id.0.to_string(),
            |status| special_status::name(status, texts),
        )
    }
}

/// A write, at the revision last read.
#[derive(Debug, Clone)]
pub enum Write {
    Create(Box<NewJob>),
    Update(JobId, i64, Box<JobPatch>),
    Complete(JobId, i64, CivilDateTime),
    Reopen(JobId, i64),
    Reassign(JobId, i64, Membership),
    /// Sent only after the owner confirmed it (C51).
    Cancel(JobId, i64),
}

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    List {
        query: JobQuery,
        cursor: Option<Cursor>,
    },
    Record(JobId),
    Refs,
    /// The units and ratios of the pricing editor.
    Units,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Currency(ClientId),
    /// The projects of one client.
    Projects {
        client: ClientId,
        cursor: Option<Cursor>,
    },
    /// The active contacts of one client.
    Contacts {
        client: ClientId,
        cursor: Option<Cursor>,
    },
    Preview(Box<ItemPreview>),
    Write(Write),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<Listed>),
    Record(Box<Record>),
    Refs(Box<Refs>),
    Units(Box<Choices>),
    /// Clients, projects or contacts as identifier, name and detail.
    Choices(Page<(RecordId, String, String)>),
    Currency(String),
    Preview(Box<PricingView>),
    Saved(JobId),
}

pub fn handle(
    backend: &(impl WorkBackend + CrmBackend + PricingBackend),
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
        Request::Currency(id) => Reply::Currency(backend.client(id)?.currency),
        Request::Projects { client, cursor } => {
            Reply::Choices(projects(backend, client, after(cursor))?)
        }
        Request::Contacts { client, cursor } => {
            Reply::Choices(contacts(backend, client, after(cursor))?)
        }
        Request::Preview(request) => Reply::Preview(Box::new(preview(backend, &request)?)),
        Request::Write(write) => Reply::Saved(apply(backend, write)?),
    })
}

fn after(cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: None,
        cursor,
    }
}

/// Each client of the page is read once.
fn list(
    backend: &(impl WorkBackend + CrmBackend),
    query: &JobQuery,
    page: PageRequest,
) -> wl_backend_api::Result<Page<Listed>> {
    let page = backend.list_jobs(query, &page)?;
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
        total: page.total,
    })
}

fn record(backend: &(impl WorkBackend + CrmBackend), id: JobId) -> wl_backend_api::Result<Record> {
    let job = backend.job(id)?;
    let project = job.project.map(|id| backend.project(id)).transpose()?;
    let contact = job.contact.map(|id| backend.contact(id)).transpose()?;
    Ok(Record {
        client: backend.client(job.client)?.name,
        project: project.map(|project| project.name),
        contact: contact.map(|contact| contact.name),
        job,
    })
}

fn refs(backend: &(impl WorkBackend + PricingBackend)) -> Result<Refs, Failure> {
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
        statuses: all_rows(|page| backend.list_special_statuses(&catalog, page))?,
    })
}

fn clients(
    backend: &impl CrmBackend,
    search: String,
    page: PageRequest,
) -> wl_backend_api::Result<Page<(RecordId, String, String)>> {
    let query = ClientQuery {
        kind: Some(PartyKind::Client),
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

fn projects(
    backend: &impl WorkBackend,
    client: ClientId,
    page: PageRequest,
) -> wl_backend_api::Result<Page<(RecordId, String, String)>> {
    let query = ProjectQuery {
        client: Some(client),
        status: None,
    };
    let page = backend.list_projects(&query, &page)?;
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

fn apply(backend: &impl WorkBackend, write: Write) -> wl_backend_api::Result<JobId> {
    let job = match write {
        // The form allows one save in flight, so no idempotency key is needed.
        Write::Create(new) => backend.create_job(&new, None)?,
        Write::Update(id, revision, patch) => backend.update_job(id, revision, &patch)?,
        Write::Complete(id, revision, at) => backend.complete_job(id, revision, at)?,
        Write::Reopen(id, revision) => backend.reopen_job(id, revision)?,
        Write::Reassign(id, revision, to) => backend.reassign_job(id, revision, to)?,
        Write::Cancel(id, revision) => {
            let owner = Execution::Owner(UserConfirmed::by_owner());
            match backend.cancel_job(id, revision, owner)? {
                Outcome::Applied(job) => job,
                // A plan in place of the change wrote nothing.
                Outcome::Planned(_) => return Err(BackendError::ConfirmationRequired),
            }
        }
    };
    Ok(job.id)
}
