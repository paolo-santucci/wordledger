//! Clients, contacts and marketing history.

use wl_backend_api::{
    BackendError, ClientId, ClientPatch, ClientQuery, ClientRow, ClientView, ContactId,
    ContactPatch, ContactQuery, ContactView, Execution, HistoryEntryId, HistoryEntryView,
    HistoryPatch, HistoryQuery, IdempotencyKey, NewClient, NewContact, NewHistoryEntry,
    OperationId, Outcome, Page, PageRequest, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_clients(
    backend: &LocalBackend,
    _q: &ClientQuery,
    _p: &PageRequest,
) -> Result<Page<ClientRow>> {
    runner(backend, OperationId::ClientList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn client(backend: &LocalBackend, _id: ClientId) -> Result<ClientView> {
    runner(backend, OperationId::ClientGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_client(
    backend: &LocalBackend,
    _r: &NewClient,
    _key: Option<&IdempotencyKey>,
) -> Result<ClientView> {
    runner(backend, OperationId::ClientCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_client(
    backend: &LocalBackend,
    _id: ClientId,
    _rev: i64,
    _p: &ClientPatch,
) -> Result<ClientView> {
    runner(backend, OperationId::ClientUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn convert_prospect(
    backend: &LocalBackend,
    _id: ClientId,
    _rev: i64,
) -> Result<ClientView> {
    runner(backend, OperationId::ClientConvertProspect)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_client(
    backend: &LocalBackend,
    _id: ClientId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<ClientView>> {
    runner(backend, OperationId::ClientArchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn unarchive_client(
    backend: &LocalBackend,
    _id: ClientId,
    _rev: i64,
) -> Result<ClientView> {
    runner(backend, OperationId::ClientUnarchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn list_contacts(
    backend: &LocalBackend,
    _q: &ContactQuery,
    _p: &PageRequest,
) -> Result<Page<ContactView>> {
    runner(backend, OperationId::ContactList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn contact(backend: &LocalBackend, _id: ContactId) -> Result<ContactView> {
    runner(backend, OperationId::ContactGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_contact(
    backend: &LocalBackend,
    _r: &NewContact,
    _key: Option<&IdempotencyKey>,
) -> Result<ContactView> {
    runner(backend, OperationId::ContactCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_contact(
    backend: &LocalBackend,
    _id: ContactId,
    _rev: i64,
    _p: &ContactPatch,
) -> Result<ContactView> {
    runner(backend, OperationId::ContactUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_contact(
    backend: &LocalBackend,
    _id: ContactId,
    _rev: i64,
) -> Result<ContactView> {
    runner(backend, OperationId::ContactArchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn unarchive_contact(
    backend: &LocalBackend,
    _id: ContactId,
    _rev: i64,
) -> Result<ContactView> {
    runner(backend, OperationId::ContactUnarchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn list_history(
    backend: &LocalBackend,
    _q: &HistoryQuery,
    _p: &PageRequest,
) -> Result<Page<HistoryEntryView>> {
    runner(backend, OperationId::HistoryList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_history_entry(
    backend: &LocalBackend,
    _r: &NewHistoryEntry,
    _key: Option<&IdempotencyKey>,
) -> Result<HistoryEntryView> {
    runner(backend, OperationId::HistoryCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_history_entry(
    backend: &LocalBackend,
    _id: HistoryEntryId,
    _rev: i64,
    _p: &HistoryPatch,
) -> Result<HistoryEntryView> {
    runner(backend, OperationId::HistoryUpdate)?;
    Err(BackendError::Unsupported)
}
