//! Clients, contacts, their channels and marketing history, as stored: codes
//! are raw text and revisions carry no dataset epoch.

use wl_backend_api::{
    ClientId, ClientQuery, ContactId, ContactQuery, HistoryEntryId, HistoryQuery, Result,
};
use wl_domain::{ChannelKind, CivilDate, HumanCode, RecordId, UtcTimestamp};

use crate::query::Keyset;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredClient {
    pub id: ClientId,
    pub code: HumanCode,
    pub kind: String,
    pub name: String,
    pub company: Option<String>,
    pub salutation: Option<String>,
    pub address: Option<String>,
    pub country: Option<String>,
    pub website: Option<String>,
    pub application_info: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub notes: Option<String>,
    pub locale: Option<String>,
    pub currency: String,
    pub minimum_fee_minor: Option<i64>,
    pub minimum_fee_scope: Option<String>,
    pub invoice_threshold_minor: Option<i64>,
    pub invoice_period: Option<String>,
    pub payment_terms_days: Option<u16>,
    pub pm_contact: Option<ContactId>,
    pub converted_at: Option<UtcTimestamp>,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredContact {
    pub id: ContactId,
    pub client: ClientId,
    pub salutation: Option<String>,
    pub name: String,
    pub role: Option<String>,
    pub notes: Option<String>,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// Whose channels: the client's own, or one of its contacts'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelOwner {
    pub client: ClientId,
    pub contact: Option<ContactId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChannel {
    pub id: RecordId,
    pub value: String,
    pub label: Option<String>,
    pub primary: bool,
    pub position: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredHistoryEntry {
    pub id: HistoryEntryId,
    pub client: ClientId,
    pub kind: String,
    pub occurred_on: CivilDate,
    pub text: String,
    pub due_on: Option<CivilDate>,
    pub done_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// `update_*` writes the whole row, whose revision the caller has advanced.
pub trait CrmTx {
    fn client(&mut self, id: ClientId) -> Result<Option<StoredClient>>;
    fn list_clients(
        &mut self,
        query: &ClientQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredClient>>;
    fn insert_client(&mut self, client: &StoredClient) -> Result<()>;
    fn update_client(&mut self, client: &StoredClient) -> Result<()>;

    fn contact(&mut self, id: ContactId) -> Result<Option<StoredContact>>;
    fn list_contacts(
        &mut self,
        query: &ContactQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredContact>>;
    fn insert_contact(&mut self, contact: &StoredContact) -> Result<()>;
    fn update_contact(&mut self, contact: &StoredContact) -> Result<()>;

    fn history_entry(&mut self, id: HistoryEntryId) -> Result<Option<StoredHistoryEntry>>;
    fn list_history(
        &mut self,
        query: &HistoryQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredHistoryEntry>>;
    fn insert_history_entry(&mut self, entry: &StoredHistoryEntry) -> Result<()>;
    fn update_history_entry(&mut self, entry: &StoredHistoryEntry) -> Result<()>;

    fn channels(&mut self, owner: ChannelOwner, kind: ChannelKind) -> Result<Vec<StoredChannel>>;
    /// Replaces every channel of `owner` of this `kind`.
    fn replace_channels(
        &mut self,
        owner: ChannelOwner,
        kind: ChannelKind,
        channels: &[StoredChannel],
    ) -> Result<()>;
    fn categories(&mut self, client: ClientId) -> Result<Vec<String>>;
    fn replace_categories(&mut self, client: ClientId, categories: &[String]) -> Result<()>;
}
