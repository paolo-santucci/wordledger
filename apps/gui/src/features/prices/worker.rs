//! The price calls, run on the worker thread.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use wl_backend_api::{
    ArchivedFilter, CatalogQuery, ClientId, Cursor, Page, PageRequest, PriceId, PriceKey,
    PriceQuery, PriceResolution, PriceScope, PriceView, PricingBackend, ServiceQuery,
};

use super::model::{Names, PriceRow, Write};
use crate::features::catalog::worker::{Clients, applied, by_owner};
use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    List {
        scope: PriceScope,
        archived: ArchivedFilter,
        cursor: Option<Cursor>,
    },
    Names,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Write(Write),
    /// One price again, to compare after a conflict.
    Current(PriceId),
    Resolve(PriceKey),
}

/// What the backend answered.
pub enum Reply {
    Page(Page<PriceRow>),
    Names(Names),
    Clients(Page<(ClientId, String, String)>),
    Written,
    Current(PriceRow),
    Resolved(PriceResolution),
}

pub fn handle(
    backend: &(impl PricingBackend + Clients),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List {
            scope,
            archived,
            cursor,
        } => {
            let query = PriceQuery {
                scope,
                service: None,
                archived,
            };
            let page = backend.list_prices(
                &query,
                &PageRequest {
                    limit: None,
                    cursor,
                },
            )?;
            Reply::Page(Page {
                rows: named(backend, page.rows)?,
                next: page.next,
                total: None,
            })
        }
        Request::Names => Reply::Names(names(backend)?),
        Request::Clients { search, cursor } => Reply::Clients(backend.search(&search, cursor)?),
        Request::Write(write) => {
            apply(backend, write)?;
            Reply::Written
        }
        Request::Current(id) => {
            let mut rows = named(backend, vec![backend.price(id)?])?;
            Reply::Current(rows.remove(0))
        }
        Request::Resolve(key) => Reply::Resolved(backend.resolve_price(&key)?),
    })
}

/// Each client of the page is read once.
fn named(backend: &impl Clients, prices: Vec<PriceView>) -> wl_backend_api::Result<Vec<PriceRow>> {
    let mut names = BTreeMap::new();
    let mut rows = Vec::with_capacity(prices.len());
    for price in prices {
        let client_name = match price.client {
            None => None,
            Some(id) => Some(match names.entry(id) {
                Entry::Occupied(known) => String::clone(known.get()),
                Entry::Vacant(slot) => slot.insert(backend.name_of(id)?).clone(),
            }),
        };
        rows.push(PriceRow { price, client_name });
    }
    Ok(rows)
}

fn names(backend: &impl PricingBackend) -> Result<Names, Failure> {
    let catalog = CatalogQuery {
        archived: ArchivedFilter::All,
    };
    let services = ServiceQuery {
        archived: ArchivedFilter::All,
        ..ServiceQuery::default()
    };
    Ok(Names {
        groups: all_rows(|page| backend.list_service_groups(&catalog, page))?,
        services: all_rows(|page| backend.list_services(&services, page))?,
        units: all_rows(|page| backend.list_units(&catalog, page))?,
    })
}

fn apply(backend: &impl PricingBackend, write: Write) -> wl_backend_api::Result<()> {
    match write {
        Write::Create(new) => applied(backend.create_price(&new, None, by_owner())?),
        Write::Update(id, revision, patch) => {
            applied(backend.update_price(id, revision, &patch, by_owner())?)
        }
        Write::Archive(target) => {
            applied(backend.archive_price(PriceId(target.id), target.revision, by_owner())?)
        }
        Write::Unarchive(target) => {
            applied(backend.unarchive_price(PriceId(target.id), target.revision, by_owner())?)
        }
        Write::Copy(copy) => applied(backend.copy_prices_to_client(&copy, None, by_owner())?),
    }
}
