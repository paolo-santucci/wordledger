use wl_backend_api::{
    BusinessBackend, ClientId, ConversionTarget, NewQuote, QuoteDecision, QuoteId, QuotePatch,
    QuoteQuery, QuoteStatus, RecordId,
};

use crate::args::{Create, Key, Paging, Revised, Target, Update, record_id};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Quotes {
    List(List) => QuoteList,
    Show(Target) => QuoteGet,
    Create(Create) => QuoteCreate,
    Update(Update) => QuoteUpdate,
    Accept(Revised) => QuoteDecide,
    Reject(Revised) => QuoteDecide,
    Clone(CloneQuote) => QuoteClone,
    /// Turn an accepted quote into jobs.
    Convert(Convert) => QuoteConvert,
});

fn quote_status(text: &str) -> Result<QuoteStatus, serde_json::Error> {
    serde_json::from_value(text.into())
}

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    #[arg(long, value_parser = quote_status)]
    status: Option<QuoteStatus>,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct CloneQuote {
    #[command(flatten)]
    target: Target,
    #[command(flatten)]
    key: Key,
}

#[derive(Debug, clap::Args)]
pub struct Convert {
    #[command(flatten)]
    update: Update,
    #[command(flatten)]
    key: Key,
}

fn decide<B: BusinessBackend>(
    backend: &B,
    record: Revised,
    decision: QuoteDecision,
) -> Result<Reply, Failure> {
    let id = QuoteId(record.target.id);
    Reply::of(&backend.decide_quote(id, record.expected_revision, decision)?)
}

pub fn run<B: BusinessBackend>(backend: &B, action: Quotes) -> Result<Reply, Failure> {
    match action {
        Quotes::List(list) => {
            let query = QuoteQuery {
                client: list.client.map(ClientId),
                status: list.status,
            };
            Reply::of(&backend.list_quotes(&query, &list.page.request())?)
        }
        Quotes::Show(target) => Reply::of(&backend.quote(QuoteId(target.id))?),
        Quotes::Create(create) => {
            let request: NewQuote = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_quote(&request, key.as_ref())?)
        }
        Quotes::Update(update) => {
            let patch: QuotePatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = QuoteId(record.target.id);
            Reply::of(&backend.update_quote(id, record.expected_revision, &patch)?)
        }
        Quotes::Accept(record) => decide(backend, record, QuoteDecision::Accept),
        Quotes::Reject(record) => decide(backend, record, QuoteDecision::Reject),
        Quotes::Clone(clone) => {
            let key = clone.key.key();
            Reply::of(&backend.clone_quote(QuoteId(clone.target.id), key.as_ref())?)
        }
        Quotes::Convert(convert) => {
            let update = convert.update;
            let to: ConversionTarget = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = QuoteId(record.target.id);
            let key = convert.key.key();
            Reply::of(&backend.convert_quote(id, record.expected_revision, to, key.as_ref())?)
        }
    }
}
