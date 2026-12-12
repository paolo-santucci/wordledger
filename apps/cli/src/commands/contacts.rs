use wl_backend_api::{
    BusinessBackend, ClientId, ContactId, ContactPatch, ContactQuery, NewContact, RecordId,
};

use super::unsupported;
use crate::args::{Archived, Create, Paging, Revised, Target, Update, record_id};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Contacts {
    List(List) => ContactList,
    Show(Target) => ContactGet,
    Create(Create) => ContactCreate,
    Update(Update) => ContactUpdate,
    Archive(Revised) => ContactArchive,
    Unarchive(Revised) => ContactUnarchive,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_parser = record_id)]
    client: RecordId,
    #[command(flatten)]
    archived: Archived,
    #[command(flatten)]
    page: Paging,
}

pub fn run<B: BusinessBackend>(_backend: &B, action: Contacts) -> Result<Reply, Failure> {
    match action {
        Contacts::List(list) => {
            let query = ContactQuery {
                client: ClientId(list.client),
                archived: list.archived.filter(),
            };
            unsupported((query, list.page.request()))
        }
        Contacts::Show(target) => unsupported(ContactId(target.id)),
        Contacts::Create(create) => {
            let request: NewContact = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((request, create.key.key()))
        }
        Contacts::Update(update) => {
            let patch: ContactPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((ContactId(record.target.id), record.expected_revision, patch))
        }
        Contacts::Archive(record) | Contacts::Unarchive(record) => {
            unsupported((ContactId(record.target.id), record.expected_revision))
        }
    }
}
