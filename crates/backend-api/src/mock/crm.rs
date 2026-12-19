//! The client and contact operations of the mock.

use super::*;

impl CrmBackend for MockBackend {
    fn list_clients(&self, q: &ClientQuery, p: &PageRequest) -> Result<Page<ClientRow>> {
        let state = self.lock()?;
        state
            .clients
            .page(p, |view| client_matches(view, q), client_row)
    }

    fn client(&self, id: ClientId) -> Result<ClientView> {
        self.lock()?.clients.get(id.0).cloned()
    }

    fn create_client(&self, r: &NewClient, key: Option<&IdempotencyKey>) -> Result<ClientView> {
        let mut state = self.lock()?;
        if let Some(original) = state.clients.replay(r, key)? {
            return Ok(original);
        }
        let id = state.next_id();
        let view = client_view(id, state.clients.next_code()?, r)?;
        state.clients.insert(id, &view, r, key);
        Ok(view)
    }

    fn update_client(&self, id: ClientId, rev: i64, p: &ClientPatch) -> Result<ClientView> {
        let mut state = self.lock()?;
        let mut view = state.clients.get(id.0)?.clone();
        require_revision(view.revision, rev)?;
        patch_client(&mut view, p)?;
        view.revision += 1;
        state.clients.rows.insert(id.0, view.clone());
        Ok(view)
    }

    by_revision! {
        fn convert_prospect(id: ClientId, rev: i64) -> ClientView;
        fn archive_client(id: ClientId, rev: i64, ex: Execution) -> Outcome<ClientView>;
        fn unarchive_client(id: ClientId, rev: i64) -> ClientView;
        fn update_contact(id: ContactId, rev: i64, p: &ContactPatch) -> ContactView;
        fn archive_contact(id: ContactId, rev: i64) -> ContactView;
        fn unarchive_contact(id: ContactId, rev: i64) -> ContactView;
        fn update_history_entry(id: HistoryEntryId, rev: i64, p: &HistoryPatch) -> HistoryEntryView;
    }

    by_id! {
        fn contact(id: ContactId) -> ContactView;
    }

    listed! {
        fn list_contacts(q: &ContactQuery, p: &PageRequest) -> Page<ContactView>;
        fn list_history(q: &HistoryQuery, p: &PageRequest) -> Page<HistoryEntryView>;
    }

    scripted! {
        fn create_contact(r: &NewContact, key: Option<&IdempotencyKey>) -> ContactView;
        fn create_history_entry(r: &NewHistoryEntry, key: Option<&IdempotencyKey>) -> HistoryEntryView;
    }
}
