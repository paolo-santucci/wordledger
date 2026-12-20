//! The modules and the way back through the ones visited.

use crate::widgets::icon::Icon;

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
    #[cfg(test)]
    pub fn is_listed(self) -> bool {
        self.group().is_some()
    }

    /// The navigation group that lists it, if any.
    #[cfg(test)]
    pub fn group(self) -> Option<Group> {
        Group::ALL
            .into_iter()
            .find(|group| group.routes().contains(&self))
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

    /// The canon 2.5 line icon beside the title in the navigation.
    pub fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::HOUSE,
            Self::Dashboard => Icon::DASHBOARD,
            Self::Calendar => Icon::CALENDAR,
            Self::Clients => Icon::USER,
            Self::Projects => Icon::FOLDER,
            Self::Jobs => Icon::CLIPBOARD_CHECK,
            Self::Quotes => Icon::FILE,
            Self::Time => Icon::TIMER,
            Self::Invoices | Self::Documents => Icon::FILE_TEXT,
            Self::CreditNotes => Icon::FILE_MINUS,
            Self::Payments => Icon::ARROW_DOWN_LEFT,
            Self::Refunds => Icon::ARROW_UP_RIGHT,
            Self::Accounts => Icon::LANDMARK,
            Self::Batch => Icon::LAYERS,
            Self::Prices => Icon::TAG,
            Self::Rates => Icon::ARROW_LEFT_RIGHT,
            Self::Files => Icon::FOLDER_OPEN,
            Self::Templates => Icon::FILE_CODE,
            Self::Knowledge => Icon::BOOK_OPEN,
            Self::Catalog => Icon::PACKAGE,
            Self::Proposals => Icon::LIST_CHECKS,
            Self::Transfer | Self::Migration => Icon::ARROW_DOWN_UP,
            Self::Settings => Icon::SETTINGS,
            Self::Protection => Icon::SHIELD_CHECK,
            Self::Search => Icon::SEARCH,
        }
    }
}

/// The four groups of the module navigation (canon 0.8 proposal, approved by
/// the owner on 19 December 2026): workspace, finance, resources and system,
/// named as in the approved mockups.
/// Fewer, grouped choices are scanned faster than one list of 24.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Workspace,
    Finance,
    Resources,
    System,
}

impl Group {
    pub const ALL: [Self; 4] = [
        Self::Workspace,
        Self::Finance,
        Self::Resources,
        Self::System,
    ];

    /// The modules of the group, in navigation order.
    pub const fn routes(self) -> &'static [Route] {
        match self {
            Self::Workspace => &[
                Route::Home,
                Route::Dashboard,
                Route::Calendar,
                Route::Clients,
                Route::Projects,
                Route::Jobs,
                Route::Quotes,
                Route::Time,
            ],
            Self::Finance => &[
                Route::Invoices,
                Route::CreditNotes,
                Route::Payments,
                Route::Refunds,
                Route::Accounts,
                Route::Batch,
                Route::Prices,
                Route::Rates,
            ],
            Self::Resources => &[
                Route::Files,
                Route::Templates,
                Route::Knowledge,
                Route::Catalog,
            ],
            Self::System => &[
                Route::Proposals,
                Route::Transfer,
                Route::Settings,
                Route::Protection,
            ],
        }
    }

    /// The catalog context of the group name.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Workspace => "shell.navigation.group.workspace",
            Self::Finance => "shell.navigation.group.finance",
            Self::Resources => "shell.navigation.group.resources",
            Self::System => "shell.navigation.group.system",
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
