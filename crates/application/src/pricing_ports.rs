//! Catalogue and prices as stored, and the pricing snapshot that jobs and quote
//! items keep. Decimals are canonical text.

use wl_backend_api::{
    CatalogQuery, ClientId, PriceId, PriceQuery, Result, ServiceGroupId, ServiceId, ServiceQuery,
    UnitId, UnitRatioId,
};
use wl_domain::UtcTimestamp;

use crate::query::Keyset;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredServiceGroup {
    pub id: ServiceGroupId,
    pub parent: Option<ServiceGroupId>,
    pub name: String,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredService {
    pub id: ServiceId,
    pub group: ServiceGroupId,
    pub name: String,
    pub service_type: String,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredUnit {
    pub id: UnitId,
    pub kind: String,
    pub name: String,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredUnitRatio {
    pub id: UnitRatioId,
    pub from: UnitId,
    pub to: UnitId,
    pub ratio: String,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPrice {
    pub id: PriceId,
    /// `None` for a general price.
    pub client: Option<ClientId>,
    pub service: ServiceId,
    pub unit: UnitId,
    pub currency: String,
    pub unit_price: String,
    pub copied_from: Option<PriceId>,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// What at most one active price exists for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPriceKey {
    pub client: Option<ClientId>,
    pub service: ServiceId,
    pub unit: UnitId,
    pub currency: String,
}

/// A catalogue record that jobs and quote items may refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PricingRef {
    ServiceGroup(ServiceGroupId),
    Service(ServiceId),
    Unit(UnitId),
    Price(PriceId),
}

/// A unit as it was when an item was priced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredUnitSnapshot {
    pub id: UnitId,
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredConversionSnapshot {
    pub source_quantity: String,
    pub source_unit: StoredUnitSnapshot,
    pub ratio: String,
}

/// The pricing columns of one job or quote item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPricing {
    pub mode: String,
    pub rate: Option<String>,
    pub quantity: String,
    pub unit: Option<StoredUnitSnapshot>,
    pub conversion: Option<StoredConversionSnapshot>,
    pub price_source: String,
    pub price: Option<PriceId>,
    /// The minimum fee applied, or `None` if none was.
    pub minimum_fee_minor: Option<i64>,
    pub amount_minor: i64,
}

/// `update_*` writes the whole row, whose revision the caller has advanced.
pub trait PricingTx {
    fn service_group(&mut self, id: ServiceGroupId) -> Result<Option<StoredServiceGroup>>;
    fn list_service_groups(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredServiceGroup>>;
    fn insert_service_group(&mut self, group: &StoredServiceGroup) -> Result<()>;
    fn update_service_group(&mut self, group: &StoredServiceGroup) -> Result<()>;
    /// The parent of `id`, then its parent, up to a root.
    fn group_ancestors(&mut self, id: ServiceGroupId) -> Result<Vec<StoredServiceGroup>>;

    fn service(&mut self, id: ServiceId) -> Result<Option<StoredService>>;
    fn list_services(
        &mut self,
        query: &ServiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredService>>;
    fn insert_service(&mut self, service: &StoredService) -> Result<()>;
    fn update_service(&mut self, service: &StoredService) -> Result<()>;

    fn unit(&mut self, id: UnitId) -> Result<Option<StoredUnit>>;
    fn list_units(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredUnit>>;
    fn insert_unit(&mut self, unit: &StoredUnit) -> Result<()>;
    fn update_unit(&mut self, unit: &StoredUnit) -> Result<()>;

    fn unit_ratio(&mut self, id: UnitRatioId) -> Result<Option<StoredUnitRatio>>;
    fn list_unit_ratios(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredUnitRatio>>;
    fn insert_unit_ratio(&mut self, ratio: &StoredUnitRatio) -> Result<()>;
    fn update_unit_ratio(&mut self, ratio: &StoredUnitRatio) -> Result<()>;
    /// The ratio between two units that is not archived.
    fn active_ratio(&mut self, from: UnitId, to: UnitId) -> Result<Option<StoredUnitRatio>>;

    fn price(&mut self, id: PriceId) -> Result<Option<StoredPrice>>;
    fn list_prices(
        &mut self,
        query: &PriceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredPrice>>;
    fn insert_price(&mut self, price: &StoredPrice) -> Result<()>;
    fn update_price(&mut self, price: &StoredPrice) -> Result<()>;
    /// The price of `key` that is not archived.
    fn active_price(&mut self, key: &StoredPriceKey) -> Result<Option<StoredPrice>>;

    /// How many open job and quote items refer to `reference`.
    fn open_items_referencing(&mut self, reference: PricingRef) -> Result<u32>;
}
