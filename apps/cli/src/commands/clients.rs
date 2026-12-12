use wl_backend_api::{BusinessBackend, ClientId, ClientPatch, ClientQuery, NewClient, PartyKind};

use crate::args::{Archived, ConfirmedRevised, Create, Paging, Revised, Target, Update};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Clients {
    List(List) => ClientList,
    Show(Target) => ClientGet,
    Create(Create) => ClientCreate,
    Update(Update) => ClientUpdate,
    /// Turn a prospect into a client.
    Convert(Revised) => ClientConvertProspect,
    Archive(ConfirmedRevised) => ClientArchive,
    Unarchive(Revised) => ClientUnarchive,
});

fn party_kind(text: &str) -> Result<PartyKind, serde_json::Error> {
    serde_json::from_value(text.into())
}

#[derive(Debug, clap::Args)]
pub struct List {
    /// client or prospect.
    #[arg(long, value_parser = party_kind)]
    kind: Option<PartyKind>,
    /// Part of a code, name or company.
    #[arg(long)]
    search: Option<String>,
    #[command(flatten)]
    archived: Archived,
    #[command(flatten)]
    page: Paging,
}

pub fn run<B: BusinessBackend>(backend: &B, action: Clients) -> Result<Reply, Failure> {
    match action {
        Clients::List(list) => {
            let query = ClientQuery {
                kind: list.kind,
                archived: list.archived.filter(),
                search: list.search,
            };
            Reply::of(&backend.list_clients(&query, &list.page.request())?)
        }
        Clients::Show(target) => Reply::of(&backend.client(ClientId(target.id))?),
        Clients::Create(create) => {
            let request: NewClient = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.create_client(&request, create.key.key().as_ref())?)
        }
        Clients::Update(update) => {
            let patch: ClientPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = ClientId(record.target.id);
            Reply::of(&backend.update_client(id, record.expected_revision, &patch)?)
        }
        Clients::Convert(record) => {
            let id = ClientId(record.target.id);
            Reply::of(&backend.convert_prospect(id, record.expected_revision)?)
        }
        Clients::Archive(archive) => {
            let record = archive.record;
            let id = ClientId(record.target.id);
            let execution = archive.confirmation.execution();
            Reply::of(&backend.archive_client(id, record.expected_revision, execution)?)
        }
        Clients::Unarchive(record) => {
            let id = ClientId(record.target.id);
            Reply::of(&backend.unarchive_client(id, record.expected_revision)?)
        }
    }
}
