use wl_backend_api::{
    BusinessBackend, ClientId, HistoryEntryId, HistoryPatch, HistoryQuery, NewHistoryEntry,
    RecordId,
};

use super::unsupported;
use crate::args::{Create, Paging, Update, record_id};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(History {
    List(List) => HistoryList,
    Create(Create) => HistoryCreate,
    Update(Update) => HistoryUpdate,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_parser = record_id)]
    client: RecordId,
    /// Only the open follow-ups.
    #[arg(long, value_parser = ["open"])]
    status: Option<String>,
    #[command(flatten)]
    page: Paging,
}

pub fn run<B: BusinessBackend>(_backend: &B, action: History) -> Result<Reply, Failure> {
    match action {
        History::List(list) => {
            let query = HistoryQuery {
                client: ClientId(list.client),
                open_follow_ups_only: list.status.is_some(),
            };
            unsupported((query, list.page.request()))
        }
        History::Create(create) => {
            let request: NewHistoryEntry =
                create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((request, create.key.key()))
        }
        History::Update(update) => {
            let patch: HistoryPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((
                HistoryEntryId(record.target.id),
                record.expected_revision,
                patch,
            ))
        }
    }
}
