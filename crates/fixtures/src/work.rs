//! Quotes, projects and the priced snapshots of jobs.
//!
//! The first job of each client is what that client's quote offers. By turns a
//! quote is converted into a project, converted into an independent job, or
//! left open.

use std::collections::BTreeMap;

use wl_domain::{
    BusinessRows, CivilDateTime, ClientRow, ConversionRow, CurrencyTable, DomainError, HumanCode,
    IdempotencyRow, JobDetailRow, JobRow, MembershipChangeRow, Money, PriceRow, PricingRow,
    ProjectRow, Quantity, QuoteItemRow, QuoteRow, RecordId, SpecialStatusLink,
};

use crate::attachments::sha256_hex;
use crate::catalogue::{Catalogue, GENERAL_CURRENCY};
use crate::parties::UNKNOWN_CURRENCY;
use crate::rng::Stamps;

/// Past the first job of each client, one job in this many keeps the shape of an
/// earlier schema.
const JOBS_PER_LEGACY: usize = 4;
const JOBS_PER_MEMBER: usize = 3;
const JOBS_PER_CONVERSION: usize = 20;
const JOBS_PER_STATUS: usize = 10;
const JOBS_PER_MINIMUM_FEE: usize = 7;
const PROJECTS_PER_STATUS: usize = 3;
const PROJECTS_PER_COMPLETION: usize = 6;
const OPEN_QUOTE_STATUSES: [&str; 4] = ["unknown", "received", "corrected", "rejected"];
const FLAT_ITEM_MINOR: i64 = 5_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Converted into a project.
    Project,
    /// Converted into an independent job.
    Independent,
    /// Not converted; the client also has a project of its own.
    Open,
}

fn outcome(client: usize) -> Outcome {
    match client % 4 {
        0 | 2 => Outcome::Project,
        1 => Outcome::Independent,
        _ => Outcome::Open,
    }
}

/// Where the first job of a client comes from.
#[derive(Clone, Copy, Default)]
struct Origin {
    quote: Option<RecordId>,
    item: Option<RecordId>,
}

/// What a client's jobs may refer to.
struct Account {
    project: Option<RecordId>,
    origin: Origin,
}

/// The rows each job or quote is built from.
pub struct Work<'a> {
    pub catalogue: Catalogue,
    pub clients: &'a [ClientRow],
    pub contacts: Vec<RecordId>,
}

impl Work<'_> {
    /// Turns jobs into priced ones, keeping their amounts, and adds what they
    /// refer to. Invoice lines must have been copied from the jobs before.
    pub fn generate(
        &self,
        rows: &mut BusinessRows,
        jobs: &mut [JobRow],
        stamps: &mut Stamps,
    ) -> Result<(), DomainError> {
        let mut accounts = Vec::with_capacity(self.clients.len());
        for (index, first_job) in jobs.iter().take(self.clients.len()).enumerate() {
            accounts.push(self.account(rows, index, first_job, stamps)?);
        }
        let owners: BTreeMap<RecordId, usize> = (self.clients.iter())
            .enumerate()
            .map(|(index, client)| (client.id, index))
            .collect();
        for (index, job) in jobs.iter_mut().enumerate() {
            let first = index < self.clients.len();
            let legacy = !first && index % JOBS_PER_LEGACY == 0;
            if legacy || job.currency == UNKNOWN_CURRENCY {
                continue;
            }
            let owner = *owners
                .get(&job.client_id)
                .ok_or(DomainError::InvalidValue)?;
            let detail = self.detail(rows, index, job, owner, &accounts[owner], stamps)?;
            rows.job_details.push(detail);
            job.unit_price_minor = 0;
        }
        Ok(())
    }

    /// The quote and project of one client, and its own price.
    fn account(
        &self,
        rows: &mut BusinessRows,
        index: usize,
        first_job: &JobRow,
        stamps: &mut Stamps,
    ) -> Result<Account, DomainError> {
        let client = &self.clients[index];
        let outcome = outcome(index);
        if index.is_multiple_of(4) {
            self.client_price(rows, index, first_job, stamps)?;
        }
        let (quote_id, created_at) = stamps.next()?;
        let items = self.items(rows, index, quote_id, first_job, stamps)?;
        let origin = Origin {
            quote: Some(quote_id),
            item: items.first().map(|item| item.id),
        };
        let project = match outcome {
            Outcome::Project => Some(self.project(rows, index, Some(quote_id), stamps)?),
            Outcome::Open => Some(self.project(rows, index, None, stamps)?),
            Outcome::Independent => None,
        };
        let converted = outcome != Outcome::Open;
        let status = if converted {
            "accepted"
        } else {
            OPEN_QUOTE_STATUSES[(index / 4) % OPEN_QUOTE_STATUSES.len()]
        };
        rows.quotes.push(QuoteRow {
            id: quote_id,
            code: HumanCode::new("QT", index as u64 + 1)?,
            client_id: client.id,
            contact_id: Some(self.contacts[index]),
            title: format!("Preventivo {}", first_job.title),
            currency: client.default_currency.clone(),
            status: status.to_owned(),
            requested_on: Some(created_at.date()),
            answered_on: (status != "unknown").then(|| created_at.date()),
            total_minor: items.iter().map(|item| item.amount_minor).sum(),
            converted_at: converted.then_some(created_at),
            conversion_target: converted.then(|| {
                let target = match outcome {
                    Outcome::Project => "project",
                    _ => "independent",
                };
                target.to_owned()
            }),
            project_id: project.filter(|_| outcome == Outcome::Project),
            created_at,
        });
        rows.quote_items.extend(items);
        if converted {
            rows.idempotency_records.push(IdempotencyRow {
                actor: "diagnostics".to_owned(),
                operation: "quote.convert".to_owned(),
                key: format!("fixture-{}", index + 1),
                payload_sha256: sha256_hex(quote_id.to_string().as_bytes()),
                result_ids: vec![first_job.id],
                created_at,
            });
        }
        Ok(Account {
            project,
            origin: if converted { origin } else { Origin::default() },
        })
    }

    fn client_price(
        &self,
        rows: &mut BusinessRows,
        index: usize,
        first_job: &JobRow,
        stamps: &mut Stamps,
    ) -> Result<(), DomainError> {
        let (service_id, _, general) = self.catalogue.service(index);
        let (id, created_at) = stamps.next()?;
        rows.prices.push(PriceRow {
            id,
            client_id: Some(first_job.client_id),
            service_id,
            unit_id: self.catalogue.words.id,
            currency: first_job.currency.clone(),
            unit_price: rate(&first_job.currency, first_job.unit_price_minor)?,
            copied_from_id: (first_job.currency == GENERAL_CURRENCY).then_some(general),
            created_at,
        });
        Ok(())
    }

    /// The first item is the first job. An open quote also offers a flat or a
    /// free one.
    fn items(
        &self,
        rows: &BusinessRows,
        index: usize,
        quote_id: RecordId,
        job: &JobRow,
        stamps: &mut Stamps,
    ) -> Result<Vec<QuoteItemRow>, DomainError> {
        let (service_id, group_id, _) = self.catalogue.service(index);
        let (id, _) = stamps.next()?;
        let mut items = vec![QuoteItemRow {
            id,
            quote_id,
            position: 1,
            name: job.title.clone(),
            service_group_id: Some(group_id),
            service_id: Some(service_id),
            quantity: job.quantity,
            pricing: self.snapshot(rows, index, job)?,
            amount_minor: job.amount_minor,
        }];
        if outcome(index) == Outcome::Open {
            let (id, _) = stamps.next()?;
            let free = index % 8 == 7;
            let amount_minor = if free { 0 } else { FLAT_ITEM_MINOR };
            items.push(QuoteItemRow {
                id,
                quote_id,
                position: 2,
                name: "Spese di segreteria".to_owned(),
                service_group_id: None,
                service_id: None,
                quantity: Quantity::parse("1")?,
                pricing: PricingRow {
                    mode: if free { "free" } else { "flat" }.to_owned(),
                    rate: (!free)
                        .then(|| rate(&job.currency, amount_minor))
                        .transpose()?,
                    unit: None,
                    conversion: None,
                    price_source: if free { "none" } else { "manual" }.to_owned(),
                    price_id: None,
                    minimum_fee_minor: (!free).then_some(amount_minor / 2),
                },
                amount_minor,
            });
        }
        Ok(items)
    }

    fn project(
        &self,
        rows: &mut BusinessRows,
        index: usize,
        origin_quote_id: Option<RecordId>,
        stamps: &mut Stamps,
    ) -> Result<RecordId, DomainError> {
        let (id, created_at) = stamps.next()?;
        let number = rows.projects.len();
        let completed = number % PROJECTS_PER_COMPLETION == 1;
        rows.projects.push(ProjectRow {
            id,
            code: HumanCode::new("PJ", number as u64 + 1)?,
            client_id: self.clients[index].id,
            name: format!("Progetto {}", number + 1),
            start_at: Some(CivilDateTime::new(created_at.date(), 9, 0)?),
            deadline_at: Some(CivilDateTime::new(created_at.date(), 18, 0)?),
            completed_at: completed
                .then(|| CivilDateTime::new(created_at.date(), 17, 0))
                .transpose()?,
            status: if completed { "completed" } else { "open" }.to_owned(),
            origin_quote_id,
            created_at,
        });
        if number.is_multiple_of(PROJECTS_PER_STATUS) {
            let assignable = &self.catalogue.statuses[1..];
            rows.project_special_statuses.push(SpecialStatusLink {
                owner_id: id,
                special_status_id: assignable[number % assignable.len()],
            });
        }
        Ok(id)
    }

    /// The pricing of one job, which its quote item holds too. The client's own
    /// price, where there is one, is that of its first job.
    fn snapshot(
        &self,
        rows: &BusinessRows,
        index: usize,
        job: &JobRow,
    ) -> Result<PricingRow, DomainError> {
        let first = index < self.clients.len();
        let own_price = first
            .then(|| (rows.prices.iter()).find(|row| row.client_id == Some(job.client_id)))
            .flatten()
            .map(|row| row.id);
        let conversion = (index % JOBS_PER_CONVERSION == JOBS_PER_CONVERSION - 1)
            .then(|| self.converted_from_pages(job.quantity))
            .transpose()?;
        let minimum = !first && index.is_multiple_of(JOBS_PER_MINIMUM_FEE);
        let source = if own_price.is_some() {
            "client"
        } else {
            "manual"
        };
        Ok(PricingRow {
            mode: "per_unit".to_owned(),
            rate: Some(rate(&job.currency, job.unit_price_minor)?),
            unit: Some(self.catalogue.words.clone()),
            conversion,
            price_source: source.to_owned(),
            price_id: own_price,
            minimum_fee_minor: minimum.then_some(job.amount_minor / 2),
        })
    }

    fn detail(
        &self,
        rows: &mut BusinessRows,
        index: usize,
        job: &JobRow,
        owner: usize,
        account: &Account,
        stamps: &mut Stamps,
    ) -> Result<JobDetailRow, DomainError> {
        let first = index < self.clients.len();
        let origin = if first {
            account.origin
        } else {
            Origin::default()
        };
        let member = origin.quote.is_some() || index.is_multiple_of(JOBS_PER_MEMBER);
        let project_id = account.project.filter(|_| member);
        if let Some(to) = project_id.filter(|_| origin.quote.is_none() && index.is_multiple_of(2)) {
            let (id, changed_at) = stamps.next()?;
            rows.membership_changes.push(MembershipChangeRow {
                id,
                job_id: job.id,
                from_project_id: None,
                to_project_id: Some(to),
                changed_at,
            });
        }
        if index.is_multiple_of(JOBS_PER_STATUS) {
            // For jobs only, or for both jobs and projects.
            let status = self.catalogue.statuses[(index / JOBS_PER_STATUS) % 2 * 2];
            rows.job_special_statuses.push(SpecialStatusLink {
                owner_id: job.id,
                special_status_id: status,
            });
        }
        let (service_id, group_id, _) = self.catalogue.service(owner);
        let day = job.created_at.date();
        let pricing = self.snapshot(rows, index, job)?;
        Ok(JobDetailRow {
            job_id: job.id,
            project_id,
            contact_id: Some(self.contacts[owner]),
            po_number: Some(format!("PO-{:06}", index + 1)),
            service_group_id: Some(group_id),
            service_id: Some(service_id),
            assigned_at: Some(CivilDateTime::new(day, 9, 0)?),
            deadline_at: Some(CivilDateTime::new(day, 18, 0)?),
            completed_at: (job.status == "delivered")
                .then(|| CivilDateTime::new(day, 17, 0))
                .transpose()?,
            cancelled_at: (job.status == "cancelled").then_some(job.created_at),
            origin_quote_id: origin.quote,
            origin_quote_item_id: origin.item,
            pricing,
        })
    }

    /// The pages that convert to exactly this many words.
    fn converted_from_pages(&self, words: Quantity) -> Result<ConversionRow, DomainError> {
        // Generated quantities have one decimal at most, and 1/250 is 0.004.
        let text = words.to_canonical_string();
        let (whole, tenth) = text.split_once('.').unwrap_or((&text, "0"));
        let tenths: u64 = format!("{whole}{tenth}")
            .parse()
            .map_err(|_| DomainError::InvalidValue)?;
        let ten_thousandths = tenths * 4;
        let pages = format!(
            "{}.{:04}",
            ten_thousandths / 10_000,
            ten_thousandths % 10_000
        );
        Ok(ConversionRow {
            source_quantity: Quantity::parse(trim_zeros(&pages))?,
            source_unit: self.catalogue.pages.clone(),
            ratio: self.catalogue.words_per_page,
        })
    }
}

/// Minor units as the canonical decimal text of a price.
fn rate(currency: &str, minor: i64) -> Result<String, DomainError> {
    let currency = CurrencyTable::builtin().get(currency)?;
    let text = Money::from_minor(currency, minor).to_canonical_string();
    Ok(trim_zeros(&text).to_owned())
}

fn trim_zeros(decimal: &str) -> &str {
    if decimal.contains('.') {
        decimal.trim_end_matches('0').trim_end_matches('.')
    } else {
        decimal
    }
}
