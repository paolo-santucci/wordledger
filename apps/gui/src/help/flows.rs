//! The guided creation flows (C54, FR-86, AD-42). A flow is a short list of
//! steps; each step opens a create form that already exists, through the
//! intent of the module's own button. Nothing here validates or writes: the
//! form and its operation do, so a guided save ends at the same backend call
//! as the direct one.

use wl_backend_api::PartyKind;

use crate::features::catalog::model::{Intent as CatalogIntent, Tab};
use crate::features::clients::model::Intent as ClientIntent;
use crate::features::invoices::model::Intent as InvoiceIntent;
use crate::features::jobs::model::Intent as JobIntent;
use crate::features::quotes::model::Intent as QuoteIntent;
use crate::features::{Context, Features};
use crate::shell::Route;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Client,
    Contact,
    Service,
    Quote,
    Job,
    Invoice,
}

impl Flow {
    pub const ALL: [Self; 6] = [
        Self::Client,
        Self::Contact,
        Self::Service,
        Self::Quote,
        Self::Job,
        Self::Invoice,
    ];

    /// The catalog context of the flow name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Client => "help.flow.client",
            Self::Contact => "help.flow.contact",
            Self::Service => "help.flow.service",
            Self::Quote => "help.flow.quote",
            Self::Job => "help.flow.job",
            Self::Invoice => "help.flow.invoice",
        }
    }

    /// A contact belongs to a client, so its flow first waits for one.
    pub fn steps(self) -> &'static [Step] {
        match self {
            Self::Client => &[Step::Client],
            Self::Contact => &[Step::ChooseClient, Step::Contact],
            Self::Service => &[Step::Service],
            Self::Quote => &[Step::Quote],
            Self::Job => &[Step::Job],
            Self::Invoice => &[Step::Invoice],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The clients list; the owner opens a client there.
    ChooseClient,
    Client,
    Contact,
    Service,
    Quote,
    Job,
    Invoice,
}

impl Step {
    /// The module whose form the step shows.
    pub fn route(self) -> Route {
        match self {
            Self::ChooseClient | Self::Client | Self::Contact => Route::Clients,
            Self::Service => Route::Catalog,
            Self::Quote => Route::Quotes,
            Self::Job => Route::Jobs,
            Self::Invoice => Route::Invoices,
        }
    }

    /// The catalog context of the step name.
    pub fn label(self) -> &'static str {
        match self {
            Self::ChooseClient => "help.step.choose_client",
            Self::Client => "help.step.client",
            Self::Contact => "help.step.contact",
            Self::Service => "help.step.service",
            Self::Quote => "help.step.quote",
            Self::Job => "help.step.job",
            Self::Invoice => "help.step.invoice",
        }
    }

    /// Whether the flow may go on from this step.
    pub fn is_done(self, features: &Features) -> bool {
        match self {
            Self::ChooseClient => features.clients.client().is_some(),
            _ => true,
        }
    }

    /// Opens the create form of the step, as the module's own button does.
    pub fn open(self, features: &mut Features, cx: &mut Context) {
        match self {
            Self::ChooseClient => {}
            Self::Client => features
                .clients
                .act(ClientIntent::NewClient(PartyKind::Client), cx),
            Self::Contact => features.clients.act(ClientIntent::NewContact, cx),
            Self::Service => {
                features.catalog.act(CatalogIntent::Tab(Tab::Services), cx);
                features.catalog.act(CatalogIntent::New, cx);
            }
            Self::Quote => features.quotes.act(QuoteIntent::New, cx),
            Self::Job => features.jobs.act(JobIntent::New, cx),
            Self::Invoice => features.invoices.act(InvoiceIntent::New, cx),
        }
    }
}
