//! The conversion of staged rows to business records (FR-91, FR-94, FR-97).
//!
//! [`convert`] gives every staged row of a mapped entity its place in the
//! business tables, under the id staging derived for it:
//!
//! - a posted amount is stored as the source wrote it; nothing is recomputed;
//! - what the source does not say stays unknown. An invoice without exchange
//!   evidence becomes a read-only record that shows its base value as
//!   unavailable, a job without an amount keeps a pricing mode the application
//!   shows for review, and neither is ever given a zero that reads as a fact;
//! - every doubt is counted by table and reason ([`ReviewLine`]). A value that
//!   finds no place, or cannot be read, is also kept byte-exact as a payload;
//! - a row that cannot be loaded is missing from [`Conversion::loaded`], so the
//!   reconciliation shows it as a discrepancy, which blocks Accept.
//!
//! The columns of each entity are listed in [`targets`]. No error, debug print
//! or review line carries a cell value. No floating point.

mod components;
mod finance;
mod parties;
mod prices;
mod row;
mod settlements;
mod work;

use std::collections::BTreeMap;

use wl_backend_api::{ReviewLine, ReviewReason};
use wl_domain::locale_parse::NumberLocale;
use wl_domain::{
    CivilDate, Currency, CurrencyTable, DomainError, HumanCode, ImportedRecords, RecordId,
    UnitSnapshotRow, UtcTimestamp,
};

use crate::mapping::Mapping;
use crate::reconcile::Summary;
use crate::stage::{StageError, StageInput, StagedDataset, StagedPayload, StagedRow};

use finance::Invoice;
use parties::Party;
use row::{Review, Row};
use work::Job;

/// The target of a base value as the source posted it.
const POSTED_BASE: &str = "posted_base";
/// The base currency of a new dataset.
const DEFAULT_BASE: &str = "EUR";

/// A document number of the source and the id it is stored under.
#[derive(Clone, PartialEq, Eq)]
pub struct SourceNumber {
    pub id: RecordId,
    pub number: String,
    /// One value per client of the source, which counts the invoices of each on
    /// their own. It is not the id of a record.
    pub scope: Option<RecordId>,
}

/// What a staged dataset becomes.
pub struct Conversion {
    pub records: ImportedRecords,
    /// The invoice numbers of the source, in source order.
    pub numbers: Vec<SourceNumber>,
    /// Mapped values that no record holds, kept as payloads.
    pub kept: Vec<StagedPayload>,
    pub review: Vec<ReviewLine>,
    /// Rows and posted totals counted from what is loaded.
    pub loaded: Summary,
}

/// The column targets an entity takes. Any other target is reported as
/// [`ReviewReason::UnplacedColumn`]; the source key needs no column.
pub fn targets(entity: &str) -> &'static [&'static str] {
    match entity {
        "client" => parties::CLIENT,
        "contact" => parties::CONTACT,
        "project" => work::PROJECT,
        "job" => work::JOB,
        "quote" => work::QUOTE,
        "quote_item" => work::QUOTE_ITEM,
        "invoice" => finance::INVOICE,
        "payment" => settlements::PAYMENT,
        "payment_link" => settlements::LINK,
        "price_list" => prices::LIST,
        "price_item" => prices::ITEM,
        _ => &[],
    }
}

/// The stable code of a reason, as the report is hashed and stored with it.
pub fn review_code(reason: ReviewReason) -> &'static str {
    match reason {
        ReviewReason::Incomplete => "incomplete",
        ReviewReason::MissingReference => "missing_reference",
        ReviewReason::UnknownCode => "unknown_code",
        ReviewReason::UnreadableValue => "unreadable_value",
        ReviewReason::UnplacedColumn => "unplaced_column",
        ReviewReason::UnknownAmount => "unknown_amount",
        ReviewReason::MissingRate => "missing_rate",
        ReviewReason::ConflictingRate => "conflicting_rate",
        ReviewReason::TotalAdjusted => "total_adjusted",
        ReviewReason::MissingDueDate => "missing_due_date",
        ReviewReason::UnknownVoidDate => "unknown_void_date",
        ReviewReason::LinkNotLoaded => "link_not_loaded",
        ReviewReason::PaidWithoutPayment => "paid_without_payment",
        ReviewReason::SupersededPrice => "superseded_price",
        ReviewReason::CreditNotLoaded => "credit_not_loaded",
    }
}

/// The reason with this code.
pub fn parse_review_code(code: &str) -> Option<ReviewReason> {
    REASONS
        .into_iter()
        .find(|reason| review_code(*reason) == code)
}

const REASONS: [ReviewReason; 15] = [
    ReviewReason::Incomplete,
    ReviewReason::MissingReference,
    ReviewReason::UnknownCode,
    ReviewReason::UnreadableValue,
    ReviewReason::UnplacedColumn,
    ReviewReason::UnknownAmount,
    ReviewReason::MissingRate,
    ReviewReason::ConflictingRate,
    ReviewReason::TotalAdjusted,
    ReviewReason::MissingDueDate,
    ReviewReason::UnknownVoidDate,
    ReviewReason::LinkNotLoaded,
    ReviewReason::PaidWithoutPayment,
    ReviewReason::SupersededPrice,
    ReviewReason::CreditNotLoaded,
];

/// Converts a staged dataset. `at` is the time a record is given when the
/// source has none.
pub fn convert(
    mapping: &Mapping,
    inputs: &[StageInput],
    dataset: &StagedDataset,
    at: UtcTimestamp,
) -> Result<Conversion, StageError> {
    let base = base_currency(mapping)?;
    let mut conversion = Converter {
        mapping,
        locales: inputs
            .iter()
            .map(|input| (input.table.as_str(), input.locale))
            .collect(),
        dataset,
        base,
        at,
        review: Review::default(),
        records: ImportedRecords {
            base_currency: Some(base.code()),
            ..ImportedRecords::default()
        },
        numbers: Vec::new(),
        codes: Codes::default(),
        units: BTreeMap::new(),
        clients: Index::default(),
        contacts: Index::default(),
        projects: Index::default(),
        jobs: Index::default(),
        invoices: Index::default(),
        totals: Summary::default(),
    };
    // Each step refers only to what the steps before it built.
    conversion.unplaced_columns();
    conversion.reserve_numbers()?;
    conversion.clients()?;
    conversion.contacts();
    conversion.prices()?;
    conversion.projects()?;
    conversion.jobs()?;
    conversion.quotes()?;
    conversion.invoices()?;
    conversion.payments()?;
    Ok(conversion.finish())
}

/// The currency the sheet reads posted base values in; one sheet has one.
fn base_currency(mapping: &Mapping) -> Result<Currency, StageError> {
    let mut found: Option<&str> = None;
    for table in &mapping.tables {
        for column in table.columns.iter().filter(|c| c.target == POSTED_BASE) {
            let unit = column.unit.as_deref();
            if found.is_some() && unit.is_some() && found != unit {
                return Err(StageError::BadUnit {
                    table: table.source.clone(),
                    column: column.source.clone(),
                });
            }
            found = found.or(unit);
        }
    }
    CurrencyTable::builtin()
        .get(found.unwrap_or(DEFAULT_BASE))
        .map_err(refused)
}

/// A domain refusal here is a value no check above foresaw.
fn refused<E>(_: E) -> StageError {
    StageError::Record
}

struct Converter<'a> {
    mapping: &'a Mapping,
    locales: BTreeMap<&'a str, NumberLocale>,
    dataset: &'a StagedDataset,
    base: Currency,
    at: UtcTimestamp,
    review: Review,
    records: ImportedRecords,
    numbers: Vec<SourceNumber>,
    codes: Codes,
    /// By name in lower case.
    units: BTreeMap<String, UnitSnapshotRow>,
    clients: Index<Party>,
    contacts: Index<Owned>,
    projects: Index<Owned>,
    jobs: Index<Job>,
    invoices: Index<Invoice>,
    totals: Summary,
}

impl<'a> Converter<'a> {
    /// The staged rows of `entity`, in staging order.
    fn rows(&self, entity: &'static str) -> Vec<Row<'a>> {
        self.dataset
            .rows
            .iter()
            .filter(|row| row.entity == entity)
            .filter_map(|row| self.row(row))
            .collect()
    }

    fn row(&self, staged: &'a StagedRow) -> Option<Row<'a>> {
        Some(Row {
            staged,
            table: self.mapping.table(&staged.table)?,
            locale: *self.locales.get(staged.table.as_str())?,
        })
    }

    /// Values of columns the sheet maps to a target the entity does not take.
    fn unplaced_columns(&mut self) {
        for staged in &self.dataset.rows {
            let Some(row) = self.row(staged) else {
                continue;
            };
            let known = targets(&staged.entity);
            for field in &staged.fields {
                let is_key = (row.source_of(&field.target))
                    .is_some_and(|source| row.table.key.iter().any(|key| key == source));
                if !is_key && !known.contains(&field.target.as_str()) {
                    self.review
                        .keep(&row, &field.target, ReviewReason::UnplacedColumn);
                }
            }
        }
    }

    /// Midnight of the day, in UTC: the source gives no time.
    fn created(&self, day: Option<CivilDate>) -> UtcTimestamp {
        day.and_then(|day| UtcTimestamp::parse_rfc3339(&format!("{day}T00:00:00.000Z")).ok())
            .unwrap_or(self.at)
    }

    fn finish(self) -> Conversion {
        let mut loaded = self.totals;
        for row in &self.dataset.rows {
            let count = loaded.counts.entry(row.table.clone()).or_insert(0);
            if !self.review.is_left_out(row) {
                *count += 1;
            }
        }
        let (review, kept) = self.review.into_parts();
        Conversion {
            records: self.records,
            numbers: self.numbers,
            kept,
            review,
            loaded,
        }
    }
}

/// A loaded record that belongs to a client.
#[derive(Clone, Copy)]
struct Owned {
    id: RecordId,
    client: RecordId,
}

/// Loaded records by source key. A key two tables share names neither.
struct Index<T>(BTreeMap<String, Option<T>>);

impl<T> Default for Index<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> Index<T> {
    fn insert(&mut self, key: &str, record: T) {
        self.0
            .entry(key.to_owned())
            .and_modify(|held| *held = None)
            .or_insert(Some(record));
    }

    fn get(&self, key: &str) -> Option<&T> {
        self.0.get(key)?.as_ref()
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut T> {
        self.0.get_mut(key)?.as_mut()
    }
}

/// The internal codes given to imported records, in source order.
#[derive(Default)]
struct Codes(BTreeMap<String, u64>);

impl Codes {
    /// A source number written like an internal code: the series starts after it.
    fn skip(&mut self, number: &str) {
        let Some((prefix, digits)) = number.split_once('-') else {
            return;
        };
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return;
        }
        // Digits that overflow are far beyond any series.
        if let Ok(value) = digits.parse::<u32>() {
            let last = self.0.entry(prefix.to_owned()).or_insert(0);
            *last = (*last).max(u64::from(value));
        }
    }

    fn next(&mut self, prefix: &str) -> Result<HumanCode, DomainError> {
        let last = self.0.entry(prefix.to_owned()).or_insert(0);
        *last = last.checked_add(1).ok_or(DomainError::InvalidValue)?;
        HumanCode::new(prefix, *last)
    }
}
