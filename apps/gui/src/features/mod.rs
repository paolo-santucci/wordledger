//! The business modules. Each edits only its own folder and catalog fragments:
//! it draws its views, sends its requests and applies the tagged replies.

pub mod accounts;
pub mod batch;
pub mod catalog;
pub mod clients;
pub mod credit_notes;
pub mod documents;
pub mod files;
pub mod invoices;
pub mod jobs;
pub mod payments;
pub mod prices;
pub mod projects;
pub mod quotes;
pub mod rates;
pub mod refunds;
pub mod settings;
pub mod templates;

use eframe::egui;
use wl_backend_api::Language;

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
}

impl<'a> Context<'a> {
    pub fn new(language: Language, tags: &'a mut Tags, commands: &'a mut Vec<Command>) -> Self {
        Self {
            language,
            texts: i18n::catalog(language),
            tags,
            commands,
            requested: None,
        }
    }

    /// Queues a request for the worker.
    pub fn send(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Opens another module, through the guard.
    pub fn navigate(&mut self, route: Route) {
        self.requested = Some(Leave::To(route));
    }

    /// Leaves the open editor, through the guard: `close_editor` follows.
    pub fn leave_editor(&mut self) {
        self.requested = Some(Leave::Editor);
    }

    pub fn requested(&self) -> Option<Leave> {
        self.requested
    }
}

/// What the shell needs of a module. The defaults are those of a module without
/// an open form.
pub trait Feature {
    /// Draws the current view and asks for what it has not loaded.
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context);

    /// The dataset may have changed (a new activation epoch): drop every cached
    /// page and record, keep the drafts and count a save in flight as failed.
    fn invalidate(&mut self);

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
            Route::Home | Route::Protection => return None,
        })
    }

    /// The module holding unsaved changes.
    pub fn dirty(&mut self) -> Option<Route> {
        Route::ALL
            .into_iter()
            .find(|&route| self.get(route).is_some_and(|feature| feature.is_dirty()))
    }

    pub fn invalidate(&mut self) {
        for route in Route::ALL {
            if let Some(feature) = self.get(route) {
                feature.invalidate();
            }
        }
    }
}
