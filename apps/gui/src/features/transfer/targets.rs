//! The fields each import scenario fills, with the words that name them.
//!
//! <!-- CANON GAP: no operation lists the targets of a scenario, so the codes of
//! the scenarios of the backend (spec 5.1.3, AD-40) are held here. The backend
//! refuses a code it does not know with IMPORT_MAPPING_INVALID, so a drift is
//! reported and never imported. -->

use wl_backend_api::ImportScenario;

/// One field a scenario fills.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    pub code: &'static str,
    /// The catalog context of its name.
    pub label: &'static str,
    pub required: bool,
}

const fn optional(code: &'static str, label: &'static str) -> Target {
    Target {
        code,
        label,
        required: false,
    }
}

const fn required(code: &'static str, label: &'static str) -> Target {
    Target {
        code,
        label,
        required: true,
    }
}

const NAME: Target = required("name", "transfer.target.name");
const CLIENT_NAME: Target = required("client_name", "transfer.target.client_name");
const SALUTATION: Target = optional("salutation", "transfer.target.salutation");
const NOTES: Target = optional("notes", "transfer.target.notes");
const EMAIL: Target = optional("email", "transfer.target.email");
const PHONE: Target = optional("phone", "transfer.target.phone");
const CURRENCY: Target = optional("currency", "transfer.target.currency");

const CLIENTS: &[Target] = &[
    NAME,
    optional("company", "transfer.target.company"),
    SALUTATION,
    optional("address", "transfer.target.address"),
    optional("country", "transfer.target.country"),
    optional("website", "transfer.target.website"),
    optional("vat_id", "transfer.target.vat_id"),
    optional("tax_code", "transfer.target.tax_code"),
    NOTES,
    EMAIL,
    PHONE,
    CURRENCY,
    optional("invoice_threshold", "transfer.target.invoice_threshold"),
    optional("payment_terms_days", "transfer.target.payment_terms_days"),
];

const CONTACTS: &[Target] = &[
    CLIENT_NAME,
    NAME,
    SALUTATION,
    optional("role", "transfer.target.role"),
    NOTES,
    EMAIL,
    PHONE,
];

const JOBS: &[Target] = &[
    CLIENT_NAME,
    NAME,
    optional("client_reference", "transfer.target.client_reference"),
    optional("po_number", "transfer.target.po_number"),
    CURRENCY,
    optional("deadline", "transfer.target.deadline"),
    optional("work_notes", "transfer.target.work_notes"),
    optional("instructions", "transfer.target.instructions"),
];

pub fn targets(scenario: ImportScenario) -> &'static [Target] {
    match scenario {
        ImportScenario::Clients => CLIENTS,
        ImportScenario::Contacts => CONTACTS,
        ImportScenario::Jobs => JOBS,
    }
}

/// The catalog context of the name of a scenario.
pub fn scenario_label(scenario: ImportScenario) -> &'static str {
    match scenario {
        ImportScenario::Clients => "transfer.scenario.clients",
        ImportScenario::Contacts => "transfer.scenario.contacts",
        ImportScenario::Jobs => "transfer.scenario.jobs",
    }
}

pub const SCENARIOS: [ImportScenario; 3] = [
    ImportScenario::Clients,
    ImportScenario::Contacts,
    ImportScenario::Jobs,
];
