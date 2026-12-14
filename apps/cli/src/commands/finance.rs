//! Client accounts, period summaries, valuation and their exports.

use wl_backend_api::{
    AccountQuery, BusinessBackend, CivilDate, ClientId, RateOverride, RecordId, ReportKind,
    SummaryQuery, ValuationQuery,
};

use crate::args::{Paging, civil_date, record_id};
use crate::commands::Answer;
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Account {
    Show(AccountAsOf) => AccountGet,
    Activity(Activity) => AccountActivity,
});

subcommands!(Finance {
    Summary(Summary) => FinanceSummary,
    /// Realized exchange differences of a period.
    Fx(Fx) => FinanceRealizedFx,
    /// Open positions valued at the rates of a date.
    Exposure(Exposure) => FinanceValuation,
    /// Print a report as CSV or JSON, chosen with `--format`.
    #[command(subcommand)]
    Export(Export) => FinanceExport,
    Today(Today) => FinanceToday,
});

#[derive(Debug, clap::Subcommand)]
pub enum Export {
    Summary(Summary),
    Fx(Period),
    Exposure(Exposure),
    Account(AccountAsOf),
}

#[derive(Debug, clap::Args)]
pub struct AccountAsOf {
    #[arg(value_parser = record_id)]
    client: RecordId,
    /// Today when absent.
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    as_of: Option<CivilDate>,
}

impl AccountAsOf {
    fn query(&self) -> AccountQuery {
        AccountQuery {
            client: ClientId(self.client),
            as_of: self.as_of,
        }
    }
}

#[derive(Debug, clap::Args)]
pub struct Activity {
    #[arg(value_parser = record_id)]
    client: RecordId,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Period {
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    from: CivilDate,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    to: CivilDate,
}

impl Period {
    fn query(&self, client: Option<RecordId>) -> SummaryQuery {
        SummaryQuery {
            from: self.from,
            to: self.to,
            client: client.map(ClientId),
        }
    }
}

#[derive(Debug, clap::Args)]
pub struct Summary {
    #[command(flatten)]
    period: Period,
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
}

impl Summary {
    fn query(&self) -> SummaryQuery {
        self.period.query(self.client)
    }
}

#[derive(Debug, clap::Args)]
pub struct Fx {
    #[command(flatten)]
    period: Period,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Exposure {
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    as_of: CivilDate,
    /// Value a currency at this rate instead; it is not stored.
    #[arg(long = "rate", value_name = "CUR=R", value_parser = rate_override)]
    overrides: Vec<RateOverride>,
}

impl Exposure {
    fn query(self) -> ValuationQuery {
        ValuationQuery {
            as_of: self.as_of,
            client: None,
            overrides: self.overrides,
        }
    }
}

/// Splits the text only; the backend judges the currency and the rate.
fn rate_override(text: &str) -> Result<RateOverride, String> {
    let (currency, rate) = text.split_once('=').ok_or("expected CUR=R")?;
    Ok(RateOverride {
        currency: currency.to_owned(),
        rate: rate.to_owned(),
    })
}

#[derive(Debug, clap::Args)]
pub struct Today {}

pub fn account<B: BusinessBackend>(backend: &B, action: Account) -> Result<Reply, Failure> {
    match action {
        Account::Show(account) => Reply::of(&backend.client_account(&account.query())?),
        Account::Activity(activity) => {
            let query = AccountQuery {
                client: ClientId(activity.client),
                as_of: None,
            };
            Reply::of(&backend.account_activity(&query, &activity.page.request())?)
        }
    }
}

pub fn run<B: BusinessBackend>(backend: &B, action: Finance) -> Result<Answer<'_>, Failure> {
    let reply = match action {
        Finance::Summary(summary) => Reply::of(&backend.financial_summary(&summary.query())?),
        Finance::Fx(fx) => {
            let query = fx.period.query(None);
            Reply::of(&backend.realized_fx(&query, &fx.page.request())?)
        }
        Finance::Exposure(exposure) => Reply::of(&backend.valuation(&exposure.query())?),
        Finance::Export(export) => return Ok(Answer::export(backend, report(export))),
        Finance::Today(Today {}) => Reply::of(&backend.finance_today()?),
    };
    reply.map(Answer::Reply)
}

fn report(export: Export) -> ReportKind {
    match export {
        Export::Summary(summary) => ReportKind::Summary(summary.query()),
        Export::Fx(period) => ReportKind::RealizedFx(period.query(None)),
        Export::Exposure(exposure) => ReportKind::Valuation(exposure.query()),
        Export::Account(account) => ReportKind::Account(account.query()),
    }
}
