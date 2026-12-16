//! The modules and the way back through the ones visited.

/// A module; its records and editors are the feature's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Home,
    Clients,
    Catalog,
    Prices,
    Projects,
    Jobs,
    Quotes,
    Invoices,
    CreditNotes,
    Payments,
    Refunds,
    Batch,
    Accounts,
    Rates,
    Files,
    Templates,
    /// The preview, issue and archive views, reached from records.
    Documents,
    Settings,
    Protection,
}

impl Route {
    /// Every module, in the order of the module navigation.
    // <!-- CANON GAP: canon section 10 reaches batch operations and client
    // accounts from their records and exchange rates from the settings; they
    // are listed here until those links exist. -->
    pub const ALL: [Self; 19] = [
        Self::Home,
        Self::Clients,
        Self::Catalog,
        Self::Prices,
        Self::Projects,
        Self::Jobs,
        Self::Quotes,
        Self::Invoices,
        Self::CreditNotes,
        Self::Payments,
        Self::Refunds,
        Self::Batch,
        Self::Accounts,
        Self::Rates,
        Self::Files,
        Self::Templates,
        Self::Documents,
        Self::Settings,
        Self::Protection,
    ];

    /// Whether the module navigation names it. Canon section 10 has no
    /// documents module.
    pub fn is_listed(self) -> bool {
        self != Self::Documents
    }

    /// The catalog context of the module name.
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "app.page.home",
            Self::Clients => "clients.title",
            Self::Catalog => "catalog.title",
            Self::Prices => "prices.title",
            Self::Projects => "projects.title",
            Self::Jobs => "jobs.title",
            Self::Quotes => "quotes.title",
            Self::Invoices => "invoices.title",
            Self::CreditNotes => "credit_notes.title",
            Self::Payments => "payments.title",
            Self::Refunds => "refunds.title",
            Self::Batch => "batch.title",
            Self::Accounts => "accounts.title",
            Self::Rates => "rates.title",
            Self::Files => "files.title",
            Self::Templates => "templates.title",
            Self::Documents => "documents.title",
            Self::Settings => "settings.title",
            Self::Protection => "app.page.protection",
        }
    }
}

#[derive(Default)]
pub struct Routes {
    current: Route,
    visited: Vec<Route>,
}

impl Routes {
    pub fn current(&self) -> Route {
        self.current
    }

    pub fn can_go_back(&self) -> bool {
        !self.visited.is_empty()
    }

    pub fn go(&mut self, route: Route) {
        if route != self.current {
            self.visited.push(self.current);
            self.current = route;
        }
    }

    pub fn back(&mut self) {
        if let Some(route) = self.visited.pop() {
            self.current = route;
        }
    }
}
