//! Jobs and quotes.

use std::collections::BTreeMap;

use wl_backend_api::ReviewReason;
use wl_domain::{
    CodeSet, Currency, HumanCode, ImportedNoteRow, JobDetailRow, JobRow, JobStatus, Money,
    PriceSource, PricingMode, PricingRow, ProjectRow, Quantity, QuoteItemRow, QuoteRow,
    QuoteStatus, RecordId, UnitPrice, WorkStatus, price_item,
};

use super::row::Row;
use super::{Converter, Owned, refused};
use crate::stage::{StageError, derive_id};

pub(super) const PROJECT: &[&str] = &[
    "source_id",
    "client_source_id",
    "name",
    "status",
    "started_on",
    "deadline_on",
    "completed_on",
];
pub(super) const JOB: &[&str] = &[
    "source_id",
    "client_source_id",
    "invoice_source_id",
    "project_source_id",
    "contact_source_id",
    "service",
    "title",
    "status",
    "currency",
    "words",
    "quantity",
    "unit",
    "rate",
    "total",
    "po_number",
    "opened_on",
    "deadline_on",
    "completed_on",
    "notes",
];
pub(super) const QUOTE: &[&str] = &[
    "source_id",
    "client_source_id",
    "job_source_id",
    "title",
    "status",
    "currency",
    "total",
    "requested_on",
    "answered_on",
];
pub(super) const QUOTE_ITEM: &[&str] = &[
    "source_id",
    "quote_source_id",
    "name",
    "service",
    "unit",
    "words",
    "quantity",
    "rate",
    "total",
];

/// The pricing mode of a job the source gives no amount for. It is no mode of
/// the application, so the job shows as needing review and cannot be billed
/// at zero.
const UNKNOWN_MODE: &str = "unknown";
const SINGLE: &str = "1";
const NOTHING: &str = "0";

/// What invoices and quotes take from a loaded job.
pub(super) struct Job {
    pub(super) id: RecordId,
    pub(super) client: RecordId,
    pub(super) code: HumanCode,
    pub(super) title: String,
    pub(super) invoice: Option<String>,
    pub(super) currency: Currency,
    pub(super) quantity: Quantity,
    pub(super) pricing: PricingRow,
    pub(super) amount_minor: i64,
}

struct Priced {
    quantity: Quantity,
    pricing: PricingRow,
    amount_minor: i64,
}

impl Converter<'_> {
    pub(super) fn projects(&mut self) -> Result<(), StageError> {
        // A project without a client of its own has the one of its first job.
        let mut by_jobs = BTreeMap::new();
        for row in self.rows("job") {
            if let (Some(project), Some(client)) =
                (row.reference("project_source_id"), self.client_of(&row))
            {
                by_jobs.entry(project).or_insert(client.id);
            }
        }
        for row in self.rows("project") {
            let own = self.client_of(&row).map(|client| client.id);
            let Some(client) = own.or(by_jobs.get(row.staged.key.as_str()).copied()) else {
                self.review.leave_out(&row, ReviewReason::MissingReference);
                continue;
            };
            let id = row.staged.id;
            let (known, written) = row.known::<WorkStatus>("status", &mut self.review);
            let start_at = row.moment("started_on", &mut self.review);
            let created_at = {
                let day = row.date("started_on", &mut self.review);
                self.created(day)
            };
            let completed_at = row.moment("completed_on", &mut self.review);
            let project = ProjectRow {
                id,
                code: self.codes.next("PJ").map_err(refused)?,
                client_id: client,
                name: self.named(&row, "name"),
                start_at,
                deadline_at: row.moment("deadline_on", &mut self.review),
                completed_at: completed_at.filter(|_| known == Some(WorkStatus::Completed)),
                status: written.unwrap_or_else(|| WorkStatus::Open.code().to_owned()),
                origin_quote_id: None,
                created_at,
            };
            self.records.business.projects.push(project);
            self.projects.insert(&row.staged.key, Owned { id, client });
        }
        Ok(())
    }

    /// The record the job names, when it belongs to the client of the job.
    fn owned_by(&mut self, row: &Row<'_>, target: &str, client: RecordId) -> Option<RecordId> {
        let key = row.reference(target)?;
        let index = match target {
            "project_source_id" => &self.projects,
            _ => &self.contacts,
        };
        let found = index.get(key).filter(|record| record.client == client);
        let id = found.map(|record| record.id);
        if id.is_none() {
            self.review
                .keep(row, target, ReviewReason::MissingReference);
        }
        id
    }

    pub(super) fn jobs(&mut self) -> Result<(), StageError> {
        for row in self.rows("job") {
            let Some((client, fallback)) = self.client_of(&row).map(|c| (c.id, c.currency)) else {
                self.review.leave_out(&row, ReviewReason::MissingReference);
                continue;
            };
            let id = row.staged.id;
            let currency = row.currency(&mut self.review).unwrap_or(fallback);
            let priced = self.priced(&row, currency)?;
            let (known, written) = row.known::<JobStatus>("status", &mut self.review);
            let status = written.unwrap_or_else(|| JobStatus::Open.code().to_owned());
            let opened = row.date("opened_on", &mut self.review);
            let deadline = row.date("deadline_on", &mut self.review);
            let assigned_at = row.moment("opened_on", &mut self.review);
            let deadline_at = row.moment("deadline_on", &mut self.review);
            let completed_at = row.moment("completed_on", &mut self.review);
            let project_id = self.owned_by(&row, "project_source_id", client);
            let contact_id = self.owned_by(&row, "contact_source_id", client);
            let service = self.service_of(&row);
            let title = self.named(&row, "title");
            let created_at = self.created(opened.or(deadline));
            let code = self.codes.next("JB").map_err(refused)?;
            self.records.jobs.push(JobRow {
                id,
                code: code.clone(),
                client_id: client,
                title: title.clone(),
                status,
                currency: currency.code().as_str().to_owned(),
                quantity: priced.quantity,
                unit_price_minor: 0,
                amount_minor: priced.amount_minor,
                created_at,
            });
            self.records.business.job_details.push(JobDetailRow {
                job_id: id,
                project_id,
                contact_id,
                po_number: row.owned("po_number"),
                service_group_id: service.map(|(group, _)| group),
                service_id: service.map(|(_, service)| service),
                assigned_at,
                deadline_at,
                // A source may give the day of a job that is still open.
                completed_at: completed_at.filter(|_| known == Some(JobStatus::Delivered)),
                // The source does not say when; the job is cancelled all the same.
                cancelled_at: (known == Some(JobStatus::Cancelled)).then_some(created_at),
                origin_quote_id: None,
                origin_quote_item_id: None,
                pricing: priced.pricing.clone(),
            });
            if let Some(text) = row.owned("notes") {
                self.records
                    .job_notes
                    .push(ImportedNoteRow { owner_id: id, text });
            }
            self.jobs.insert(
                &row.staged.key,
                Job {
                    id,
                    client,
                    code,
                    title,
                    invoice: row.reference("invoice_source_id").map(str::to_owned),
                    currency,
                    quantity: priced.quantity,
                    pricing: priced.pricing,
                    amount_minor: priced.amount_minor,
                },
            );
        }
        Ok(())
    }

    /// The amount is the posted one, else volume times rate, else unknown.
    fn priced(&mut self, row: &Row<'_>, currency: Currency) -> Result<Priced, StageError> {
        let in_words = row.text("words").is_some();
        let volume = if in_words { "words" } else { "quantity" };
        let quantity = row
            .decimal(volume, &mut self.review)
            .and_then(|text| Quantity::parse(&text).ok());
        let rate = row
            .decimal("rate", &mut self.review)
            .and_then(|text| UnitPrice::parse(currency, &text).ok());
        let posted = row
            .money("total", Some(currency), &mut self.review)
            .filter(|total| total.currency() == currency && total.minor() >= 0);
        let computed = match (rate, quantity) {
            (Some(rate), Some(quantity)) => price_item(rate, quantity).ok(),
            _ => None,
        };
        let unit = match quantity {
            Some(_) if in_words => Some(self.words()),
            Some(_) => Some(self.unit(row)),
            None => None,
        };
        let legacy = PriceSource::Legacy.code().to_owned();
        let pricing = |mode: &str, rate: Option<String>, price_source: String| PricingRow {
            mode: mode.to_owned(),
            rate,
            unit,
            conversion: None,
            price_source,
            price_id: None,
            minimum_fee_minor: None,
        };
        let written_rate = rate.map(UnitPrice::to_canonical_string);
        Ok(match (posted.or(computed), quantity) {
            (Some(amount), Some(quantity)) if rate.is_some() => Priced {
                quantity,
                pricing: pricing(PricingMode::PerUnit.code(), written_rate, legacy),
                amount_minor: amount.minor(),
            },
            (Some(amount), _) => flat(amount)?,
            (None, quantity) => {
                self.review.note(row, ReviewReason::UnknownAmount);
                Priced {
                    quantity: quantity
                        .map_or_else(|| Quantity::parse(NOTHING), Ok)
                        .map_err(refused)?,
                    pricing: pricing(
                        UNKNOWN_MODE,
                        written_rate,
                        PriceSource::None.code().to_owned(),
                    ),
                    amount_minor: 0,
                }
            }
        })
    }

    pub(super) fn quotes(&mut self) -> Result<(), StageError> {
        let mut items: BTreeMap<&str, Vec<Row<'_>>> = BTreeMap::new();
        let item_rows = self.rows("quote_item");
        for row in &item_rows {
            match row.reference("quote_source_id") {
                Some(quote) => items.entry(quote).or_default().push(*row),
                None => self.review.leave_out(row, ReviewReason::MissingReference),
            }
        }
        for row in self.rows("quote") {
            let job = row
                .reference("job_source_id")
                .and_then(|key| self.jobs.get(key))
                .map(|job| (job.client, job.title.clone(), job.currency));
            if job.is_none() && row.reference("job_source_id").is_some() {
                self.review.note(&row, ReviewReason::MissingReference);
            }
            let named = self.client_of(&row).map(|c| (c.id, c.currency));
            let from_job = job
                .as_ref()
                .map(|(client, _, currency)| (*client, *currency));
            let Some((client_id, fallback)) = named.or(from_job) else {
                self.review.leave_out(&row, ReviewReason::MissingReference);
                continue;
            };
            let currency = row.currency(&mut self.review).unwrap_or(fallback);
            let total = row
                .money("total", Some(currency), &mut self.review)
                .filter(|total| total.minor() >= 0);
            let currency = total.map_or(currency, Money::currency);
            let (_, status) = row.known::<QuoteStatus>("status", &mut self.review);
            let title = match (row.owned("title"), job) {
                (Some(title), _) | (None, Some((_, title, _))) => title,
                (None, None) => row.staged.key.clone(),
            };
            let requested_on = row.date("requested_on", &mut self.review);
            let id = row.staged.id;
            let mine = items.remove(row.staged.key.as_str()).unwrap_or_default();
            let of_items = self.quote_items(id, &mine, currency)?;
            if let (Some(sum), Some(total)) = (of_items, total)
                && sum != total.minor()
            {
                self.review.note(&row, ReviewReason::TotalAdjusted);
            }
            match total {
                _ if of_items.is_some() => {}
                Some(total) => {
                    let priced = flat(total)?;
                    self.records.business.quote_items.push(QuoteItemRow {
                        id: derive_id("quote_item", &id.to_string()),
                        quote_id: id,
                        position: 1,
                        name: title.clone(),
                        service_group_id: None,
                        service_id: None,
                        quantity: priced.quantity,
                        pricing: priced.pricing,
                        amount_minor: priced.amount_minor,
                    });
                }
                // A quote without items is one that has not been priced.
                None => self.review.note(&row, ReviewReason::UnknownAmount),
            }
            self.records.business.quotes.push(QuoteRow {
                id,
                code: self.codes.next("QT").map_err(refused)?,
                client_id,
                contact_id: None,
                title,
                currency: currency.code().as_str().to_owned(),
                status: status.unwrap_or_else(|| QuoteStatus::Unknown.code().to_owned()),
                requested_on,
                answered_on: row.date("answered_on", &mut self.review),
                total_minor: total.map(Money::minor).or(of_items).unwrap_or(0),
                converted_at: None,
                conversion_target: None,
                project_id: None,
                created_at: self.created(requested_on),
            });
        }
        for row in items.into_values().flatten() {
            self.review.leave_out(&row, ReviewReason::MissingReference);
        }
        Ok(())
    }

    /// Loads the items of a quote and gives their sum, `None` without items.
    fn quote_items(
        &mut self,
        quote_id: RecordId,
        rows: &[Row<'_>],
        currency: Currency,
    ) -> Result<Option<i64>, StageError> {
        let mut sum: Option<i64> = None;
        for (position, row) in (1_u32..).zip(rows) {
            let priced = self.priced(row, currency)?;
            let service = self.service_of(row);
            let name = row
                .owned("name")
                .or_else(|| row.owned("service"))
                .unwrap_or_else(|| row.staged.key.clone());
            sum = sum
                .unwrap_or(0)
                .checked_add(priced.amount_minor)
                .map(Some)
                .ok_or(StageError::Record)?;
            self.records.business.quote_items.push(QuoteItemRow {
                id: row.staged.id,
                quote_id,
                position,
                name,
                service_group_id: service.map(|(group, _)| group),
                service_id: service.map(|(_, service)| service),
                quantity: priced.quantity,
                pricing: priced.pricing,
                amount_minor: priced.amount_minor,
            });
        }
        Ok(sum)
    }
}

/// An item that is its total.
fn flat(total: Money) -> Result<Priced, StageError> {
    Ok(Priced {
        quantity: Quantity::parse(SINGLE).map_err(refused)?,
        pricing: PricingRow {
            mode: PricingMode::Flat.code().to_owned(),
            rate: Some(total.to_canonical_string()),
            unit: None,
            conversion: None,
            price_source: PriceSource::Legacy.code().to_owned(),
            price_id: None,
            minimum_fee_minor: None,
        },
        amount_minor: total.minor(),
    })
}
