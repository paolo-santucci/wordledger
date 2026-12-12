//! Not implemented yet: every method answers `Unsupported`.

use wl_application::{
    PricingRef, PricingTx, StoredPrice, StoredPriceKey, StoredService, StoredServiceGroup,
    StoredUnit, StoredUnitRatio, query::Keyset,
};
use wl_backend_api::{
    BackendError, CatalogQuery, PriceId, PriceQuery, Result, ServiceGroupId, ServiceId,
    ServiceQuery, UnitId, UnitRatioId,
};

use crate::SqliteBusinessTx;

impl PricingTx for SqliteBusinessTx<'_> {
    fn service_group(&mut self, _id: ServiceGroupId) -> Result<Option<StoredServiceGroup>> {
        Err(BackendError::Unsupported)
    }

    fn list_service_groups(
        &mut self,
        _query: &CatalogQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredServiceGroup>> {
        Err(BackendError::Unsupported)
    }

    fn insert_service_group(&mut self, _group: &StoredServiceGroup) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_service_group(&mut self, _group: &StoredServiceGroup) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn group_ancestors(&mut self, _id: ServiceGroupId) -> Result<Vec<StoredServiceGroup>> {
        Err(BackendError::Unsupported)
    }

    fn service(&mut self, _id: ServiceId) -> Result<Option<StoredService>> {
        Err(BackendError::Unsupported)
    }

    fn list_services(
        &mut self,
        _query: &ServiceQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredService>> {
        Err(BackendError::Unsupported)
    }

    fn insert_service(&mut self, _service: &StoredService) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_service(&mut self, _service: &StoredService) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn unit(&mut self, _id: UnitId) -> Result<Option<StoredUnit>> {
        Err(BackendError::Unsupported)
    }

    fn list_units(
        &mut self,
        _query: &CatalogQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredUnit>> {
        Err(BackendError::Unsupported)
    }

    fn insert_unit(&mut self, _unit: &StoredUnit) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_unit(&mut self, _unit: &StoredUnit) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn unit_ratio(&mut self, _id: UnitRatioId) -> Result<Option<StoredUnitRatio>> {
        Err(BackendError::Unsupported)
    }

    fn list_unit_ratios(
        &mut self,
        _query: &CatalogQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredUnitRatio>> {
        Err(BackendError::Unsupported)
    }

    fn insert_unit_ratio(&mut self, _ratio: &StoredUnitRatio) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_unit_ratio(&mut self, _ratio: &StoredUnitRatio) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn active_ratio(&mut self, _from: UnitId, _to: UnitId) -> Result<Option<StoredUnitRatio>> {
        Err(BackendError::Unsupported)
    }

    fn price(&mut self, _id: PriceId) -> Result<Option<StoredPrice>> {
        Err(BackendError::Unsupported)
    }

    fn list_prices(
        &mut self,
        _query: &PriceQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredPrice>> {
        Err(BackendError::Unsupported)
    }

    fn insert_price(&mut self, _price: &StoredPrice) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_price(&mut self, _price: &StoredPrice) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn active_price(&mut self, _key: &StoredPriceKey) -> Result<Option<StoredPrice>> {
        Err(BackendError::Unsupported)
    }

    fn open_items_referencing(&mut self, _reference: PricingRef) -> Result<u32> {
        Err(BackendError::Unsupported)
    }
}
