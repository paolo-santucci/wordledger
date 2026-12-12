use wl_backend_api::{BusinessBackend, ClientId, ClientPatch, ClientQuery, NewClient, PartyKind};

use super::unsupported;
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

pub fn run<B: BusinessBackend>(_backend: &B, action: Clients) -> Result<Reply, Failure> {
    match action {
        Clients::List(list) => {
            let query = ClientQuery {
                kind: list.kind,
                archived: list.archived.filter(),
                search: list.search,
            };
            unsupported((query, list.page.request()))
        }
        Clients::Show(target) => unsupported(ClientId(target.id)),
        Clients::Create(create) => {
            let request: NewClient = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((request, create.key.key()))
        }
        Clients::Update(update) => {
            let patch: ClientPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((ClientId(record.target.id), record.expected_revision, patch))
        }
        Clients::Convert(record) | Clients::Unarchive(record) => {
            unsupported((ClientId(record.target.id), record.expected_revision))
        }
        Clients::Archive(archive) => {
            let record = archive.record;
            unsupported((
                ClientId(record.target.id),
                record.expected_revision,
                archive.confirmation.execution(),
            ))
        }
    }
}
