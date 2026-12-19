//! The pricing operations of the mock.

use super::*;

impl PricingBackend for MockBackend {
    listed! {
        fn list_service_groups(q: &CatalogQuery, p: &PageRequest) -> Page<ServiceGroupView>;
        fn list_services(q: &ServiceQuery, p: &PageRequest) -> Page<ServiceView>;
        fn list_units(q: &CatalogQuery, p: &PageRequest) -> Page<UnitView>;
        fn list_ratios(q: &CatalogQuery, p: &PageRequest) -> Page<UnitRatioView>;
        fn list_prices(q: &PriceQuery, p: &PageRequest) -> Page<PriceView>;
    }

    by_id! {
        fn service(id: ServiceId) -> ServiceView;
        fn price(id: PriceId) -> PriceView;
    }

    by_revision! {
        fn update_service_group(id: ServiceGroupId, rev: i64, p: &ServiceGroupPatch) -> ServiceGroupView;
        fn archive_service_group(id: ServiceGroupId, rev: i64) -> ServiceGroupView;
        fn unarchive_service_group(id: ServiceGroupId, rev: i64) -> ServiceGroupView;
        fn update_service(id: ServiceId, rev: i64, p: &ServicePatch) -> ServiceView;
        fn archive_service(id: ServiceId, rev: i64) -> ServiceView;
        fn unarchive_service(id: ServiceId, rev: i64) -> ServiceView;
        fn update_unit(id: UnitId, rev: i64, p: &UnitPatch, ex: Execution) -> Outcome<UnitView>;
        fn archive_unit(id: UnitId, rev: i64, ex: Execution) -> Outcome<UnitView>;
        fn unarchive_unit(id: UnitId, rev: i64, ex: Execution) -> Outcome<UnitView>;
        fn update_ratio(id: UnitRatioId, rev: i64, p: &UnitRatioPatch, ex: Execution) -> Outcome<UnitRatioView>;
        fn archive_ratio(id: UnitRatioId, rev: i64, ex: Execution) -> Outcome<UnitRatioView>;
        fn update_price(id: PriceId, rev: i64, p: &PricePatch, ex: Execution) -> Outcome<PriceView>;
        fn archive_price(id: PriceId, rev: i64, ex: Execution) -> Outcome<PriceView>;
        fn unarchive_price(id: PriceId, rev: i64, ex: Execution) -> Outcome<PriceView>;
    }

    scripted! {
        fn create_service_group(r: &NewServiceGroup, key: Option<&IdempotencyKey>) -> ServiceGroupView;
        fn create_service(r: &NewService, key: Option<&IdempotencyKey>) -> ServiceView;
        fn create_unit(r: &NewUnit, key: Option<&IdempotencyKey>, ex: Execution) -> Outcome<UnitView>;
        fn create_ratio(r: &NewUnitRatio, key: Option<&IdempotencyKey>, ex: Execution) -> Outcome<UnitRatioView>;
        fn create_price(r: &NewPrice, key: Option<&IdempotencyKey>, ex: Execution) -> Outcome<PriceView>;
        fn copy_prices_to_client(r: &CopyPrices, key: Option<&IdempotencyKey>, ex: Execution) -> Outcome<Vec<PriceView>>;
        fn resolve_price(k: &PriceKey) -> PriceResolution;
        fn preview_item(r: &ItemPreview) -> PricingView;
    }
}
