//! The route-to-topic table (FR-85, AD-42). A topic is a catalog context: its
//! title is the module name and its body the text of the `help` fragment, in
//! both languages.

use crate::shell::Route;

/// Every primary route with the context of its help text. A route that is
/// missing here has no help; `fr_other_06_help_topics` names it.
const TOPICS: [(Route, &str); 27] = [
    (Route::Home, "help.topic.home"),
    (Route::Clients, "help.topic.clients"),
    (Route::Catalog, "help.topic.catalog"),
    (Route::Prices, "help.topic.prices"),
    (Route::Projects, "help.topic.projects"),
    (Route::Jobs, "help.topic.jobs"),
    (Route::Quotes, "help.topic.quotes"),
    (Route::Invoices, "help.topic.invoices"),
    (Route::CreditNotes, "help.topic.credit_notes"),
    (Route::Payments, "help.topic.payments"),
    (Route::Refunds, "help.topic.refunds"),
    (Route::Batch, "help.topic.batch"),
    (Route::Accounts, "help.topic.accounts"),
    (Route::Rates, "help.topic.rates"),
    (Route::Files, "help.topic.files"),
    (Route::Templates, "help.topic.templates"),
    (Route::Documents, "help.topic.documents"),
    (Route::Proposals, "help.topic.proposals"),
    (Route::Dashboard, "help.topic.dashboard"),
    (Route::Search, "help.topic.search"),
    (Route::Calendar, "help.topic.calendar"),
    (Route::Time, "help.topic.time"),
    (Route::Knowledge, "help.topic.knowledge"),
    (Route::Transfer, "help.topic.transfer"),
    (Route::Migration, "help.topic.migration"),
    (Route::Settings, "help.topic.settings_preferences"),
    (Route::Protection, "help.topic.protection"),
];

/// What F1 shows on a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Topic {
    pub route: Route,
    /// The catalog context of the module name.
    pub title: &'static str,
    /// The catalog context of the explanation.
    pub body: &'static str,
}

/// The topic of a route, if the table has one.
pub fn topic(route: Route) -> Option<Topic> {
    TOPICS
        .iter()
        .find(|(listed, _)| *listed == route)
        .map(|&(route, body)| Topic {
            route,
            title: route.title(),
            body,
        })
}

#[cfg(test)]
pub fn bodies() -> impl Iterator<Item = &'static str> {
    TOPICS.iter().map(|&(_, body)| body)
}
