//! Quotations and their items as stored.

use wl_backend_api::{
    ClientId, ContactId, JobId, ProjectId, QuoteId, QuoteItemId, QuoteQuery, Result,
    ServiceGroupId, ServiceId,
};
use wl_domain::{CivilDate, HumanCode, UtcTimestamp};

use crate::{StoredPricing, query::Keyset};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredConversion {
    pub converted_at: UtcTimestamp,
    pub target: String,
    /// The project the conversion created, if it created one.
    pub project: Option<ProjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredQuote {
    pub id: QuoteId,
    pub code: HumanCode,
    pub client: ClientId,
    pub contact: Option<ContactId>,
    pub title: String,
    pub currency: String,
    pub status: String,
    pub requested_on: Option<CivilDate>,
    pub answered_on: Option<CivilDate>,
    pub notes: Option<String>,
    pub total_minor: i64,
    pub conversion: Option<StoredConversion>,
    pub cloned_from: Option<QuoteId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredQuoteItem {
    pub id: QuoteItemId,
    pub position: u16,
    pub name: String,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    pub notes: Option<String>,
    pub pricing: StoredPricing,
}

pub trait QuoteTx {
    fn quote(&mut self, id: QuoteId) -> Result<Option<StoredQuote>>;
    fn list_quotes(
        &mut self,
        query: &QuoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredQuote>>;
    fn insert_quote(&mut self, quote: &StoredQuote) -> Result<()>;
    /// Writes the whole row, whose revision the caller has advanced.
    fn update_quote(&mut self, quote: &StoredQuote) -> Result<()>;
    /// The items of a quote in position order.
    fn items(&mut self, quote: QuoteId) -> Result<Vec<StoredQuoteItem>>;
    /// Replaces every item of a quote. Refused once the quote is converted.
    fn replace_items(&mut self, quote: QuoteId, items: &[StoredQuoteItem]) -> Result<()>;
    /// Records the conversion, or answers `false` if the quote already has one.
    fn mark_converted(&mut self, quote: QuoteId, conversion: &StoredConversion) -> Result<bool>;
    /// The jobs made from the items of a quote.
    fn converted_jobs(&mut self, quote: QuoteId) -> Result<Vec<JobId>>;
}
