//! The clients calls, run on the worker thread.

use wl_backend_api::{
    BackendError, BusinessBackend, ClientId, ClientPatch, ClientQuery, ClientRow, ClientView,
    ContactId, ContactPatch, ContactQuery, ContactView, Cursor, Execution, HistoryEntryId,
    HistoryEntryView, HistoryPatch, HistoryQuery, MAX_PAGE_SIZE, NewClient, NewContact,
    NewHistoryEntry, Outcome, Page, PageRequest, UserConfirmed,
};

use crate::messages::Failure;

/// What the views ask for.
pub enum Request {
    List(ClientQuery, PageRequest),
    Client(ClientId),
    Create(Box<NewClient>),
    Update(ClientId, i64, Box<ClientPatch>),
    Convert(ClientId, i64),
    /// Sent only after the owner confirmed it (C51).
    Archive(ClientId, i64),
    Unarchive(ClientId, i64),
    Contacts(ContactQuery, PageRequest),
    /// The contacts the picker offers.
    Choices(ContactQuery, PageRequest),
    Contact(ContactId),
    CreateContact(Box<NewContact>),
    UpdateContact(ContactId, i64, Box<ContactPatch>),
    /// Sent only after the owner confirmed it (C51).
    ArchiveContact(ContactId, i64),
    UnarchiveContact(ContactId, i64),
    History(HistoryQuery, PageRequest),
    /// One entry as it is stored now; the contract only lists them.
    HistoryEntry(ClientId, HistoryEntryId),
    CreateHistory(Box<NewHistoryEntry>),
    UpdateHistory(HistoryEntryId, i64, Box<HistoryPatch>),
}

/// What the backend answered.
pub enum Reply {
    Clients(Page<ClientRow>),
    Client(Box<ClientView>),
    Contacts(Page<ContactView>),
    Contact(Box<ContactView>),
    History(Page<HistoryEntryView>),
    Entry(Box<HistoryEntryView>),
}

pub fn handle(backend: &impl BusinessBackend, request: Request) -> Result<Reply, Failure> {
    use Request as R;
    let client = |view| Reply::Client(Box::new(view));
    let contact = |view| Reply::Contact(Box::new(view));
    let entry = |view| Reply::Entry(Box::new(view));
    let reply = match request {
        R::List(query, page) => backend.list_clients(&query, &page).map(Reply::Clients),
        R::Client(id) => backend.client(id).map(client),
        // The form allows one save in flight, so no idempotency key is needed.
        R::Create(new) => backend.create_client(&new, None).map(client),
        R::Update(id, revision, patch) => backend.update_client(id, revision, &patch).map(client),
        R::Convert(id, revision) => backend.convert_prospect(id, revision).map(client),
        R::Archive(id, revision) => {
            let owner = Execution::Owner(UserConfirmed::by_owner());
            let outcome = backend.archive_client(id, revision, owner);
            outcome.and_then(applied).map(client)
        }
        R::Unarchive(id, revision) => backend.unarchive_client(id, revision).map(client),
        R::Contacts(query, page) | R::Choices(query, page) => {
            backend.list_contacts(&query, &page).map(Reply::Contacts)
        }
        R::Contact(id) => backend.contact(id).map(contact),
        R::CreateContact(new) => backend.create_contact(&new, None).map(contact),
        R::UpdateContact(id, revision, patch) => {
            backend.update_contact(id, revision, &patch).map(contact)
        }
        R::ArchiveContact(id, revision) => backend.archive_contact(id, revision).map(contact),
        R::UnarchiveContact(id, revision) => backend.unarchive_contact(id, revision).map(contact),
        R::History(query, page) => backend.list_history(&query, &page).map(Reply::History),
        R::HistoryEntry(client, id) => find_entry(backend, client, id).map(entry),
        R::CreateHistory(new) => backend.create_history_entry(&new, None).map(entry),
        R::UpdateHistory(id, revision, patch) => backend
            .update_history_entry(id, revision, &patch)
            .map(entry),
    };
    reply.map_err(Failure::from)
}

/// An owner execution writes; a plan in its place is not a change.
fn applied<T>(outcome: Outcome<T>) -> Result<T, BackendError> {
    match outcome {
        Outcome::Applied(value) => Ok(value),
        Outcome::Planned(_) => Err(BackendError::Unsupported),
    }
}

/// Reads the history of the client page by page until the entry is found.
fn find_entry(
    backend: &impl BusinessBackend,
    client: ClientId,
    id: HistoryEntryId,
) -> Result<HistoryEntryView, BackendError> {
    let query = HistoryQuery {
        client,
        open_follow_ups_only: false,
    };
    let mut cursor: Option<Cursor> = None;
    loop {
        let request = PageRequest {
            limit: Some(MAX_PAGE_SIZE),
            cursor,
        };
        let page = backend.list_history(&query, &request)?;
        if let Some(found) = page.rows.into_iter().find(|entry| entry.id == id) {
            return Ok(found);
        }
        cursor = Some(page.next.ok_or(BackendError::NotFound)?);
    }
}
