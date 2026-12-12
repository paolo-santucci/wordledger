//! Quotes and their conversion into work: requests, views and the
//! [`QuoteBackend`] contract of SP-spec 5.1.6 and 5.1.7.

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, QuoteStatus, UtcTimestamp};

use crate::{
    Amount, ClientId, Coded, ContactId, FieldId, Fields, IdempotencyKey, ItemPricing, JobId, Page,
    PageRequest, Patch, PricingView, ProjectId, QuoteId, QuoteItemId, QuoteQuery, Result,
    ServiceGroupId, ServiceId, reported,
};

/// One line of a quote as entered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuoteItemInput {
    /// Absent for a new item.
    pub id: Option<QuoteItemId>,
    pub name: String,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    /// Required for a new item; absent keeps the snapshot of an existing one.
    pub pricing: Option<ItemPricing>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewQuote {
    pub client: ClientId,
    pub contact: Option<ContactId>,
    pub title: String,
    /// Absent takes the currency of the client.
    pub currency: Option<String>,
    pub requested_on: Option<CivilDate>,
    pub answered_on: Option<CivilDate>,
    pub notes: Option<String>,
    /// At most 200, in order.
    #[serde(default)]
    pub items: Vec<QuoteItemInput>,
}

impl Fields for NewQuote {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            contact,
            title: _,
            currency,
            requested_on,
            answered_on,
            notes,
            items,
        } = self;
        reported(
            &[FieldId::QuoteClient, FieldId::QuoteTitle],
            &[
                (contact.is_some(), FieldId::QuoteContact),
                (currency.is_some(), FieldId::QuoteCurrency),
                (requested_on.is_some(), FieldId::QuoteRequestedOn),
                (answered_on.is_some(), FieldId::QuoteAnsweredOn),
                (notes.is_some(), FieldId::QuoteNotes),
                (!items.is_empty(), FieldId::QuoteItems),
            ],
        )
    }
}

/// The statuses an edit can set. Accepting and rejecting are a
/// [`QuoteDecision`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenQuoteStatus {
    Unknown,
    Received,
    Corrected,
}

/// The client and currency of a quote are fixed. `items` is the whole ordered
/// list: an item whose id is left out is removed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuotePatch {
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub contact: Patch<ContactId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<OpenQuoteStatus>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub requested_on: Patch<CivilDate>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub answered_on: Patch<CivilDate>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub notes: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<QuoteItemInput>>,
}

impl Fields for QuotePatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            contact,
            title,
            status,
            requested_on,
            answered_on,
            notes,
            items,
        } = self;
        reported(
            &[],
            &[
                (!contact.is_keep(), FieldId::QuoteContact),
                (title.is_some(), FieldId::QuoteTitle),
                (status.is_some(), FieldId::QuoteStatus),
                (!requested_on.is_keep(), FieldId::QuoteRequestedOn),
                (!answered_on.is_keep(), FieldId::QuoteAnsweredOn),
                (!notes.is_keep(), FieldId::QuoteNotes),
                (items.is_some(), FieldId::QuoteItems),
            ],
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteDecision {
    Accept,
    Reject,
}

/// What an accepted quote is converted into. Each item becomes one job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ConversionTarget {
    /// A new project holding the jobs; an absent name takes the quote title.
    Project { name: Option<String> },
    /// Jobs without a project.
    Independent,
}

/// The stored form of a [`ConversionTarget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionKind {
    Project,
    Independent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConversionView {
    pub quote: QuoteId,
    pub converted_at: UtcTimestamp,
    pub target: Coded<ConversionKind>,
    pub project: Option<ProjectId>,
    pub jobs: Vec<JobId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuoteItemView {
    pub id: QuoteItemId,
    /// From 1.
    pub position: u16,
    pub name: String,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    pub pricing: PricingView,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuoteView {
    pub id: QuoteId,
    pub code: String,
    pub client: ClientId,
    pub contact: Option<ContactId>,
    pub title: String,
    pub currency: String,
    pub status: Coded<QuoteStatus>,
    pub requested_on: Option<CivilDate>,
    pub answered_on: Option<CivilDate>,
    pub notes: Option<String>,
    pub items: Vec<QuoteItemView>,
    /// The exact sum of the item totals.
    pub total: Amount,
    pub conversion: Option<ConversionView>,
    pub cloned_from: Option<QuoteId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuoteRow {
    pub id: QuoteId,
    pub code: String,
    pub title: String,
    pub client: ClientId,
    pub status: Coded<QuoteStatus>,
    pub total: Amount,
    pub revision: i64,
}

/// Quotes. `rev` is the revision the caller last read.
pub trait QuoteBackend {
    /// `OperationId::QuoteList`
    fn list_quotes(&self, q: &QuoteQuery, p: &PageRequest) -> Result<Page<QuoteRow>>;
    /// `OperationId::QuoteGet`
    fn quote(&self, id: QuoteId) -> Result<QuoteView>;
    /// `OperationId::QuoteCreate`
    fn create_quote(&self, r: &NewQuote, key: Option<&IdempotencyKey>) -> Result<QuoteView>;
    /// `OperationId::QuoteUpdate`
    fn update_quote(&self, id: QuoteId, rev: i64, p: &QuotePatch) -> Result<QuoteView>;
    /// `OperationId::QuoteDecide`
    fn decide_quote(&self, id: QuoteId, rev: i64, d: QuoteDecision) -> Result<QuoteView>;
    /// `OperationId::QuoteClone`
    fn clone_quote(&self, id: QuoteId, key: Option<&IdempotencyKey>) -> Result<QuoteView>;
    /// `OperationId::QuoteConvert`
    fn convert_quote(
        &self,
        id: QuoteId,
        rev: i64,
        to: ConversionTarget,
        key: Option<&IdempotencyKey>,
    ) -> Result<ConversionView>;
}
