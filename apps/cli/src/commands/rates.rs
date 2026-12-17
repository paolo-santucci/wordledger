//! Exchange rates, and the read-only list of the document numbering.

use wl_backend_api::{
    BusinessBackend, CivilDate, ExchangeRateId, NewExchangeRate, Page, RateKey, RateQuery,
};

use crate::args::{Confirmation, Key, Paging, Revised, civil_date};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Rates {
    List(List) => FxRateList,
    /// The latest rate on or before a date.
    Suggest(Suggest) => FxRateSuggest,
    Add(Add) => FxRateAdd,
    /// Replace a rate, keeping the old one as history.
    Supersede(Supersede) => FxRateSupersede,
});

subcommands!(Numbering {
    List(NumberingList) => NumberingList,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long)]
    currency: Option<String>,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Suggest {
    currency: String,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    on: CivilDate,
}

#[derive(Debug, clap::Args)]
pub struct Rate {
    #[arg(long)]
    currency: String,
    /// Base-currency units per one unit of the currency.
    #[arg(long)]
    rate: String,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    rate_on: CivilDate,
}

impl Rate {
    fn request(self) -> NewExchangeRate {
        NewExchangeRate {
            currency: self.currency,
            rate: self.rate,
            rate_on: self.rate_on,
            note: None,
        }
    }
}

#[derive(Debug, clap::Args)]
pub struct Add {
    #[command(flatten)]
    rate: Rate,
    #[command(flatten)]
    key: Key,
    #[command(flatten)]
    confirmation: Confirmation,
}

#[derive(Debug, clap::Args)]
pub struct Supersede {
    #[command(flatten)]
    record: Revised,
    // The currency must be that of the replaced rate.
    #[command(flatten)]
    rate: Rate,
    #[command(flatten)]
    confirmation: Confirmation,
}

#[derive(Debug, clap::Args)]
pub struct NumberingList {}

pub fn run<B: BusinessBackend>(backend: &B, action: Rates) -> Result<Reply, Failure> {
    match action {
        Rates::List(list) => {
            let query = RateQuery {
                currency: list.currency,
            };
            Reply::of(&backend.list_rates(&query, &list.page.request())?)
        }
        Rates::Suggest(suggest) => {
            let key = RateKey {
                currency: suggest.currency,
                on: suggest.on,
            };
            Reply::of(&backend.suggest_rate(&key)?)
        }
        Rates::Add(add) => {
            let request = add.rate.request();
            let key = add.key.key();
            let execution = add.confirmation.execution();
            Reply::of(&backend.add_rate(&request, key.as_ref(), execution)?)
        }
        Rates::Supersede(supersede) => {
            let request = supersede.rate.request();
            let id = ExchangeRateId(supersede.record.target.id);
            let revision = supersede.record.expected_revision;
            let execution = supersede.confirmation.execution();
            Reply::of(&backend.supersede_rate(id, revision, &request, execution)?)
        }
    }
}

pub fn numbering<B: BusinessBackend>(backend: &B, action: Numbering) -> Result<Reply, Failure> {
    match action {
        // One row per sequence in every output format, as the other lists.
        Numbering::List(NumberingList {}) => Reply::of(&Page {
            rows: backend.list_numbering()?,
            next: None,
            total: None,
        }),
    }
}
