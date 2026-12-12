//! Not implemented yet: every method answers `Unsupported`.

use wl_application::{
    ChannelOwner, CrmTx, StoredChannel, StoredClient, StoredContact, StoredHistoryEntry,
    query::Keyset,
};
use wl_backend_api::{
    BackendError, ClientId, ClientQuery, ContactId, ContactQuery, HistoryEntryId, HistoryQuery,
    Result,
};
use wl_domain::ChannelKind;

use crate::SqliteBusinessTx;

impl CrmTx for SqliteBusinessTx<'_> {
    fn client(&mut self, _id: ClientId) -> Result<Option<StoredClient>> {
        Err(BackendError::Unsupported)
    }

    fn list_clients(
        &mut self,
        _query: &ClientQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredClient>> {
        Err(BackendError::Unsupported)
    }

    fn insert_client(&mut self, _client: &StoredClient) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_client(&mut self, _client: &StoredClient) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn contact(&mut self, _id: ContactId) -> Result<Option<StoredContact>> {
        Err(BackendError::Unsupported)
    }

    fn list_contacts(
        &mut self,
        _query: &ContactQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredContact>> {
        Err(BackendError::Unsupported)
    }

    fn insert_contact(&mut self, _contact: &StoredContact) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_contact(&mut self, _contact: &StoredContact) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn history_entry(&mut self, _id: HistoryEntryId) -> Result<Option<StoredHistoryEntry>> {
        Err(BackendError::Unsupported)
    }

    fn list_history(
        &mut self,
        _query: &HistoryQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredHistoryEntry>> {
        Err(BackendError::Unsupported)
    }

    fn insert_history_entry(&mut self, _entry: &StoredHistoryEntry) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_history_entry(&mut self, _entry: &StoredHistoryEntry) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn channels(&mut self, _owner: ChannelOwner, _kind: ChannelKind) -> Result<Vec<StoredChannel>> {
        Err(BackendError::Unsupported)
    }

    fn replace_channels(
        &mut self,
        _owner: ChannelOwner,
        _kind: ChannelKind,
        _channels: &[StoredChannel],
    ) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn categories(&mut self, _client: ClientId) -> Result<Vec<String>> {
        Err(BackendError::Unsupported)
    }

    fn replace_categories(&mut self, _client: ClientId, _categories: &[String]) -> Result<()> {
        Err(BackendError::Unsupported)
    }
}
