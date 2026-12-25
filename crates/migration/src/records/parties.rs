//! Clients and their contacts.

use wl_backend_api::ReviewReason;
use wl_domain::{
    ChannelKind, ClientDetailRow, ClientRow, CodeSet, ContactRow, Currency, ImportedClientRow,
    ImportedNoteRow, PartyChannelRow, PartyKind, RecordId,
};

use super::row::Row;
use super::{Converter, refused};
use crate::stage::{StageError, derive_id};

pub(super) const CLIENT: &[&str] = &[
    "source_id",
    "name",
    "company",
    "address",
    "country",
    "vat_number",
    "tax_code",
    "currency",
    "status",
    "created_on",
    "notes",
    "email",
    "phone",
];
pub(super) const CONTACT: &[&str] = &[
    "source_id",
    "client_source_id",
    "name",
    "role",
    "email",
    "phone",
    "notes",
];

/// The client status that archives; `client` and `prospect` are its kinds.
const ARCHIVED: &str = "archived";
const ACTIVE: &str = "active";

/// What later records take from a loaded client.
#[derive(Clone)]
pub(super) struct Party {
    pub(super) id: RecordId,
    pub(super) currency: Currency,
    pub(super) name: String,
    pub(super) company: Option<String>,
    pub(super) address: Option<String>,
    pub(super) country: Option<String>,
    pub(super) vat_id: Option<String>,
    pub(super) tax_code: Option<String>,
}

impl Converter<'_> {
    pub(super) fn clients(&mut self) -> Result<(), StageError> {
        for row in self.rows("client") {
            let id = row.staged.id;
            let created_at = {
                let day = row.date("created_on", &mut self.review);
                self.created(day)
            };
            let party = Party {
                id,
                currency: row.currency(&mut self.review).unwrap_or(self.base),
                name: self.named(&row, "name"),
                company: row.owned("company"),
                address: row.owned("address"),
                country: row.owned("country"),
                vat_id: row.owned("vat_number"),
                tax_code: row.owned("tax_code"),
            };
            let (kind, archived) = self.client_status(&row);
            self.records.clients.push(ClientRow {
                id,
                code: self.codes.next("CL").map_err(refused)?,
                display_name: party.name.clone(),
                default_currency: party.currency.code().as_str().to_owned(),
                created_at,
            });
            self.records.business.client_details.push(ClientDetailRow {
                client_id: id,
                company: party.company.clone(),
                country: party.country.clone(),
                vat_id: party.vat_id.clone(),
                locale: None,
                minimum_fee_minor: None,
                minimum_fee_scope: None,
                invoice_threshold_minor: None,
                invoice_period: None,
                pm_contact_id: None,
            });
            self.records.client_extras.push(ImportedClientRow {
                client_id: id,
                kind: kind.code().to_owned(),
                address: party.address.clone(),
                tax_code: party.tax_code.clone(),
                notes: row.owned("notes"),
                // The source does not say since when.
                archived_at: archived.then_some(self.at),
            });
            self.channels(&row, id, None);
            self.clients.insert(&row.staged.key, party);
        }
        Ok(())
    }

    fn client_status(&mut self, row: &Row<'_>) -> (PartyKind, bool) {
        let Some(source) = row.code("status") else {
            return (PartyKind::Client, false);
        };
        match source.code.as_str() {
            ACTIVE => (PartyKind::Client, false),
            ARCHIVED => (PartyKind::Client, true),
            other => match PartyKind::parse_code(other) {
                Some(kind) => (kind, false),
                None => {
                    self.review.keep(row, "status", ReviewReason::UnknownCode);
                    (PartyKind::Client, false)
                }
            },
        }
    }

    pub(super) fn contacts(&mut self) {
        for row in self.rows("contact") {
            let Some(client) = self.client_of(&row).map(|client| client.id) else {
                self.review.leave_out(&row, ReviewReason::MissingReference);
                continue;
            };
            let id = row.staged.id;
            let role = row.code("role").map(|role| {
                if !role.listed {
                    self.review.keep(&row, "role", ReviewReason::UnknownCode);
                }
                role.code
            });
            let name = self.named(&row, "name");
            self.records.business.contacts.push(ContactRow {
                id,
                client_id: client,
                name,
                role,
                created_at: self.at,
            });
            if let Some(text) = row.owned("notes") {
                self.records
                    .contact_notes
                    .push(ImportedNoteRow { owner_id: id, text });
            }
            self.channels(&row, client, Some(id));
        }
    }

    /// The client the row names.
    pub(super) fn client_of(&self, row: &Row<'_>) -> Option<&Party> {
        self.clients.get(row.text("client_source_id")?)
    }

    /// The name in `target`; without one the record goes by its source key.
    pub(super) fn named(&mut self, row: &Row<'_>, target: &str) -> String {
        row.owned(target).unwrap_or_else(|| {
            self.review.note(row, ReviewReason::Incomplete);
            row.staged.key.clone()
        })
    }

    fn channels(&mut self, row: &Row<'_>, client_id: RecordId, contact_id: Option<RecordId>) {
        for (target, kind) in [("email", ChannelKind::Email), ("phone", ChannelKind::Phone)] {
            let Some(value) = row.owned(target) else {
                continue;
            };
            self.records.business.party_channels.push(PartyChannelRow {
                id: derive_id(&format!("{}/{target}", row.staged.table), &row.staged.key),
                client_id,
                contact_id,
                kind: kind.code().to_owned(),
                value,
                primary: true,
                position: 1,
            });
        }
    }
}
