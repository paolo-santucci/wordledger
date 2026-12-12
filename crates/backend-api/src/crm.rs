//! Clients, prospects, contacts and marketing history: requests, views and the
//! [`CrmBackend`] contract of SP-spec 5.1.6 and 5.1.7.

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, HistoryKind, InvoicePeriod, MinimumFeeScope, PartyKind, UtcTimestamp};

use crate::{
    Amount, ChannelInput, ClientId, ClientQuery, Coded, ContactId, ContactQuery, Execution,
    FieldId, Fields, HistoryEntryId, HistoryQuery, IdempotencyKey, Outcome, Page, PageRequest,
    Patch, Result, reported,
};

/// Language of the documents and messages meant for a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locale {
    It,
    En,
}

/// The lowest charge agreed with a client, and what it applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinimumFee<S = MinimumFeeScope> {
    pub amount: Amount,
    pub scope: S,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewClient {
    pub kind: PartyKind,
    pub name: String,
    pub company: Option<String>,
    pub salutation: Option<String>,
    pub address: Option<String>,
    /// ISO 3166-1 alpha-2.
    pub country: Option<String>,
    pub website: Option<String>,
    pub application_info: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    pub notes: Option<String>,
    pub locale: Option<Locale>,
    #[serde(default)]
    pub emails: Vec<ChannelInput>,
    #[serde(default)]
    pub phones: Vec<ChannelInput>,
    /// Absent takes the default currency of the business.
    pub currency: Option<String>,
    pub minimum_fee: Option<MinimumFee>,
    pub invoice_threshold: Option<Amount>,
    pub invoice_period: Option<InvoicePeriod>,
    /// 0 to 365.
    pub payment_terms_days: Option<u16>,
}

impl Fields for NewClient {
    fn fields(&self) -> Vec<FieldId> {
        // No `..`: a new field must be reported before it compiles.
        let Self {
            kind: _,
            name: _,
            company,
            salutation,
            address,
            country,
            website,
            application_info,
            vat_id,
            tax_code,
            categories,
            notes,
            locale,
            emails,
            phones,
            currency,
            minimum_fee,
            invoice_threshold,
            invoice_period,
            payment_terms_days,
        } = self;
        reported(
            &[FieldId::ClientKind, FieldId::ClientName],
            &[
                (company.is_some(), FieldId::ClientCompany),
                (salutation.is_some(), FieldId::ClientSalutation),
                (address.is_some(), FieldId::ClientAddress),
                (country.is_some(), FieldId::ClientCountry),
                (website.is_some(), FieldId::ClientWebsite),
                (application_info.is_some(), FieldId::ClientApplicationInfo),
                (vat_id.is_some(), FieldId::ClientVatId),
                (tax_code.is_some(), FieldId::ClientTaxCode),
                (!categories.is_empty(), FieldId::ClientCategories),
                (notes.is_some(), FieldId::ClientNotes),
                (locale.is_some(), FieldId::ClientLocale),
                (!emails.is_empty(), FieldId::ClientEmails),
                (!phones.is_empty(), FieldId::ClientPhones),
                (currency.is_some(), FieldId::ClientCurrency),
                (minimum_fee.is_some(), FieldId::ClientMinimumFee),
                (invoice_threshold.is_some(), FieldId::ClientInvoiceThreshold),
                (invoice_period.is_some(), FieldId::ClientInvoicePeriod),
                (payment_terms_days.is_some(), FieldId::ClientPaymentTerms),
            ],
        )
    }
}

/// A change of currency restates the minimum fee and the invoice threshold in
/// the same patch, or clears them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub company: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub salutation: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub address: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub country: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub website: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub application_info: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub vat_id: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub tax_code: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub notes: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub locale: Patch<Locale>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emails: Option<Vec<ChannelInput>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phones: Option<Vec<ChannelInput>>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub pm_contact: Patch<ContactId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub minimum_fee: Patch<MinimumFee>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub invoice_threshold: Patch<Amount>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub invoice_period: Patch<InvoicePeriod>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub payment_terms_days: Patch<u16>,
}

impl Fields for ClientPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            name,
            company,
            salutation,
            address,
            country,
            website,
            application_info,
            vat_id,
            tax_code,
            categories,
            notes,
            locale,
            emails,
            phones,
            pm_contact,
            currency,
            minimum_fee,
            invoice_threshold,
            invoice_period,
            payment_terms_days,
        } = self;
        reported(
            &[],
            &[
                (name.is_some(), FieldId::ClientName),
                (!company.is_keep(), FieldId::ClientCompany),
                (!salutation.is_keep(), FieldId::ClientSalutation),
                (!address.is_keep(), FieldId::ClientAddress),
                (!country.is_keep(), FieldId::ClientCountry),
                (!website.is_keep(), FieldId::ClientWebsite),
                (!application_info.is_keep(), FieldId::ClientApplicationInfo),
                (!vat_id.is_keep(), FieldId::ClientVatId),
                (!tax_code.is_keep(), FieldId::ClientTaxCode),
                (categories.is_some(), FieldId::ClientCategories),
                (!notes.is_keep(), FieldId::ClientNotes),
                (!locale.is_keep(), FieldId::ClientLocale),
                (emails.is_some(), FieldId::ClientEmails),
                (phones.is_some(), FieldId::ClientPhones),
                (!pm_contact.is_keep(), FieldId::ClientPmContact),
                (currency.is_some(), FieldId::ClientCurrency),
                (!minimum_fee.is_keep(), FieldId::ClientMinimumFee),
                (
                    !invoice_threshold.is_keep(),
                    FieldId::ClientInvoiceThreshold,
                ),
                (!invoice_period.is_keep(), FieldId::ClientInvoicePeriod),
                (!payment_terms_days.is_keep(), FieldId::ClientPaymentTerms),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientView {
    pub id: ClientId,
    pub code: String,
    pub kind: Coded<PartyKind>,
    pub name: String,
    pub company: Option<String>,
    pub salutation: Option<String>,
    pub address: Option<String>,
    pub country: Option<String>,
    pub website: Option<String>,
    pub application_info: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub categories: Vec<String>,
    pub notes: Option<String>,
    pub locale: Option<Coded<Locale>>,
    pub emails: Vec<ChannelInput>,
    pub phones: Vec<ChannelInput>,
    pub currency: String,
    pub minimum_fee: Option<MinimumFee<Coded<MinimumFeeScope>>>,
    pub invoice_threshold: Option<Amount>,
    pub invoice_period: Option<Coded<InvoicePeriod>>,
    pub payment_terms_days: Option<u16>,
    pub pm_contact: Option<ContactId>,
    pub converted_at: Option<UtcTimestamp>,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientRow {
    pub id: ClientId,
    pub code: String,
    pub kind: Coded<PartyKind>,
    pub name: String,
    pub company: Option<String>,
    pub country: Option<String>,
    pub archived: bool,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewContact {
    pub client: ClientId,
    pub salutation: Option<String>,
    pub name: String,
    pub role: Option<String>,
    pub notes: Option<String>,
    #[serde(default)]
    pub emails: Vec<ChannelInput>,
    #[serde(default)]
    pub phones: Vec<ChannelInput>,
}

impl Fields for NewContact {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            salutation,
            name: _,
            role,
            notes,
            emails,
            phones,
        } = self;
        reported(
            &[FieldId::ContactClient, FieldId::ContactName],
            &[
                (salutation.is_some(), FieldId::ContactSalutation),
                (role.is_some(), FieldId::ContactRole),
                (notes.is_some(), FieldId::ContactNotes),
                (!emails.is_empty(), FieldId::ContactEmails),
                (!phones.is_empty(), FieldId::ContactPhones),
            ],
        )
    }
}

/// A contact never moves to another client.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactPatch {
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub salutation: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub role: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub notes: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emails: Option<Vec<ChannelInput>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phones: Option<Vec<ChannelInput>>,
}

impl Fields for ContactPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            salutation,
            name,
            role,
            notes,
            emails,
            phones,
        } = self;
        reported(
            &[],
            &[
                (!salutation.is_keep(), FieldId::ContactSalutation),
                (name.is_some(), FieldId::ContactName),
                (!role.is_keep(), FieldId::ContactRole),
                (!notes.is_keep(), FieldId::ContactNotes),
                (emails.is_some(), FieldId::ContactEmails),
                (phones.is_some(), FieldId::ContactPhones),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContactView {
    pub id: ContactId,
    pub client: ClientId,
    pub salutation: Option<String>,
    pub name: String,
    pub role: Option<String>,
    pub notes: Option<String>,
    pub emails: Vec<ChannelInput>,
    pub phones: Vec<ChannelInput>,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewHistoryEntry {
    pub client: ClientId,
    pub kind: HistoryKind,
    pub occurred_on: CivilDate,
    pub text: String,
    /// Follow-ups only.
    pub due_on: Option<CivilDate>,
}

impl Fields for NewHistoryEntry {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            kind: _,
            occurred_on: _,
            text: _,
            due_on,
        } = self;
        reported(
            &[
                FieldId::HistoryClient,
                FieldId::HistoryKind,
                FieldId::HistoryOccurredOn,
                FieldId::HistoryText,
            ],
            &[(due_on.is_some(), FieldId::HistoryDueOn)],
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurred_on: Option<CivilDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub due_on: Patch<CivilDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}

impl Fields for HistoryPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            occurred_on,
            text,
            due_on,
            done,
        } = self;
        reported(
            &[],
            &[
                (occurred_on.is_some(), FieldId::HistoryOccurredOn),
                (text.is_some(), FieldId::HistoryText),
                (!due_on.is_keep(), FieldId::HistoryDueOn),
                (done.is_some(), FieldId::HistoryDone),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryEntryView {
    pub id: HistoryEntryId,
    pub client: ClientId,
    pub kind: Coded<HistoryKind>,
    pub occurred_on: CivilDate,
    pub text: String,
    pub due_on: Option<CivilDate>,
    pub done_at: Option<UtcTimestamp>,
    pub revision: i64,
}

/// Clients, prospects, their contacts and marketing history. `rev` is the
/// revision the caller last read.
pub trait CrmBackend {
    /// `OperationId::ClientList`
    fn list_clients(&self, q: &ClientQuery, p: &PageRequest) -> Result<Page<ClientRow>>;
    /// `OperationId::ClientGet`
    fn client(&self, id: ClientId) -> Result<ClientView>;
    /// `OperationId::ClientCreate`
    fn create_client(&self, r: &NewClient, key: Option<&IdempotencyKey>) -> Result<ClientView>;
    /// `OperationId::ClientUpdate`
    fn update_client(&self, id: ClientId, rev: i64, p: &ClientPatch) -> Result<ClientView>;
    /// `OperationId::ClientConvertProspect`
    fn convert_prospect(&self, id: ClientId, rev: i64) -> Result<ClientView>;
    /// `OperationId::ClientArchive`
    fn archive_client(&self, id: ClientId, rev: i64, ex: Execution) -> Result<Outcome<ClientView>>;
    /// `OperationId::ClientUnarchive`
    fn unarchive_client(&self, id: ClientId, rev: i64) -> Result<ClientView>;

    /// `OperationId::ContactList`
    fn list_contacts(&self, q: &ContactQuery, p: &PageRequest) -> Result<Page<ContactView>>;
    /// `OperationId::ContactGet`
    fn contact(&self, id: ContactId) -> Result<ContactView>;
    /// `OperationId::ContactCreate`
    fn create_contact(&self, r: &NewContact, key: Option<&IdempotencyKey>) -> Result<ContactView>;
    /// `OperationId::ContactUpdate`
    fn update_contact(&self, id: ContactId, rev: i64, p: &ContactPatch) -> Result<ContactView>;
    /// `OperationId::ContactArchive`
    fn archive_contact(&self, id: ContactId, rev: i64) -> Result<ContactView>;
    /// `OperationId::ContactUnarchive`
    fn unarchive_contact(&self, id: ContactId, rev: i64) -> Result<ContactView>;

    /// `OperationId::HistoryList`
    fn list_history(&self, q: &HistoryQuery, p: &PageRequest) -> Result<Page<HistoryEntryView>>;
    /// `OperationId::HistoryCreate`
    fn create_history_entry(
        &self,
        r: &NewHistoryEntry,
        key: Option<&IdempotencyKey>,
    ) -> Result<HistoryEntryView>;
    /// `OperationId::HistoryUpdate`
    fn update_history_entry(
        &self,
        id: HistoryEntryId,
        rev: i64,
        p: &HistoryPatch,
    ) -> Result<HistoryEntryView>;
}
