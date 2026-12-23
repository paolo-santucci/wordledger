//! The business modules. Each edits only its own folder and catalog fragments:
//! it draws its views, sends its requests and applies the tagged replies.

pub mod accounts;
pub mod batch;
pub mod calendar;
pub mod catalog;
pub mod clients;
pub mod credit_notes;
pub mod dashboard;
pub mod documents;
pub mod files;
pub mod handoff;
pub mod invoices;
pub mod jobs;
pub mod knowledge;
pub mod migration;
pub mod payments;
pub mod prices;
pub mod projects;
pub mod proposals;
pub mod quotes;
pub mod rates;
pub mod refunds;
pub mod search;
pub mod settings;
pub mod templates;
pub mod time;
pub mod transfer;

use eframe::egui;
use wl_backend_api::Language;

use self::handoff::Handoff;
use crate::forms::records::{DraftId, RecordSummary};
use crate::i18n::{self, Catalog};
use crate::shell::{Leave, Route};
use crate::worker::{Command, Tags};

/// What a view may use while it is drawn.
pub struct Context<'a> {
    pub language: Language,
    pub texts: &'static Catalog,
    pub tags: &'a mut Tags,
    commands: &'a mut Vec<Command>,
    requested: Option<Leave>,
    handoff: Option<Handoff>,
}

impl<'a> Context<'a> {
    pub fn new(language: Language, tags: &'a mut Tags, commands: &'a mut Vec<Command>) -> Self {
        Self {
            language,
            texts: i18n::catalog(language),
            tags,
            commands,
            requested: None,
            handoff: None,
        }
    }

    /// Queues a request for the worker.
    pub fn send(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Opens another module, through the guard.
    pub fn navigate(&mut self, route: Route) {
        self.request(Leave::To(route));
    }

    /// Asks to start something in a route, through the guard (FR-44). Replaces
    /// an earlier request of the same frame.
    pub fn start(&mut self, route: Route, handoff: Handoff) {
        self.request(Leave::Start(route));
        self.handoff = Some(handoff);
    }

    /// Leaves the open editor, through the guard: `close_editor` follows.
    pub fn leave_editor(&mut self) {
        self.request(Leave::Editor);
    }

    fn request(&mut self, leave: Leave) {
        self.requested = Some(leave);
        self.handoff = None;
    }

    /// What goes with `Leave::Start`; whoever takes it delivers it.
    pub fn take_handoff(&mut self) -> Option<Handoff> {
        self.handoff.take()
    }

    pub fn requested(&self) -> Option<Leave> {
        self.requested
    }
}

/// The modules that show finance records.
const FINANCE: [Route; 6] = [
    Route::Invoices,
    Route::CreditNotes,
    Route::Payments,
    Route::Refunds,
    Route::Batch,
    Route::Accounts,
];

/// The records a module keeps open at once, each with its own draft (FR-39). The
/// shell asks them by `DraftId`, so a guard, a save or a close concerns one
/// record and never the module as a whole.
pub trait RecordHost {
    fn summaries(&self) -> Vec<RecordSummary>;

    /// Sends the write of one record; unreadable input sends none.
    fn save_record(&mut self, id: DraftId, cx: &mut Context);

    fn discard_record(&mut self, id: DraftId);

    fn close_record(&mut self, id: DraftId);

    /// Brings one record to the front.
    fn show_record(&mut self, id: DraftId);

    /// The dataset was replaced: saves in flight fail, every draft is kept
    /// and marked.
    fn dataset_changed(&mut self);
}

/// How a page is scrolled. The shell asks each frame, so the answer follows a
/// module that switches between its list and an editor. Either way a page has
/// exactly one vertical scroll owner and fills the content width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageLayout {
    /// The shell wraps the page in one vertical scroll area that fills the
    /// content (`scroll::page`: `auto_shrink([false, false])`).
    ShellScroll,
    /// The page scrolls its own body above a fixed bar (`form::editor`); the
    /// shell adds no scroll area around it.
    OwnScroll,
}

/// What the shell needs of a module. The defaults are those of a module without
/// an open form.
pub trait Feature {
    /// Draws the current view and asks for what it has not loaded.
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context);

    /// The dataset may have changed (a new activation epoch): drop every cached
    /// page and record, keep the drafts and count a save in flight as failed.
    fn invalidate(&mut self);

    /// `OwnScroll` while an editor drawn with `form::editor` is open.
    fn page_layout(&self) -> PageLayout {
        PageLayout::ShellScroll
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn is_saving(&self) -> bool {
        false
    }

    /// Sends at most one write; unreadable input sends none.
    fn save(&mut self, _: &mut Context) {}

    fn discard(&mut self) {}

    fn close_editor(&mut self) {}

    /// Ctrl+N: the route shows a list whose New action is enabled now.
    fn can_start_new(&self) -> bool {
        false
    }

    /// Ctrl+F: the local search field of the route, if it has one.
    fn local_search(&self) -> Option<egui::Id> {
        None
    }

    /// Esc: clears an active local search and says whether it did. It never
    /// discards.
    fn escape(&mut self) -> bool {
        false
    }

    /// What the shell delivers once the guard allowed it. A module that is
    /// asked for nothing ignores it.
    fn receive(&mut self, _: Handoff) {
        debug_assert!(
            false,
            "unexpected hand-off for {}",
            std::any::type_name::<Self>()
        );
    }

    /// The module's open records, if it keeps several.
    fn records(&mut self) -> Option<&mut dyn RecordHost> {
        None
    }
}

#[derive(Default)]
pub struct Features {
    pub clients: clients::Model,
    pub catalog: catalog::Model,
    pub prices: prices::Model,
    pub projects: projects::Model,
    pub jobs: jobs::Model,
    pub quotes: quotes::Model,
    pub settings: settings::Model,
    pub invoices: invoices::Model,
    pub credit_notes: credit_notes::Model,
    pub payments: payments::Model,
    pub refunds: refunds::Model,
    pub batch: batch::Model,
    pub accounts: accounts::Model,
    pub rates: rates::Model,
    pub files: files::Model,
    pub templates: templates::Model,
    pub documents: documents::Model,
    pub proposals: proposals::Model,
    pub dashboard: dashboard::Model,
    pub search: search::Model,
    pub calendar: calendar::Model,
    pub time: time::Model,
    pub knowledge: knowledge::Model,
    pub transfer: transfer::Model,
    pub migration: migration::Model,
}

impl Features {
    /// The module of a route; the other pages belong to the window.
    pub fn get(&mut self, route: Route) -> Option<&mut dyn Feature> {
        Some(match route {
            Route::Clients => &mut self.clients,
            Route::Catalog => &mut self.catalog,
            Route::Prices => &mut self.prices,
            Route::Projects => &mut self.projects,
            Route::Jobs => &mut self.jobs,
            Route::Quotes => &mut self.quotes,
            Route::Invoices => &mut self.invoices,
            Route::CreditNotes => &mut self.credit_notes,
            Route::Payments => &mut self.payments,
            Route::Refunds => &mut self.refunds,
            Route::Batch => &mut self.batch,
            Route::Accounts => &mut self.accounts,
            Route::Rates => &mut self.rates,
            Route::Settings => &mut self.settings,
            Route::Files => &mut self.files,
            Route::Templates => &mut self.templates,
            Route::Documents => &mut self.documents,
            Route::Proposals => &mut self.proposals,
            Route::Dashboard => &mut self.dashboard,
            Route::Search => &mut self.search,
            Route::Calendar => &mut self.calendar,
            Route::Time => &mut self.time,
            Route::Knowledge => &mut self.knowledge,
            Route::Transfer => &mut self.transfer,
            Route::Migration => &mut self.migration,
            Route::Home | Route::Protection => return None,
        })
    }

    /// What an executed proposal changed is read again by the modules that show it.
    pub fn mark_stale(&mut self, stale: proposals::Stale) {
        let mut routes = Vec::new();
        if stale.clients {
            routes.push(Route::Clients);
        }
        if stale.jobs {
            routes.push(Route::Jobs);
        }
        if stale.finance {
            routes.extend(FINANCE);
        }
        for route in routes {
            if let Some(feature) = self.get(route) {
                feature.invalidate();
            }
        }
    }

    /// The dataset may have changed: every module drops what it read, and the
    /// open records fail their saves in flight and keep their drafts (FR-43).
    pub fn invalidate(&mut self) {
        for route in Route::ALL {
            if let Some(feature) = self.get(route) {
                feature.invalidate();
                if let Some(records) = feature.records() {
                    records.dataset_changed();
                }
            }
        }
    }
}
