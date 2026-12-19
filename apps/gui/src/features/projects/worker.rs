//! The projects calls, run on the worker thread. A cancellation reaches this
//! point only from the C51 dialog, so it carries the owner's confirmation.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use wl_backend_api::{
    ArchivedFilter, BackendError, CatalogQuery, CivilDateTime, ClientId, Cursor, JobQuery, JobRow,
    MembershipFilter, NewProject, Outcome, Page, PageRequest, ProjectId, ProjectPatch,
    ProjectQuery, ProjectRow, ProjectView, SpecialStatusView, WorkBackend,
};

use crate::features::catalog::worker::{Clients, by_owner};
use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the views ask for.
pub enum Request {
    List(ProjectQuery, PageRequest),
    Project(ProjectId),
    /// The jobs bound to the project.
    Jobs(ProjectId, PageRequest),
    /// Every special status, archived ones too: records may still hold them.
    Statuses,
    /// The clients the picker offers.
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Create(Box<NewProject>),
    Update(ProjectId, i64, Box<ProjectPatch>),
    Complete(ProjectId, i64, CivilDateTime),
    Reopen(ProjectId, i64),
    /// Sent only after the owner confirmed it (C51).
    Cancel(ProjectId, i64),
}

/// A row of the list with the name of its client.
pub struct ProjectLine {
    pub row: ProjectRow,
    pub client_name: String,
}

pub struct ProjectRecord {
    pub view: ProjectView,
    pub client_name: String,
}

/// What the backend answered.
pub enum Reply {
    Projects(Page<ProjectLine>),
    Project(Box<ProjectRecord>),
    Jobs(Page<JobRow>),
    Statuses(Vec<SpecialStatusView>),
    Clients(Page<(ClientId, String, String)>),
    /// The project as a write left it.
    Saved(Box<ProjectView>),
}

pub fn handle(backend: &(impl WorkBackend + Clients), request: Request) -> Result<Reply, Failure> {
    use Request as R;
    let saved = |view| Reply::Saved(Box::new(view));
    Ok(match request {
        R::List(query, page) => Reply::Projects(list(backend, &query, &page)?),
        R::Project(id) => Reply::Project(Box::new(record(backend, id)?)),
        R::Jobs(project, page) => {
            let query = JobQuery {
                membership: Some(MembershipFilter::Project(project)),
                ..JobQuery::default()
            };
            Reply::Jobs(backend.list_jobs(&query, &page)?)
        }
        R::Statuses => {
            let query = CatalogQuery {
                archived: ArchivedFilter::All,
            };
            Reply::Statuses(all_rows(|page| {
                backend.list_special_statuses(&query, page)
            })?)
        }
        R::Clients { search, cursor } => Reply::Clients(backend.search(&search, cursor)?),
        // The form allows one save in flight, so no idempotency key is needed.
        R::Create(new) => saved(backend.create_project(&new, None)?),
        R::Update(id, revision, patch) => saved(backend.update_project(id, revision, &patch)?),
        R::Complete(id, revision, at) => saved(backend.complete_project(id, revision, at)?),
        R::Reopen(id, revision) => saved(backend.reopen_project(id, revision)?),
        R::Cancel(id, revision) => match backend.cancel_project(id, revision, by_owner())? {
            Outcome::Applied(view) => saved(view),
            // A plan in its place wrote nothing.
            Outcome::Planned(_) => return Err(BackendError::ConfirmationRequired.into()),
        },
    })
}

/// Each client of the page is read once.
fn list(
    backend: &(impl WorkBackend + Clients),
    query: &ProjectQuery,
    page: &PageRequest,
) -> wl_backend_api::Result<Page<ProjectLine>> {
    let page = backend.list_projects(query, page)?;
    let mut names = BTreeMap::new();
    let mut rows = Vec::with_capacity(page.rows.len());
    for row in page.rows {
        let client_name = match names.entry(row.client) {
            Entry::Occupied(known) => String::clone(known.get()),
            Entry::Vacant(slot) => slot.insert(backend.name_of(row.client)?).clone(),
        };
        rows.push(ProjectLine { row, client_name });
    }
    Ok(Page {
        rows,
        next: page.next,
        total: None,
    })
}

fn record(
    backend: &(impl WorkBackend + Clients),
    id: ProjectId,
) -> wl_backend_api::Result<ProjectRecord> {
    let view = backend.project(id)?;
    let client_name = backend.name_of(view.client)?;
    Ok(ProjectRecord { view, client_name })
}
