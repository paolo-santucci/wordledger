//! Price lists: a list becomes a service group, its items services and prices.

use std::collections::BTreeMap;

use wl_backend_api::ReviewReason;
use wl_domain::{
    CivilDate, CodeSet, Currency, PriceRow, RecordId, ServiceGroupRow, ServiceRow, UnitKind,
    UnitPrice, UnitRow, UnitSnapshotRow,
};

use super::row::Row;
use super::{Converter, Index};
use crate::stage::{StageError, derive_id};

pub(super) const LIST: &[&str] = &["source_id", "name", "currency", "client_source_id"];
pub(super) const ITEM: &[&str] = &[
    "source_id",
    "price_list_source_id",
    "service",
    "unit",
    "price",
    "valid_from",
];

/// The unit of a volume the source gives in words, when no price list names one.
const WORDS: &str = "words";
/// The unit of an item whose source names none.
const UNNAMED_UNIT: &str = "TO3000";

struct PriceList {
    group: RecordId,
    client: Option<RecordId>,
    currency: Currency,
}

struct Candidate {
    row: PriceRow,
    valid_from: Option<CivilDate>,
}

impl Converter<'_> {
    pub(super) fn prices(&mut self) -> Result<(), StageError> {
        let lists = self.price_lists();
        // By client, service, unit and currency: only one price may be active.
        let mut active: BTreeMap<(RecordId, RecordId, String), Candidate> = BTreeMap::new();
        for row in self.rows("price_item") {
            let list = row
                .text("price_list_source_id")
                .and_then(|key| lists.get(key));
            let Some(list) = list else {
                self.review.leave_out(&row, ReviewReason::MissingReference);
                continue;
            };
            let service_id = self.service(&row, list.group);
            let unit = self.unit(&row);
            let valid_from = row.date("valid_from", &mut self.review);
            let price = row
                .decimal("price", &mut self.review)
                .and_then(|text| UnitPrice::parse(list.currency, &text).ok());
            // The service and its unit are loaded; a price is not made up.
            let Some(price) = price else {
                self.review.note(&row, ReviewReason::UnknownAmount);
                continue;
            };
            let currency = list.currency.code().as_str().to_owned();
            let candidate = Candidate {
                valid_from,
                row: PriceRow {
                    id: row.staged.id,
                    client_id: list.client,
                    service_id,
                    unit_id: unit.id,
                    currency: currency.clone(),
                    unit_price: price.to_canonical_string(),
                    copied_from_id: None,
                    created_at: self.created(valid_from),
                },
            };
            // The group is the list, so client and currency follow from the service.
            let place = (service_id, unit.id, currency);
            let Some(held) = active.remove(&place) else {
                active.insert(place, candidate);
                continue;
            };
            self.review.note(&row, ReviewReason::SupersededPrice);
            let (kept, archived) = if candidate.valid_from >= held.valid_from {
                (candidate, held)
            } else {
                (held, candidate)
            };
            self.records.archived_prices.push(archived.row);
            active.insert(place, kept);
        }
        let mut prices: Vec<PriceRow> = active.into_values().map(|held| held.row).collect();
        prices.sort_by_key(|price| price.id);
        self.records.business.prices = prices;
        Ok(())
    }

    fn price_lists(&mut self) -> Index<PriceList> {
        let mut lists = Index::default();
        for row in self.rows("price_list") {
            let client = self.client_of(&row).cloned();
            if client.is_none() && row.text("client_source_id").is_some() {
                self.review.leave_out(&row, ReviewReason::MissingReference);
                continue;
            }
            let fallback = client.as_ref().map_or(self.base, |client| client.currency);
            let currency = row.currency(&mut self.review).unwrap_or(fallback);
            let name = self.named(&row, "name");
            let group = row.staged.id;
            self.records.business.service_groups.push(ServiceGroupRow {
                id: group,
                parent_id: None,
                name,
                created_at: self.at,
            });
            lists.insert(
                &row.staged.key,
                PriceList {
                    group,
                    client: client.map(|client| client.id),
                    currency,
                },
            );
        }
        lists
    }

    /// The service of this name in the group, made once.
    fn service(&mut self, row: &Row<'_>, group: RecordId) -> RecordId {
        let name = self.named(row, "service");
        let id = derive_id("service", &format!("{group}/{}", name.to_lowercase()));
        let services = &mut self.records.business.services;
        if services.iter().all(|service| service.id != id) {
            services.push(ServiceRow {
                id,
                group_id: group,
                service_type: name.clone(),
                name,
                source_language: None,
                target_language: None,
                created_at: self.at,
            });
        }
        id
    }

    /// The unit the row names, made once. A sheet's code list may say which
    /// kind it is; any other name is a unit of its own.
    pub(super) fn unit(&mut self, row: &Row<'_>) -> UnitSnapshotRow {
        let Some(source) = row.code("unit") else {
            self.review.note(row, ReviewReason::Incomplete);
            return self.named_unit(UNNAMED_UNIT, UnitKind::Custom);
        };
        if !source.listed {
            self.review.keep(row, "unit", ReviewReason::UnknownCode);
        }
        let kind = UnitKind::parse_code(&source.code).unwrap_or(UnitKind::Custom);
        let name = row.text("unit").unwrap_or(UNNAMED_UNIT);
        self.named_unit(name, kind)
    }

    /// The unit words are counted in: the one the price lists use, if any.
    pub(super) fn words(&mut self) -> UnitSnapshotRow {
        let held = self
            .units
            .values()
            .find(|unit| unit.kind == UnitKind::Words.code());
        match held {
            Some(unit) => unit.clone(),
            None => self.named_unit(WORDS, UnitKind::Words),
        }
    }

    fn named_unit(&mut self, name: &str, kind: UnitKind) -> UnitSnapshotRow {
        let key = name.trim().to_lowercase();
        if let Some(unit) = self.units.get(&key) {
            return unit.clone();
        }
        let unit = UnitSnapshotRow {
            id: derive_id("unit", &key),
            kind: kind.code().to_owned(),
            name: name.trim().to_owned(),
        };
        self.records.business.units.push(UnitRow {
            id: unit.id,
            kind: unit.kind.clone(),
            name: unit.name.clone(),
            created_at: self.at,
        });
        self.units.insert(key, unit.clone());
        unit
    }
}
