//! Jobs and quotes.

use wl_backend_api::ReviewReason;
use wl_domain::{
    CivilDate, CivilDateTime, CodeSet, Currency, HumanCode, ImportedNoteRow, JobDetailRow, JobRow,
    JobStatus, Money, PriceSource, PricingMode, PricingRow, Quantity, QuoteItemRow, QuoteRow,
    QuoteStatus, RecordId, UnitPrice, price_item,
};

use super::row::Row;
use super::{Converter, refused};
use crate::stage::{StageError, derive_id};

pub(super) const JOB: &[&str] = &[
    "source_id",
    "client_source_id",
    "invoice_source_id",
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
            let completed = row.date("completed_on", &mut self.review);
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
                project_id: None,
                contact_id: None,
                po_number: row.owned("po_number"),
                service_group_id: None,
                service_id: None,
                assigned_at: midnight(opened),
                deadline_at: midnight(deadline),
                completed_at: midnight(completed),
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
                    invoice: row.owned("invoice_source_id"),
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
        for row in self.rows("quote") {
            let job = row
                .text("job_source_id")
                .and_then(|key| self.jobs.get(key))
                .map(|job| (job.client, job.title.clone(), job.currency));
            if job.is_none() && row.text("job_source_id").is_some() {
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
            match total {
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
                total_minor: total.map_or(0, Money::minor),
                converted_at: None,
                conversion_target: None,
                project_id: None,
                created_at: self.created(requested_on),
            });
        }
        Ok(())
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

/// The start of the day: the source gives no time.
fn midnight(day: Option<CivilDate>) -> Option<CivilDateTime> {
    CivilDateTime::new(day?, 0, 0).ok()
}
