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
    /// What a command-line or MCP caller left for the owner to decide.
    Proposals,
    /// The overview of what is open, due and owed (V44).
    Dashboard,
    /// The results of the global search (V39); the search box opens them.
    Search,
    Calendar,
    /// The timer and the time entries.
    Time,
    Knowledge,
    /// Export and import.
    Transfer,
    /// Bringing in the data of the previous program (FR-90).
    Migration,
    Settings,
    Protection,
}

impl Route {
    /// Every module, in the order of the module navigation.
    // UI-CANON-0.7 amendment AM-07 (awaiting ratification,
    // docs/canon/ui-design-bible.md section 22): the navigation lists batch,
    // accounts and rates until record links exist.
    pub const ALL: [Self; 27] = [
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
        Self::Proposals,
        Self::Dashboard,
        Self::Search,
        Self::Calendar,
        Self::Time,
        Self::Knowledge,
        Self::Transfer,
        Self::Migration,
        Self::Settings,
        Self::Protection,
    ];

    /// Whether the module navigation names it. Canon section 10 has no
    /// documents module, the search results are reached from the search box, and
    /// the migration module stays unlisted until its views exist (TASK-98).
    pub fn is_listed(self) -> bool {
        !matches!(self, Self::Documents | Self::Search | Self::Migration)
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
            Self::Proposals => "proposals.title",
            Self::Dashboard => "dashboard.title",
            Self::Search => "search.title",
            Self::Calendar => "calendar.title",
            Self::Time => "time.title",
            Self::Knowledge => "knowledge.title",
            Self::Transfer => "transfer.title",
            Self::Migration => "migration.title",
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
