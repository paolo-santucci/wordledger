//! The catalog calls, run on the worker thread. A confirmed write reaches this
//! point only from the C51 dialog, so it carries the owner's confirmation.

use wl_backend_api::{
    ArchivedFilter, BackendError, CatalogQuery, ClientId, ClientQuery, Cursor, Execution, Outcome,
    Page, PageRequest, PricingBackend, RecordId, ServiceGroupId, ServiceId, ServiceQuery, UnitId,
    UnitRatioId, UserConfirmed,
};

use super::editing::Target;
use super::model::{Names, Record, Tab, Write};
use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the catalog and price views need of the clients.
pub trait Clients {
    /// Matching clients as identifier, name and code.
    fn search(
        &self,
        text: &str,
        cursor: Option<Cursor>,
    ) -> wl_backend_api::Result<Page<(ClientId, String, String)>>;

    fn name_of(&self, id: ClientId) -> wl_backend_api::Result<String>;
}

impl<B: wl_backend_api::CrmBackend> Clients for B {
    fn search(
        &self,
        text: &str,
        cursor: Option<Cursor>,
    ) -> wl_backend_api::Result<Page<(ClientId, String, String)>> {
        let query = ClientQuery {
            search: Some(text.to_owned()).filter(|text| !text.is_empty()),
            ..ClientQuery::default()
        };
        let page = self.list_clients(
            &query,
            &PageRequest {
                limit: None,
                cursor,
            },
        )?;
        let rows = page.rows.into_iter();
        Ok(Page {
            rows: rows.map(|row| (row.id, row.name, row.code)).collect(),
            next: page.next,
            total: None,
        })
    }

    fn name_of(&self, id: ClientId) -> wl_backend_api::Result<String> {
        Ok(self.client(id)?.name)
    }
}

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    List {
        tab: Tab,
        archived: ArchivedFilter,
        cursor: Option<Cursor>,
    },
    Names,
    Write(Write),
    /// One record again, to compare after a conflict.
    Current(Tab, RecordId),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<Record>),
    Names(Names),
    Written,
    Current(Record),
}

/// The owner's confirmation, given in the C51 dialog.
pub fn by_owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

/// A confirmed write is applied; a plan in its place wrote nothing.
pub fn applied<T>(outcome: Outcome<T>) -> wl_backend_api::Result<()> {
    match outcome {
        Outcome::Applied(_) => Ok(()),
        Outcome::Planned(_) => Err(BackendError::ConfirmationRequired),
    }
}

pub fn handle(backend: &impl PricingBackend, request: Request) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List {
            tab,
            archived,
            cursor,
        } => Reply::Page(list(
            backend,
            tab,
            archived,
            &PageRequest {
                limit: None,
                cursor,
            },
        )?),
        Request::Names => Reply::Names(names(backend)?),
        Request::Write(write) => {
            apply(backend, write)?;
            Reply::Written
        }
        Request::Current(tab, id) => Reply::Current(find(backend, tab, id)?),
    })
}

fn rows<T>(page: Page<T>, record: fn(T) -> Record) -> Page<Record> {
    Page {
        rows: page.rows.into_iter().map(record).collect(),
        next: page.next,
        total: None,
    }
}

fn list(
    backend: &impl PricingBackend,
    tab: Tab,
    archived: ArchivedFilter,
    page: &PageRequest,
) -> wl_backend_api::Result<Page<Record>> {
    let query = CatalogQuery { archived };
    Ok(match tab {
        Tab::Groups => rows(backend.list_service_groups(&query, page)?, Record::Group),
        Tab::Services => {
            let query = ServiceQuery {
                archived,
                ..ServiceQuery::default()
            };
            rows(backend.list_services(&query, page)?, Record::Service)
        }
        Tab::Units => rows(backend.list_units(&query, page)?, Record::Unit),
        Tab::Ratios => rows(backend.list_ratios(&query, page)?, Record::Ratio),
    })
}

/// Archived records too: rows may still point at them.
fn names(backend: &impl PricingBackend) -> Result<Names, Failure> {
    let query = CatalogQuery {
        archived: ArchivedFilter::All,
    };
    Ok(Names {
        groups: all_rows(|page| backend.list_service_groups(&query, page))?,
        units: all_rows(|page| backend.list_units(&query, page))?,
    })
}

fn find(backend: &impl PricingBackend, tab: Tab, id: RecordId) -> Result<Record, Failure> {
    let all = all_rows(|page| list(backend, tab, ArchivedFilter::All, page))?;
    let found = all.into_iter().find(|record| record.target().id == id);
    Ok(found.ok_or(BackendError::NotFound)?)
}

fn apply(backend: &impl PricingBackend, write: Write) -> wl_backend_api::Result<()> {
    match write {
        Write::CreateGroup(new) => backend.create_service_group(&new, None).map(drop),
        Write::UpdateGroup(id, revision, patch) => {
            backend.update_service_group(id, revision, &patch).map(drop)
        }
        Write::CreateService(new) => backend.create_service(&new, None).map(drop),
        Write::UpdateService(id, revision, patch) => {
            backend.update_service(id, revision, &patch).map(drop)
        }
        Write::CreateUnit(new) => applied(backend.create_unit(&new, None, by_owner())?),
        Write::UpdateUnit(id, revision, patch) => {
            applied(backend.update_unit(id, revision, &patch, by_owner())?)
        }
        Write::CreateRatio(new) => applied(backend.create_ratio(&new, None, by_owner())?),
        Write::UpdateRatio(id, revision, patch) => {
            applied(backend.update_ratio(id, revision, &patch, by_owner())?)
        }
        Write::Archive(tab, target) => archive(backend, tab, target),
        Write::Unarchive(tab, target) => unarchive(backend, tab, target),
    }
}

fn archive(
    backend: &impl PricingBackend,
    tab: Tab,
    Target { id, revision }: Target,
) -> wl_backend_api::Result<()> {
    match tab {
        Tab::Groups => backend
            .archive_service_group(ServiceGroupId(id), revision)
            .map(drop),
        Tab::Services => backend.archive_service(ServiceId(id), revision).map(drop),
        Tab::Units => applied(backend.archive_unit(UnitId(id), revision, by_owner())?),
        Tab::Ratios => applied(backend.archive_ratio(UnitRatioId(id), revision, by_owner())?),
    }
}

fn unarchive(
    backend: &impl PricingBackend,
    tab: Tab,
    Target { id, revision }: Target,
) -> wl_backend_api::Result<()> {
    match tab {
        Tab::Groups => backend
            .unarchive_service_group(ServiceGroupId(id), revision)
            .map(drop),
        Tab::Services => backend.unarchive_service(ServiceId(id), revision).map(drop),
        Tab::Units => applied(backend.unarchive_unit(UnitId(id), revision, by_owner())?),
        // The contract has no way back for a ratio.
        Tab::Ratios => Err(BackendError::Unsupported),
    }
}
