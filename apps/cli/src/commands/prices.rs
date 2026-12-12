use wl_backend_api::{
    BusinessBackend, ClientId, CopyPrices, ItemPreview, NewPrice, PriceId, PriceKey, PricePatch,
    PriceQuery, PriceScope, RecordId,
};

use crate::args::{
    Archived, ConfirmedCreate, ConfirmedRevised, ConfirmedUpdate, InputFile, Paging, Target,
    record_id,
};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Prices {
    List(List) => PriceList,
    Show(Target) => PriceGet,
    Create(ConfirmedCreate) => PriceCreate,
    Update(ConfirmedUpdate) => PriceUpdate,
    Archive(ConfirmedRevised) => PriceArchive,
    Unarchive(ConfirmedRevised) => PriceUnarchive,
    /// Copy prices to a client.
    Copy(ConfirmedCreate) => PriceCopyToClient,
    /// Find the price that applies.
    Resolve(InputFile) => PriceResolve,
    /// Price an item without storing it.
    Preview(InputFile) => PricePreviewItem,
});

#[derive(Debug, clap::Args)]
pub struct List {
    /// Only the prices of this client.
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    #[command(flatten)]
    archived: Archived,
    #[command(flatten)]
    page: Paging,
}

pub fn run<B: BusinessBackend>(backend: &B, action: Prices) -> Result<Reply, Failure> {
    match action {
        Prices::List(list) => {
            let scope = list
                .client
                .map_or(PriceScope::All, |id| PriceScope::Client(ClientId(id)));
            let query = PriceQuery {
                scope,
                service: None,
                archived: list.archived.filter(),
            };
            Reply::of(&backend.list_prices(&query, &list.page.request())?)
        }
        Prices::Show(target) => Reply::of(&backend.price(PriceId(target.id))?),
        Prices::Create(confirmed) => {
            let create = confirmed.create;
            let request: NewPrice = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.create_price(&request, key.as_ref(), execution)?)
        }
        Prices::Update(confirmed) => {
            let update = confirmed.update;
            let patch: PricePatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = PriceId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.update_price(id, record.expected_revision, &patch, execution)?)
        }
        Prices::Archive(confirmed) => {
            let record = confirmed.record;
            let id = PriceId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.archive_price(id, record.expected_revision, execution)?)
        }
        Prices::Unarchive(confirmed) => {
            let record = confirmed.record;
            let id = PriceId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.unarchive_price(id, record.expected_revision, execution)?)
        }
        Prices::Copy(confirmed) => {
            let create = confirmed.create;
            let request: CopyPrices = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.copy_prices_to_client(&request, key.as_ref(), execution)?)
        }
        Prices::Resolve(input) => {
            let request: PriceKey = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.resolve_price(&request)?)
        }
        Prices::Preview(input) => {
            let request: ItemPreview = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.preview_item(&request)?)
        }
    }
}
