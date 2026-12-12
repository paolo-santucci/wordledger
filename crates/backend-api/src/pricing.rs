//! Service catalogue, units, prices and item pricing: requests, views and the
//! [`PricingBackend`] contract of SP-spec 5.1.6 and 5.1.7. Decimals are text;
//! the application parses and computes them.

use serde::{Deserialize, Serialize};
use wl_domain::{PriceSource, PricingMode, UnitKind, UtcTimestamp};

use crate::{
    Amount, CatalogQuery, ClientId, Coded, Execution, FieldId, Fields, IdempotencyKey, Outcome,
    Page, PageRequest, Patch, PriceId, PriceQuery, Result, ServiceGroupId, ServiceId, ServiceQuery,
    UnitId, UnitRatioId, reported,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewServiceGroup {
    pub parent: Option<ServiceGroupId>,
    pub name: String,
}

impl Fields for NewServiceGroup {
    fn fields(&self) -> Vec<FieldId> {
        let Self { parent, name: _ } = self;
        reported(
            &[FieldId::ServiceGroupName],
            &[(parent.is_some(), FieldId::ServiceGroupParent)],
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceGroupPatch {
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub parent: Patch<ServiceGroupId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Fields for ServiceGroupPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self { parent, name } = self;
        reported(
            &[],
            &[
                (!parent.is_keep(), FieldId::ServiceGroupParent),
                (name.is_some(), FieldId::ServiceGroupName),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceGroupView {
    pub id: ServiceGroupId,
    pub parent: Option<ServiceGroupId>,
    pub name: String,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewService {
    pub group: ServiceGroupId,
    pub name: String,
    /// Free text of at most 64 characters.
    pub service_type: String,
    /// BCP 47, at most 35 characters.
    pub source_language: Option<String>,
    /// BCP 47, at most 35 characters.
    pub target_language: Option<String>,
}

impl Fields for NewService {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            group: _,
            name: _,
            service_type: _,
            source_language,
            target_language,
        } = self;
        reported(
            &[
                FieldId::ServiceGroup,
                FieldId::ServiceName,
                FieldId::ServiceServiceType,
            ],
            &[
                (source_language.is_some(), FieldId::ServiceSourceLanguage),
                (target_language.is_some(), FieldId::ServiceTargetLanguage),
            ],
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServicePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<ServiceGroupId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_type: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub source_language: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub target_language: Patch<String>,
}

impl Fields for ServicePatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            group,
            name,
            service_type,
            source_language,
            target_language,
        } = self;
        reported(
            &[],
            &[
                (group.is_some(), FieldId::ServiceGroup),
                (name.is_some(), FieldId::ServiceName),
                (service_type.is_some(), FieldId::ServiceServiceType),
                (!source_language.is_keep(), FieldId::ServiceSourceLanguage),
                (!target_language.is_keep(), FieldId::ServiceTargetLanguage),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceView {
    pub id: ServiceId,
    pub group: ServiceGroupId,
    pub name: String,
    pub service_type: String,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewUnit {
    pub kind: UnitKind,
    pub name: String,
}

impl Fields for NewUnit {
    fn fields(&self) -> Vec<FieldId> {
        let Self { kind: _, name: _ } = self;
        vec![FieldId::UnitKind, FieldId::UnitName]
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<UnitKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Fields for UnitPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self { kind, name } = self;
        reported(
            &[],
            &[
                (kind.is_some(), FieldId::UnitKind),
                (name.is_some(), FieldId::UnitName),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitView {
    pub id: UnitId,
    pub kind: Coded<UnitKind>,
    pub name: String,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

/// `to_quantity = from_quantity × ratio`, applied in that direction only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewUnitRatio {
    pub from: UnitId,
    pub to: UnitId,
    /// Above zero, at most 10 fractional digits.
    pub ratio: String,
}

impl Fields for NewUnitRatio {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            from: _,
            to: _,
            ratio: _,
        } = self;
        vec![FieldId::RatioFrom, FieldId::RatioTo, FieldId::RatioRatio]
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRatioPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<UnitId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<UnitId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratio: Option<String>,
}

impl Fields for UnitRatioPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self { from, to, ratio } = self;
        reported(
            &[],
            &[
                (from.is_some(), FieldId::RatioFrom),
                (to.is_some(), FieldId::RatioTo),
                (ratio.is_some(), FieldId::RatioRatio),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitRatioView {
    pub id: UnitRatioId,
    pub from: UnitId,
    pub to: UnitId,
    pub ratio: String,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

/// A price without a client is a general price.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPrice {
    pub client: Option<ClientId>,
    pub service: ServiceId,
    pub unit: UnitId,
    pub currency: String,
    /// Not negative, at most 6 fractional digits.
    pub unit_price: String,
}

impl Fields for NewPrice {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client,
            service: _,
            unit: _,
            currency: _,
            unit_price: _,
        } = self;
        reported(
            &[
                FieldId::PriceService,
                FieldId::PriceUnit,
                FieldId::PriceCurrency,
                FieldId::PriceUnitPrice,
            ],
            &[(client.is_some(), FieldId::PriceClient)],
        )
    }
}

/// The key of a price is immutable: to change it, archive and create.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PricePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<String>,
}

impl Fields for PricePatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self { unit_price } = self;
        reported(&[], &[(unit_price.is_some(), FieldId::PriceUnitPrice)])
    }
}

/// Copies active general prices to a client as overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyPrices {
    pub client: ClientId,
    /// At most 500.
    pub sources: Vec<PriceId>,
}

impl Fields for CopyPrices {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            sources: _,
        } = self;
        vec![FieldId::PriceClient, FieldId::PriceSources]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PriceView {
    pub id: PriceId,
    pub client: Option<ClientId>,
    pub service: ServiceId,
    pub unit: UnitId,
    pub currency: String,
    pub unit_price: String,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

/// What a price is looked up by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceKey {
    pub client: Option<ClientId>,
    pub service: ServiceId,
    pub unit: UnitId,
    pub currency: String,
}

/// A lookup writes nothing.
impl Fields for PriceKey {
    fn fields(&self) -> Vec<FieldId> {
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionSource {
    Client,
    General,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PriceResolution {
    pub source: ResolutionSource,
    pub price: Option<PriceView>,
}

/// Where the rate of an item comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateChoice {
    /// The active price of the client, else the general one.
    #[default]
    Resolve,
    /// An override: the unit price, or the total of a flat item.
    Manual(String),
}

/// A quantity stated in another unit and converted by a ratio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitConversion {
    pub ratio: UnitRatioId,
    pub source_quantity: String,
}

/// How one job or quote item is priced. A per-unit item states `unit` and
/// exactly one of `quantity` or `conversion`; a free item has no manual rate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPricing {
    pub mode: PricingMode,
    pub unit: Option<UnitId>,
    pub quantity: Option<String>,
    pub conversion: Option<UnitConversion>,
    #[serde(default)]
    pub rate: RateChoice,
}

/// An item to price without saving it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPreview {
    pub client: ClientId,
    pub currency: String,
    pub service: Option<ServiceId>,
    pub pricing: ItemPricing,
}

/// A preview writes nothing.
impl Fields for ItemPreview {
    fn fields(&self) -> Vec<FieldId> {
        Vec::new()
    }
}

/// A unit as it was when the item was priced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitSnapshot {
    pub id: UnitId,
    pub kind: Coded<UnitKind>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitConversionView {
    pub ratio: String,
    pub source_quantity: String,
    pub source_unit: UnitSnapshot,
}

/// The stored pricing of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PricingView {
    pub mode: Coded<PricingMode>,
    pub currency: String,
    pub quantity: String,
    pub unit: Option<UnitSnapshot>,
    pub conversion: Option<UnitConversionView>,
    pub rate: Option<String>,
    pub price_source: Coded<PriceSource>,
    pub price: Option<PriceId>,
    pub minimum_fee_applied: Option<Amount>,
    pub total: Amount,
}

/// The service catalogue, units, prices and item pricing. `rev` is the
/// revision the caller last read.
pub trait PricingBackend {
    /// `OperationId::ServiceGroupList`
    fn list_service_groups(
        &self,
        q: &CatalogQuery,
        p: &PageRequest,
    ) -> Result<Page<ServiceGroupView>>;
    /// `OperationId::ServiceGroupCreate`
    fn create_service_group(
        &self,
        r: &NewServiceGroup,
        key: Option<&IdempotencyKey>,
    ) -> Result<ServiceGroupView>;
    /// `OperationId::ServiceGroupUpdate`
    fn update_service_group(
        &self,
        id: ServiceGroupId,
        rev: i64,
        p: &ServiceGroupPatch,
    ) -> Result<ServiceGroupView>;
    /// `OperationId::ServiceGroupArchive`
    fn archive_service_group(&self, id: ServiceGroupId, rev: i64) -> Result<ServiceGroupView>;
    /// `OperationId::ServiceGroupUnarchive`
    fn unarchive_service_group(&self, id: ServiceGroupId, rev: i64) -> Result<ServiceGroupView>;

    /// `OperationId::ServiceList`
    fn list_services(&self, q: &ServiceQuery, p: &PageRequest) -> Result<Page<ServiceView>>;
    /// `OperationId::ServiceGet`
    fn service(&self, id: ServiceId) -> Result<ServiceView>;
    /// `OperationId::ServiceCreate`
    fn create_service(&self, r: &NewService, key: Option<&IdempotencyKey>) -> Result<ServiceView>;
    /// `OperationId::ServiceUpdate`
    fn update_service(&self, id: ServiceId, rev: i64, p: &ServicePatch) -> Result<ServiceView>;
    /// `OperationId::ServiceArchive`
    fn archive_service(&self, id: ServiceId, rev: i64) -> Result<ServiceView>;
    /// `OperationId::ServiceUnarchive`
    fn unarchive_service(&self, id: ServiceId, rev: i64) -> Result<ServiceView>;

    /// `OperationId::UnitList`
    fn list_units(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<UnitView>>;
    /// `OperationId::UnitCreate`
    fn create_unit(
        &self,
        r: &NewUnit,
        key: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<UnitView>>;
    /// `OperationId::UnitUpdate`
    fn update_unit(
        &self,
        id: UnitId,
        rev: i64,
        p: &UnitPatch,
        ex: Execution,
    ) -> Result<Outcome<UnitView>>;
    /// `OperationId::UnitArchive`
    fn archive_unit(&self, id: UnitId, rev: i64, ex: Execution) -> Result<Outcome<UnitView>>;
    /// `OperationId::UnitUnarchive`
    fn unarchive_unit(&self, id: UnitId, rev: i64, ex: Execution) -> Result<Outcome<UnitView>>;

    /// `OperationId::RatioList`
    fn list_ratios(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<UnitRatioView>>;
    /// `OperationId::RatioCreate`
    fn create_ratio(
        &self,
        r: &NewUnitRatio,
        key: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<UnitRatioView>>;
    /// `OperationId::RatioUpdate`
    fn update_ratio(
        &self,
        id: UnitRatioId,
        rev: i64,
        p: &UnitRatioPatch,
        ex: Execution,
    ) -> Result<Outcome<UnitRatioView>>;
    /// `OperationId::RatioArchive`
    fn archive_ratio(
        &self,
        id: UnitRatioId,
        rev: i64,
        ex: Execution,
    ) -> Result<Outcome<UnitRatioView>>;

    /// `OperationId::PriceList`
    fn list_prices(&self, q: &PriceQuery, p: &PageRequest) -> Result<Page<PriceView>>;
    /// `OperationId::PriceGet`
    fn price(&self, id: PriceId) -> Result<PriceView>;
    /// `OperationId::PriceCreate`
    fn create_price(
        &self,
        r: &NewPrice,
        key: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<PriceView>>;
    /// `OperationId::PriceUpdate`
    fn update_price(
        &self,
        id: PriceId,
        rev: i64,
        p: &PricePatch,
        ex: Execution,
    ) -> Result<Outcome<PriceView>>;
    /// `OperationId::PriceArchive`
    fn archive_price(&self, id: PriceId, rev: i64, ex: Execution) -> Result<Outcome<PriceView>>;
    /// `OperationId::PriceUnarchive`
    fn unarchive_price(&self, id: PriceId, rev: i64, ex: Execution) -> Result<Outcome<PriceView>>;
    /// `OperationId::PriceCopyToClient`
    fn copy_prices_to_client(
        &self,
        r: &CopyPrices,
        key: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<Vec<PriceView>>>;
    /// `OperationId::PriceResolve`
    fn resolve_price(&self, r: &PriceKey) -> Result<PriceResolution>;
    /// `OperationId::PricePreviewItem`
    fn preview_item(&self, r: &ItemPreview) -> Result<PricingView>;
}
