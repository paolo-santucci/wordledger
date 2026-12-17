//! From a hit to its record, and from a truncated result to the grid of the
//! module with the same text. The destination is named first, so that the
//! shell can ask the V43 guard before any module changes; `follow` then
//! reaches the module through the intents it already has.

use wl_backend_api::{ClientId, JobId, ProjectId, QuoteId, RecordKind, SearchKind};

use super::Ask;
use crate::features::{Context, Features, clients, invoices, jobs, projects, quotes};
use crate::shell::Route;

/// The module whose grid takes a search text. Projects, quotes, notes and
/// articles have no text in their grid yet.
pub fn grid_route(kind: SearchKind) -> Option<Route> {
    match kind {
        SearchKind::Client => Some(Route::Clients),
        SearchKind::Job => Some(Route::Jobs),
        SearchKind::Invoice => Some(Route::Invoices),
        SearchKind::Project | SearchKind::Quote | SearchKind::Note | SearchKind::Article => None,
    }
}

/// The module that shows the record a hit names.
fn record_route(kind: RecordKind) -> Option<Route> {
    match kind {
        RecordKind::Client | RecordKind::Contact | RecordKind::HistoryEntry => Some(Route::Clients),
        RecordKind::Project => Some(Route::Projects),
        RecordKind::Job => Some(Route::Jobs),
        RecordKind::Quote => Some(Route::Quotes),
        RecordKind::Invoice | RecordKind::LegacyInvoice => Some(Route::Invoices),
        RecordKind::Article => Some(Route::Knowledge),
        _ => None,
    }
}

/// Where the ask leads, if anywhere.
pub fn destination(ask: &Ask) -> Option<Route> {
    match ask {
        Ask::Open { hit, .. } => record_route(hit.record.kind),
        Ask::Grid { kind, .. } => grid_route(*kind),
    }
}

/// Carries the ask out once the module may be shown.
pub fn follow(features: &mut Features, ask: Ask, cx: &mut Context) {
    match ask {
        Ask::Open { hit, text } => {
            let id = hit.record.id;
            match hit.record.kind {
                RecordKind::Client => features
                    .clients
                    .act(clients::model::Intent::Open(ClientId(id)), cx),
                RecordKind::Project => features
                    .projects
                    .act(projects::model::Intent::Open(ProjectId(id)), cx),
                RecordKind::Job => features.jobs.act(jobs::model::Intent::Open(JobId(id)), cx),
                RecordKind::Quote => features
                    .quotes
                    .act(quotes::model::Intent::Open(QuoteId(id)), cx),
                // The invoice grid opens a row by its place in the list: the
                // list is narrowed to the text, where the invoice is.
                RecordKind::Invoice | RecordKind::LegacyInvoice => {
                    grid(features, SearchKind::Invoice, &text, cx);
                }
                _ => {}
            }
        }
        Ask::Grid { kind, text } => grid(features, kind, &text, cx),
    }
}

fn grid(features: &mut Features, kind: SearchKind, text: &str, cx: &mut Context) {
    match kind {
        SearchKind::Client => {
            features.clients.filter.search = text.to_owned();
            features.clients.act(clients::model::Intent::Search, cx);
        }
        SearchKind::Job => {
            features.jobs.browse.search = text.to_owned();
            features.jobs.act(jobs::model::Intent::Search, cx);
        }
        SearchKind::Invoice => {
            features.invoices.search_text = text.to_owned();
            features.invoices.act(invoices::model::Intent::Search, cx);
        }
        SearchKind::Project | SearchKind::Quote | SearchKind::Note | SearchKind::Article => {}
    }
}
