use wl_backend_api::{
    BusinessBackend, ClientId, ConversionTarget, NewQuote, QuoteDecision, QuoteId, QuotePatch,
    QuoteQuery, QuoteStatus, RecordId,
};

use super::unsupported;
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

fn decide(record: Revised, decision: QuoteDecision) -> Result<Reply, Failure> {
    unsupported((
        QuoteId(record.target.id),
        record.expected_revision,
        decision,
    ))
}

pub fn run<B: BusinessBackend>(_backend: &B, action: Quotes) -> Result<Reply, Failure> {
    match action {
        Quotes::List(list) => {
            let query = QuoteQuery {
                client: list.client.map(ClientId),
                status: list.status,
            };
            unsupported((query, list.page.request()))
        }
        Quotes::Show(target) => unsupported(QuoteId(target.id)),
        Quotes::Create(create) => {
            let request: NewQuote = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((request, create.key.key()))
        }
        Quotes::Update(update) => {
            let patch: QuotePatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((QuoteId(record.target.id), record.expected_revision, patch))
        }
        Quotes::Accept(record) => decide(record, QuoteDecision::Accept),
        Quotes::Reject(record) => decide(record, QuoteDecision::Reject),
        Quotes::Clone(clone) => unsupported((QuoteId(clone.target.id), clone.key.key())),
        Quotes::Convert(convert) => {
            let update = convert.update;
            let to: ConversionTarget = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((
                QuoteId(record.target.id),
                record.expected_revision,
                to,
                convert.key.key(),
            ))
        }
    }
}
