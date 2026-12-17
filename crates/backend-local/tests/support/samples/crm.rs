//! Clients, contacts and history.

use super::*;

pub(super) fn clients(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ClientList => {
            let (page, error) = page_of_none();
            let query = ClientQuery::default;
            both(
                external(move |b| b.list_clients(&query(), &PageRequest::default()).map(drop)),
                external(move |b| b.list_clients(&query(), &page).map(drop)),
                error,
            )
        }
        Op::ClientGet => {
            let id = world.client().id;
            both(
                external(move |b| b.client(id).map(drop)),
                external(|b| b.client(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ClientCreate => {
            let request = new_client(&world.name());
            both(
                external(move |b| b.create_client(&request, key("client").as_ref()).map(drop)),
                external(|b| b.create_client(&new_client(""), None).map(drop)),
                missing(FieldId::ClientName),
            )
        }
        Op::ClientUpdate => {
            let view = world.client();
            let patch = ClientPatch {
                name: Some(world.name()),
                ..ClientPatch::default()
            };
            let stale = patch.clone();
            both(
                external(move |b| b.update_client(view.id, view.revision, &patch).map(drop)),
                external(move |b| {
                    b.update_client(view.id, view.revision + NEVER_READ, &stale)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::ClientConvertProspect => {
            let view = world.prospect();
            both(
                external(move |b| b.convert_prospect(view.id, view.revision).map(drop)),
                external(move |b| {
                    b.convert_prospect(view.id, view.revision + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::ClientArchive => {
            let view = world.client();
            let archive = |revision: i64| {
                external(move |b| confirmed(|ex| b.archive_client(view.id, revision, ex)))
            };
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ClientUnarchive => {
            let view = world.client();
            let archived = applied(world.gui.archive_client(view.id, view.revision, by_owner()));
            let unarchive =
                |revision| external(move |b| b.unarchive_client(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a client operation"),
    }
}

/// Contacts and marketing history.
pub(super) fn relations(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ContactList => {
            let query = ContactQuery {
                client: world.client().id,
                archived: Default::default(),
            };
            let (page, error) = page_of_none();
            let again = query.clone();
            both(
                external(move |b| b.list_contacts(&query, &PageRequest::default()).map(drop)),
                external(move |b| b.list_contacts(&again, &page).map(drop)),
                error,
            )
        }
        Op::ContactGet => {
            let id = world.contact().id;
            both(
                external(move |b| b.contact(id).map(drop)),
                external(|b| b.contact(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ContactCreate => {
            let client = world.client().id;
            let request = new_contact(client, &world.name());
            both(
                external(move |b| {
                    b.create_contact(&request, key("contact").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_contact(&new_contact(client, ""), None).map(drop)),
                missing(FieldId::ContactName),
            )
        }
        Op::ContactUpdate => {
            let view = world.contact();
            let update = |revision| {
                let patch = ContactPatch {
                    name: Some("Synthetic renamed".into()),
                    ..ContactPatch::default()
                };
                external(move |b| b.update_contact(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ContactArchive => {
            let view = world.contact();
            let archive =
                |revision| external(move |b| b.archive_contact(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ContactUnarchive => {
            let view = world.contact();
            let archived = world.gui.archive_contact(view.id, view.revision).unwrap();
            let unarchive =
                |revision| external(move |b| b.unarchive_contact(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::HistoryList => {
            let query = HistoryQuery {
                client: world.client().id,
                open_follow_ups_only: false,
            };
            let (page, error) = page_of_none();
            let again = query.clone();
            both(
                external(move |b| b.list_history(&query, &PageRequest::default()).map(drop)),
                external(move |b| b.list_history(&again, &page).map(drop)),
                error,
            )
        }
        Op::HistoryCreate => {
            let client = world.client().id;
            let request = new_entry(client, &world.name());
            both(
                external(move |b| {
                    b.create_history_entry(&request, key("history").as_ref())
                        .map(drop)
                }),
                external(move |b| {
                    b.create_history_entry(&new_entry(client, ""), None)
                        .map(drop)
                }),
                missing(FieldId::HistoryText),
            )
        }
        Op::HistoryUpdate => {
            let view = world.entry();
            let update = |revision| {
                let patch = HistoryPatch {
                    text: Some("Synthetic revised".into()),
                    ..HistoryPatch::default()
                };
                external(move |b| b.update_history_entry(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a contact or history operation"),
    }
}
