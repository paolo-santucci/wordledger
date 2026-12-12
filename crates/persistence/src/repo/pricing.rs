//! The service catalogue, units, ratios and prices. Lists of groups, services and
//! units are keyed by name; lists of ratios and prices by creation time.

use rusqlite::{Params, Row, params, types::FromSql};
use wl_application::{
    PricingRef, PricingTx, StoredPrice, StoredPriceKey, StoredService, StoredServiceGroup,
    StoredUnit, StoredUnitRatio, query::Keyset,
};
use wl_backend_api::{
    ArchivedFilter, BackendError, CatalogQuery, ClientId, PriceId, PriceQuery, PriceScope, Result,
    ServiceGroupId, ServiceId, ServiceQuery, UnitId, UnitRatioId,
};
use wl_domain::{CodeSet, JobStatus, QuoteStatus, RecordId, UtcTimestamp};

use crate::{SqliteBusinessTx, error::sql};

/// One row of `T`, read in the column order of its `SELECT_*` statement.
type Read<T> = fn(&Row<'_>) -> Result<T>;

const SELECT_GROUP: &str =
    "SELECT id, parent_id, name, archived_at, created_at, revision FROM service_group";
const SELECT_SERVICE: &str = "SELECT id, group_id, name, service_type, source_language,
    target_language, archived_at, created_at, revision FROM service";
const SELECT_UNIT: &str = "SELECT id, kind, name, archived_at, created_at, revision FROM unit";
const SELECT_RATIO: &str = "SELECT id, from_unit_id, to_unit_id, ratio, archived_at, created_at,
    revision FROM unit_ratio";
const SELECT_PRICE: &str = "SELECT id, client_id, service_id, unit_id, currency, unit_price,
    copied_from_id, archived_at, created_at, revision FROM price";

/// The rows after the position `(?1, ?2)` whose archived state is `?3`, in
/// `(key, id)` order. A `NULL` position or state does not filter.
fn page(select: &str, key: &str, filter: &str) -> String {
    format!(
        "{select} WHERE (?1 IS NULL OR ({key}, id) > (?1, ?2))
            AND (?3 IS NULL OR (archived_at IS NOT NULL) = ?3) {filter}
            ORDER BY {key}, id"
    )
}

fn archived_state(filter: ArchivedFilter) -> Option<bool> {
    match filter {
        ArchivedFilter::Active => Some(false),
        ArchivedFilter::Archived => Some(true),
        ArchivedFilter::All => None,
    }
}

fn position(after: Option<&Keyset>) -> (Option<&str>, Option<String>) {
    let key = after.map(|last| last.key.as_str());
    (key, after.map(|last| last.id.to_string()))
}

fn column<T: FromSql>(row: &Row<'_>, index: usize) -> Result<T> {
    row.get(index).map_err(sql)
}

/// A stored id or time that is not one means the dataset was not written by us.
fn record_id(text: &str) -> Result<RecordId> {
    RecordId::parse(text).map_err(|_| BackendError::DatasetDamaged)
}

fn optional_id(row: &Row<'_>, index: usize) -> Result<Option<RecordId>> {
    let text: Option<String> = column(row, index)?;
    text.as_deref().map(record_id).transpose()
}

fn id_at(row: &Row<'_>, index: usize) -> Result<RecordId> {
    record_id(&column::<String>(row, index)?)
}

fn timestamp(text: &str) -> Result<UtcTimestamp> {
    UtcTimestamp::parse_rfc3339(text).map_err(|_| BackendError::DatasetDamaged)
}

fn time_at(row: &Row<'_>, index: usize) -> Result<UtcTimestamp> {
    timestamp(&column::<String>(row, index)?)
}

fn optional_time(row: &Row<'_>, index: usize) -> Result<Option<UtcTimestamp>> {
    let text: Option<String> = column(row, index)?;
    text.as_deref().map(timestamp).transpose()
}

fn group_row(row: &Row<'_>) -> Result<StoredServiceGroup> {
    Ok(StoredServiceGroup {
        id: ServiceGroupId(id_at(row, 0)?),
        parent: optional_id(row, 1)?.map(ServiceGroupId),
        name: column(row, 2)?,
        archived_at: optional_time(row, 3)?,
        created_at: time_at(row, 4)?,
        revision: column(row, 5)?,
    })
}

fn service_row(row: &Row<'_>) -> Result<StoredService> {
    Ok(StoredService {
        id: ServiceId(id_at(row, 0)?),
        group: ServiceGroupId(id_at(row, 1)?),
        name: column(row, 2)?,
        service_type: column(row, 3)?,
        source_language: column(row, 4)?,
        target_language: column(row, 5)?,
        archived_at: optional_time(row, 6)?,
        created_at: time_at(row, 7)?,
        revision: column(row, 8)?,
    })
}

fn unit_row(row: &Row<'_>) -> Result<StoredUnit> {
    Ok(StoredUnit {
        id: UnitId(id_at(row, 0)?),
        kind: column(row, 1)?,
        name: column(row, 2)?,
        archived_at: optional_time(row, 3)?,
        created_at: time_at(row, 4)?,
        revision: column(row, 5)?,
    })
}

fn ratio_row(row: &Row<'_>) -> Result<StoredUnitRatio> {
    Ok(StoredUnitRatio {
        id: UnitRatioId(id_at(row, 0)?),
        from: UnitId(id_at(row, 1)?),
        to: UnitId(id_at(row, 2)?),
        ratio: column(row, 3)?,
        archived_at: optional_time(row, 4)?,
        created_at: time_at(row, 5)?,
        revision: column(row, 6)?,
    })
}

fn price_row(row: &Row<'_>) -> Result<StoredPrice> {
    Ok(StoredPrice {
        id: PriceId(id_at(row, 0)?),
        client: optional_id(row, 1)?.map(ClientId),
        service: ServiceId(id_at(row, 2)?),
        unit: UnitId(id_at(row, 3)?),
        currency: column(row, 4)?,
        unit_price: column(row, 5)?,
        copied_from: optional_id(row, 6)?.map(PriceId),
        archived_at: optional_time(row, 7)?,
        created_at: time_at(row, 8)?,
        revision: column(row, 9)?,
    })
}

impl SqliteBusinessTx<'_> {
    /// The first `limit` rows of `query` that `keep` accepts.
    fn rows<T>(
        &self,
        query: &str,
        params: impl Params,
        read: Read<T>,
        limit: u16,
        keep: impl Fn(&T) -> bool,
    ) -> Result<Vec<T>> {
        let mut statement = self.connection().prepare(query).map_err(sql)?;
        let mut rows = statement.query(params).map_err(sql)?;
        let mut found = Vec::new();
        while found.len() < usize::from(limit) {
            let Some(row) = rows.next().map_err(sql)? else {
                break;
            };
            let record = read(row)?;
            if keep(&record) {
                found.push(record);
            }
        }
        Ok(found)
    }

    /// The row of `id` in the table `select` reads.
    fn by_id<T>(&self, select: &str, id: RecordId, read: Read<T>) -> Result<Option<T>> {
        let query = format!("{select} WHERE id=?1");
        let found = self.rows(&query, params![id.to_string()], read, 1, |_| true)?;
        Ok(found.into_iter().next())
    }

    fn write_group(&self, statement: &str, group: &StoredServiceGroup) -> Result<usize> {
        let values = params![
            group.id.0.to_string(),
            group.parent.map(|parent| parent.0.to_string()),
            group.name,
            group.archived_at.map(UtcTimestamp::to_rfc3339),
            group.created_at.to_rfc3339(),
            group.revision,
        ];
        self.connection().execute(statement, values).map_err(sql)
    }

    fn write_service(&self, statement: &str, service: &StoredService) -> Result<usize> {
        let values = params![
            service.id.0.to_string(),
            service.group.0.to_string(),
            service.name,
            service.service_type,
            service.source_language,
            service.target_language,
            service.archived_at.map(UtcTimestamp::to_rfc3339),
            service.created_at.to_rfc3339(),
            service.revision,
        ];
        self.connection().execute(statement, values).map_err(sql)
    }

    fn write_unit(&self, statement: &str, unit: &StoredUnit) -> Result<usize> {
        let values = params![
            unit.id.0.to_string(),
            unit.kind,
            unit.name,
            unit.archived_at.map(UtcTimestamp::to_rfc3339),
            unit.created_at.to_rfc3339(),
            unit.revision,
        ];
        self.connection().execute(statement, values).map_err(sql)
    }

    fn write_ratio(&self, statement: &str, ratio: &StoredUnitRatio) -> Result<usize> {
        let values = params![
            ratio.id.0.to_string(),
            ratio.from.0.to_string(),
            ratio.to.0.to_string(),
            ratio.ratio,
            ratio.archived_at.map(UtcTimestamp::to_rfc3339),
            ratio.created_at.to_rfc3339(),
            ratio.revision,
        ];
        self.connection().execute(statement, values).map_err(sql)
    }

    fn write_price(&self, statement: &str, price: &StoredPrice) -> Result<usize> {
        let values = params![
            price.id.0.to_string(),
            price.client.map(|client| client.0.to_string()),
            price.service.0.to_string(),
            price.unit.0.to_string(),
            price.currency,
            price.unit_price,
            price.copied_from.map(|source| source.0.to_string()),
            price.archived_at.map(UtcTimestamp::to_rfc3339),
            price.created_at.to_rfc3339(),
            price.revision,
        ];
        self.connection().execute(statement, values).map_err(sql)
    }
}

/// An `UPDATE` of one row by id changed it, or there is none.
fn updated(changed: usize) -> Result<()> {
    match changed {
        0 => Err(BackendError::NotFound),
        _ => Ok(()),
    }
}

impl PricingTx for SqliteBusinessTx<'_> {
    fn service_group(&mut self, id: ServiceGroupId) -> Result<Option<StoredServiceGroup>> {
        self.by_id(SELECT_GROUP, id.0, group_row)
    }

    fn list_service_groups(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredServiceGroup>> {
        let (key, id) = position(after);
        let values = params![key, id, archived_state(query.archived)];
        let query = page(SELECT_GROUP, "name", "");
        self.rows(&query, values, group_row, limit, |_| true)
    }

    fn insert_service_group(&mut self, group: &StoredServiceGroup) -> Result<()> {
        let statement = "INSERT INTO service_group(id, parent_id, name, archived_at,
            created_at, revision) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
        self.write_group(statement, group)?;
        Ok(())
    }

    fn update_service_group(&mut self, group: &StoredServiceGroup) -> Result<()> {
        let statement = "UPDATE service_group SET parent_id=?2, name=?3, archived_at=?4,
            created_at=?5, revision=?6 WHERE id=?1";
        updated(self.write_group(statement, group)?)
    }

    fn group_ancestors(&mut self, id: ServiceGroupId) -> Result<Vec<StoredServiceGroup>> {
        let mut seen = vec![id];
        let mut chain = Vec::new();
        let mut next = self.service_group(id)?.and_then(|group| group.parent);
        while let Some(parent) = next {
            // A stored cycle would never reach a root.
            if seen.contains(&parent) {
                return Err(BackendError::DatasetDamaged);
            }
            seen.push(parent);
            let group = self
                .service_group(parent)?
                .ok_or(BackendError::DatasetDamaged)?;
            next = group.parent;
            chain.push(group);
        }
        Ok(chain)
    }

    fn service(&mut self, id: ServiceId) -> Result<Option<StoredService>> {
        self.by_id(SELECT_SERVICE, id.0, service_row)
    }

    fn list_services(
        &mut self,
        query: &ServiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredService>> {
        let (key, id) = position(after);
        let group = query.group.map(|group| group.0.to_string());
        let values = params![key, id, archived_state(query.archived), group];
        // Matched here because SQLite folds the case of ASCII letters only.
        let search = query.search.as_deref().map(str::to_lowercase);
        let matches = |service: &StoredService| {
            search
                .as_deref()
                .is_none_or(|text| service.name.to_lowercase().contains(text))
        };
        let query = page(SELECT_SERVICE, "name", "AND (?4 IS NULL OR group_id = ?4)");
        self.rows(&query, values, service_row, limit, matches)
    }

    fn insert_service(&mut self, service: &StoredService) -> Result<()> {
        let statement = "INSERT INTO service(id, group_id, name, service_type, source_language,
            target_language, archived_at, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
        self.write_service(statement, service)?;
        Ok(())
    }

    fn update_service(&mut self, service: &StoredService) -> Result<()> {
        let statement = "UPDATE service SET group_id=?2, name=?3, service_type=?4,
            source_language=?5, target_language=?6, archived_at=?7, created_at=?8, revision=?9
            WHERE id=?1";
        updated(self.write_service(statement, service)?)
    }

    fn unit(&mut self, id: UnitId) -> Result<Option<StoredUnit>> {
        self.by_id(SELECT_UNIT, id.0, unit_row)
    }

    fn list_units(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredUnit>> {
        let (key, id) = position(after);
        let values = params![key, id, archived_state(query.archived)];
        let query = page(SELECT_UNIT, "name", "");
        self.rows(&query, values, unit_row, limit, |_| true)
    }

    fn insert_unit(&mut self, unit: &StoredUnit) -> Result<()> {
        let statement = "INSERT INTO unit(id, kind, name, archived_at, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
        self.write_unit(statement, unit)?;
        Ok(())
    }

    fn update_unit(&mut self, unit: &StoredUnit) -> Result<()> {
        let statement = "UPDATE unit SET kind=?2, name=?3, archived_at=?4, created_at=?5,
            revision=?6 WHERE id=?1";
        updated(self.write_unit(statement, unit)?)
    }

    fn unit_ratio(&mut self, id: UnitRatioId) -> Result<Option<StoredUnitRatio>> {
        self.by_id(SELECT_RATIO, id.0, ratio_row)
    }

    fn list_unit_ratios(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredUnitRatio>> {
        let (key, id) = position(after);
        let values = params![key, id, archived_state(query.archived)];
        let query = page(SELECT_RATIO, "created_at", "");
        self.rows(&query, values, ratio_row, limit, |_| true)
    }

    fn insert_unit_ratio(&mut self, ratio: &StoredUnitRatio) -> Result<()> {
        let statement = "INSERT INTO unit_ratio(id, from_unit_id, to_unit_id, ratio,
            archived_at, created_at, revision) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
        self.write_ratio(statement, ratio)?;
        Ok(())
    }

    fn update_unit_ratio(&mut self, ratio: &StoredUnitRatio) -> Result<()> {
        let statement = "UPDATE unit_ratio SET from_unit_id=?2, to_unit_id=?3, ratio=?4,
            archived_at=?5, created_at=?6, revision=?7 WHERE id=?1";
        updated(self.write_ratio(statement, ratio)?)
    }

    fn active_ratio(&mut self, from: UnitId, to: UnitId) -> Result<Option<StoredUnitRatio>> {
        let query = format!(
            "{SELECT_RATIO} WHERE from_unit_id=?1 AND to_unit_id=?2 AND archived_at IS NULL"
        );
        let values = params![from.0.to_string(), to.0.to_string()];
        let found = self.rows(&query, values, ratio_row, 1, |_| true)?;
        Ok(found.into_iter().next())
    }

    fn price(&mut self, id: PriceId) -> Result<Option<StoredPrice>> {
        self.by_id(SELECT_PRICE, id.0, price_row)
    }

    fn list_prices(
        &mut self,
        query: &PriceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredPrice>> {
        let (key, id) = position(after);
        let (any_scope, client) = match query.scope {
            PriceScope::All => (true, None),
            PriceScope::General => (false, None),
            PriceScope::Client(client) => (false, Some(client.0.to_string())),
        };
        let service = query.service.map(|service| service.0.to_string());
        let state = archived_state(query.archived);
        let values = params![key, id, state, any_scope, client, service];
        let query = page(
            SELECT_PRICE,
            "created_at",
            "AND (?4 OR client_id IS ?5) AND (?6 IS NULL OR service_id = ?6)",
        );
        self.rows(&query, values, price_row, limit, |_| true)
    }

    fn insert_price(&mut self, price: &StoredPrice) -> Result<()> {
        let statement = "INSERT INTO price(id, client_id, service_id, unit_id, currency,
            unit_price, copied_from_id, archived_at, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)";
        self.write_price(statement, price)?;
        Ok(())
    }

    fn update_price(&mut self, price: &StoredPrice) -> Result<()> {
        let statement = "UPDATE price SET client_id=?2, service_id=?3, unit_id=?4, currency=?5,
            unit_price=?6, copied_from_id=?7, archived_at=?8, created_at=?9, revision=?10
            WHERE id=?1";
        updated(self.write_price(statement, price)?)
    }

    fn active_price(&mut self, key: &StoredPriceKey) -> Result<Option<StoredPrice>> {
        let query = format!(
            "{SELECT_PRICE} WHERE client_id IS ?1 AND service_id=?2 AND unit_id=?3
                AND currency=?4 AND archived_at IS NULL"
        );
        let values = params![
            key.client.map(|client| client.0.to_string()),
            key.service.0.to_string(),
            key.unit.0.to_string(),
            key.currency,
        ];
        let found = self.rows(&query, values, price_row, 1, |_| true)?;
        Ok(found.into_iter().next())
    }

    /// A job is open while its status is; a quote item while its quote is
    /// neither converted nor rejected.
    fn open_items_referencing(&mut self, reference: PricingRef) -> Result<u32> {
        let (refers, id) = match reference {
            PricingRef::ServiceGroup(id) => ("service_group_id = ?1", id.0),
            PricingRef::Service(id) => ("service_id = ?1", id.0),
            PricingRef::Unit(id) => ("(unit_id = ?1 OR source_unit_id = ?1)", id.0),
            PricingRef::Price(id) => ("price_id = ?1", id.0),
        };
        let jobs = format!("SELECT COUNT(*) FROM job WHERE status = ?2 AND {refers}");
        let quote_items = format!(
            "SELECT COUNT(*) FROM quote_item WHERE {refers} AND quote_id IN
                (SELECT id FROM quote WHERE converted_at IS NULL AND status <> ?2)"
        );
        let id = id.to_string();
        let count = |query: &str, status: &str| {
            self.connection()
                .query_row(query, params![id, status], |row| row.get::<_, u32>(0))
                .map_err(sql)
        };
        let open_jobs = count(&jobs, JobStatus::Open.code())?;
        let open_quote_items = count(&quote_items, QuoteStatus::Rejected.code())?;
        Ok(open_jobs.saturating_add(open_quote_items))
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, CodeSeries, PricingRef, PricingTx, StoredPrice,
        StoredPriceKey, StoredService, StoredServiceGroup, StoredUnit, StoredUnitRatio,
        query::Keyset,
    };
    use wl_backend_api::{
        ArchivedFilter, BackendError, CatalogQuery, ClientId, PriceId, PriceQuery, PriceScope,
        Result, ServiceGroupId, ServiceId, ServiceQuery, UnitId, UnitRatioId,
    };

    use crate::SqliteBusinessTx;
    use crate::repo::testing::{id, now, store};

    fn group(byte: u8, parent: Option<u8>, name: &str) -> StoredServiceGroup {
        StoredServiceGroup {
            id: ServiceGroupId(id(byte)),
            parent: parent.map(|parent| ServiceGroupId(id(parent))),
            name: name.into(),
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn service(byte: u8, name: &str) -> StoredService {
        StoredService {
            id: ServiceId(id(byte)),
            group: ServiceGroupId(id(1)),
            name: name.into(),
            service_type: "future-type".into(),
            source_language: Some("it".into()),
            target_language: None,
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn unit(byte: u8, name: &str) -> StoredUnit {
        StoredUnit {
            id: UnitId(id(byte)),
            kind: "future-kind".into(),
            name: name.into(),
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn ratio(byte: u8, from: u8, to: u8) -> StoredUnitRatio {
        StoredUnitRatio {
            id: UnitRatioId(id(byte)),
            from: UnitId(id(from)),
            to: UnitId(id(to)),
            ratio: "250.0000000001".into(),
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn price(byte: u8, client: Option<u8>, currency: &str) -> StoredPrice {
        StoredPrice {
            id: PriceId(id(byte)),
            client: client.map(|client| ClientId(id(client))),
            service: ServiceId(id(10)),
            unit: UnitId(id(20)),
            currency: currency.into(),
            unit_price: "0.085500".into(),
            copied_from: None,
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn key(price: &StoredPrice) -> StoredPriceKey {
        StoredPriceKey {
            client: price.client,
            service: price.service,
            unit: price.unit,
            currency: price.currency.clone(),
        }
    }

    fn after(name: &str, byte: u8) -> Keyset {
        Keyset {
            key: name.into(),
            id: id(byte),
        }
    }

    fn insert_client(tx: &mut SqliteBusinessTx<'_>) -> Result<()> {
        let code = tx.allocate_code(CodeSeries::Client, now(), AuditActor::Gui)?;
        tx.connection()
            .execute(
                "INSERT INTO client(id, code, display_name, default_currency, created_at)
                    VALUES (?1, ?2, 'Synthetic', 'EUR', ?3)",
                params![id(90).to_string(), code.as_str(), now().to_rfc3339()],
            )
            .unwrap();
        Ok(())
    }

    /// Group 1, service 10, units 20 and 21, client 90.
    fn insert_catalogue(tx: &mut SqliteBusinessTx<'_>) -> Result<()> {
        insert_client(tx)?;
        tx.insert_service_group(&group(1, None, "Translation"))?;
        tx.insert_service(&service(10, "Legal"))?;
        tx.insert_unit(&unit(20, "words"))?;
        tx.insert_unit(&unit(21, "pages"))
    }

    #[test]
    fn every_record_round_trips_and_is_updated_whole() {
        let (_root, store) = store();
        store.write(insert_catalogue).unwrap();

        store
            .write(|tx| {
                let child = group(2, Some(1), "Child");
                let ratio = ratio(30, 20, 21);
                let general = price(40, None, "EUR");
                let mut copy = price(41, Some(90), "EUR");
                copy.copied_from = Some(general.id);
                tx.insert_service_group(&child)?;
                tx.insert_unit_ratio(&ratio)?;
                tx.insert_price(&general)?;
                tx.insert_price(&copy)?;
                assert_eq!(tx.service_group(child.id)?, Some(child));
                assert_eq!(tx.service(ServiceId(id(10)))?, Some(service(10, "Legal")));
                assert_eq!(tx.unit(UnitId(id(20)))?, Some(unit(20, "words")));
                assert_eq!(tx.unit_ratio(ratio.id)?, Some(ratio));
                assert_eq!(tx.price(general.id)?, Some(general));
                assert_eq!(tx.price(copy.id)?, Some(copy));
                Ok(())
            })
            .unwrap();

        store
            .write(|tx| {
                let mut root = group(1, None, "Renamed");
                let mut changed = service(10, "Changed");
                changed.source_language = None;
                changed.target_language = Some("en".into());
                let mut words = unit(20, "parole");
                let mut ratio = ratio(30, 21, 20);
                ratio.ratio = "0.004".into();
                let mut general = price(40, None, "CHF");
                general.unit_price = "12".into();
                (root.revision, changed.revision, words.revision) = (1, 2, 3);
                (ratio.revision, general.revision) = (4, 5);
                root.archived_at = Some(now());
                changed.archived_at = Some(now());
                words.archived_at = Some(now());
                ratio.archived_at = Some(now());
                general.archived_at = Some(now());
                tx.update_service_group(&root)?;
                tx.update_service(&changed)?;
                tx.update_unit(&words)?;
                tx.update_unit_ratio(&ratio)?;
                tx.update_price(&general)?;
                assert_eq!(tx.service_group(root.id)?, Some(root));
                assert_eq!(tx.service(changed.id)?, Some(changed));
                assert_eq!(tx.unit(words.id)?, Some(words));
                assert_eq!(tx.unit_ratio(ratio.id)?, Some(ratio));
                assert_eq!(tx.price(general.id)?, Some(general));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn unknown_ids_are_none_and_their_updates_are_not_found() {
        let (_root, store) = store();

        store
            .write(|tx| {
                assert_eq!(tx.service_group(ServiceGroupId(id(1)))?, None);
                assert_eq!(tx.service(ServiceId(id(1)))?, None);
                assert_eq!(tx.unit(UnitId(id(1)))?, None);
                assert_eq!(tx.unit_ratio(UnitRatioId(id(1)))?, None);
                assert_eq!(tx.price(PriceId(id(1)))?, None);
                assert_eq!(tx.group_ancestors(ServiceGroupId(id(1)))?, []);
                let missing = [
                    tx.update_service_group(&group(1, None, "x")),
                    tx.update_service(&service(1, "x")),
                    tx.update_unit(&unit(1, "x")),
                    tx.update_unit_ratio(&ratio(1, 2, 3)),
                    tx.update_price(&price(1, None, "EUR")),
                ];
                assert_eq!(missing, [const { Err(BackendError::NotFound) }; 5]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn active_price_and_active_ratio_ignore_archived_rows() {
        let (_root, store) = store();
        store.write(insert_catalogue).unwrap();

        store
            .write(|tx| {
                let mut old_price = price(40, None, "EUR");
                old_price.archived_at = Some(now());
                let mut old_ratio = ratio(30, 20, 21);
                old_ratio.archived_at = Some(now());
                tx.insert_price(&old_price)?;
                tx.insert_unit_ratio(&old_ratio)?;
                assert_eq!(tx.active_price(&key(&old_price))?, None);
                assert_eq!(tx.active_ratio(old_ratio.from, old_ratio.to)?, None);

                let general = price(41, None, "EUR");
                let own = price(42, Some(90), "EUR");
                let active = ratio(31, 20, 21);
                tx.insert_price(&general)?;
                tx.insert_price(&own)?;
                tx.insert_unit_ratio(&active)?;
                assert_eq!(tx.active_price(&key(&general))?, Some(general.clone()));
                assert_eq!(tx.active_price(&key(&own))?, Some(own));
                assert_eq!(tx.active_price(&key(&price(0, None, "CHF")))?, None);
                assert_eq!(
                    tx.active_ratio(active.from, active.to)?,
                    Some(active.clone())
                );
                assert_eq!(tx.active_ratio(active.to, active.from)?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn group_ancestors_returns_the_chain_and_rejects_a_stored_cycle() {
        let (_root, store) = store();

        store
            .write(|tx| {
                tx.insert_service_group(&group(1, None, "root"))?;
                tx.insert_service_group(&group(2, Some(1), "middle"))?;
                tx.insert_service_group(&group(3, Some(2), "leaf"))?;
                assert_eq!(
                    tx.group_ancestors(ServiceGroupId(id(3)))?,
                    [group(2, Some(1), "middle"), group(1, None, "root")]
                );
                assert_eq!(tx.group_ancestors(ServiceGroupId(id(1)))?, []);

                tx.update_service_group(&group(1, Some(3), "root"))?;
                assert_eq!(
                    tx.group_ancestors(ServiceGroupId(id(3))),
                    Err(BackendError::DatasetDamaged)
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn lists_filter_and_page_in_key_then_id_order() {
        let (_root, store) = store();
        store.write(insert_catalogue).unwrap();

        store
            .write(|tx| {
                let mut archived = service(13, "Archived");
                archived.archived_at = Some(now());
                tx.insert_service(&service(12, "Perizia È"))?;
                tx.insert_service(&service(11, "Legal"))?;
                tx.insert_service(&archived)?;
                let names = |rows: Vec<StoredService>| -> Vec<_> {
                    rows.into_iter().map(|row| row.id).collect()
                };
                let all = ServiceQuery::default();
                let ids = |bytes: &[u8]| -> Vec<_> {
                    bytes.iter().map(|byte| ServiceId(id(*byte))).collect()
                };
                assert_eq!(names(tx.list_services(&all, None, 2)?), ids(&[10, 11]));
                let next = after("Legal", 10);
                assert_eq!(
                    names(tx.list_services(&all, Some(&next), 9)?),
                    ids(&[11, 12])
                );
                let search = ServiceQuery {
                    search: Some("a è".into()),
                    ..ServiceQuery::default()
                };
                assert_eq!(names(tx.list_services(&search, None, 1)?), ids(&[12]));
                let other_group = ServiceQuery {
                    group: Some(ServiceGroupId(id(2))),
                    ..ServiceQuery::default()
                };
                assert_eq!(tx.list_services(&other_group, None, 9)?, []);
                let gone = ServiceQuery {
                    group: Some(ServiceGroupId(id(1))),
                    archived: ArchivedFilter::Archived,
                    search: None,
                };
                assert_eq!(names(tx.list_services(&gone, None, 9)?), ids(&[13]));

                let everything = CatalogQuery {
                    archived: ArchivedFilter::All,
                };
                let active = CatalogQuery::default();
                let units = tx.list_units(&active, None, 9)?;
                assert_eq!(units, [unit(21, "pages"), unit(20, "words")]);
                let next = after("pages", 21);
                assert_eq!(
                    tx.list_units(&everything, Some(&next), 9)?,
                    [unit(20, "words")]
                );
                tx.insert_service_group(&group(2, None, "Editing"))?;
                assert_eq!(
                    tx.list_service_groups(&active, None, 1)?,
                    [group(2, None, "Editing")]
                );

                tx.insert_unit_ratio(&ratio(31, 21, 20))?;
                tx.insert_unit_ratio(&ratio(30, 20, 21))?;
                let next = after(&now().to_rfc3339(), 30);
                assert_eq!(
                    tx.list_unit_ratios(&active, Some(&next), 9)?,
                    [ratio(31, 21, 20)]
                );

                let general = price(40, None, "EUR");
                let own = price(41, Some(90), "EUR");
                tx.insert_price(&own)?;
                tx.insert_price(&general)?;
                let scoped = |scope| PriceQuery {
                    scope,
                    service: Some(ServiceId(id(10))),
                    archived: ArchivedFilter::Active,
                };
                let both = [general.clone(), own.clone()];
                assert_eq!(tx.list_prices(&PriceQuery::default(), None, 9)?, both);
                let next = after(&now().to_rfc3339(), 40);
                assert_eq!(
                    tx.list_prices(&PriceQuery::default(), Some(&next), 9)?,
                    std::slice::from_ref(&own)
                );
                assert_eq!(
                    tx.list_prices(&scoped(PriceScope::General), None, 9)?,
                    [general]
                );
                let client = scoped(PriceScope::Client(ClientId(id(90))));
                assert_eq!(tx.list_prices(&client, None, 9)?, [own]);
                Ok(())
            })
            .unwrap();
    }

    fn insert_job(tx: &SqliteBusinessTx<'_>, byte: u8, code: &str, status: &str) {
        tx.connection()
            .execute(
                "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                    unit_price_minor, amount_minor, created_at, service_group_id, service_id,
                    unit_id, source_unit_id, price_id)
                    VALUES (?1, ?2, ?3, 'Job', ?4, 'EUR', '1', 0, 0, ?5, ?6, ?7, ?8, ?8, ?9)",
                params![
                    id(byte).to_string(),
                    code,
                    id(90).to_string(),
                    status,
                    now().to_rfc3339(),
                    id(1).to_string(),
                    id(10).to_string(),
                    id(20).to_string(),
                    id(40).to_string(),
                ],
            )
            .unwrap();
    }

    /// A quote with one item whose converted volume comes from unit 21.
    fn insert_quote(
        tx: &SqliteBusinessTx<'_>,
        byte: u8,
        code: &str,
        status: &str,
        converted: bool,
    ) {
        let database = tx.connection();
        database
            .execute(
                "INSERT INTO quote(id, code, client_id, title, currency, status, total_minor,
                    converted_at, created_at)
                    VALUES (?1, ?2, ?3, 'Quote', 'EUR', ?4, 0, ?5, ?6)",
                params![
                    id(byte).to_string(),
                    code,
                    id(90).to_string(),
                    status,
                    converted.then(|| now().to_rfc3339()),
                    now().to_rfc3339(),
                ],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO quote_item(id, quote_id, position, name, service_group_id,
                    service_id, pricing_mode, quantity, unit_id, source_unit_id, price_source,
                    price_id, amount_minor)
                    VALUES (?1, ?2, 1, 'Item', ?3, ?4, 'per_unit', '1', ?5, ?6, 'general', ?7, 0)",
                params![
                    id(byte + 100).to_string(),
                    id(byte).to_string(),
                    id(1).to_string(),
                    id(10).to_string(),
                    id(20).to_string(),
                    id(21).to_string(),
                    id(40).to_string(),
                ],
            )
            .unwrap();
    }

    #[test]
    fn open_items_referencing_counts_open_job_and_quote_items() {
        let (_root, store) = store();
        store.write(insert_catalogue).unwrap();

        store
            .write(|tx| {
                tx.insert_price(&price(40, None, "EUR"))?;
                let mut job_code = || {
                    let code = tx.allocate_code(CodeSeries::Job, now(), AuditActor::Gui)?;
                    Ok::<_, BackendError>(code.as_str().to_owned())
                };
                let codes = [job_code()?, job_code()?, job_code()?];
                insert_job(tx, 50, &codes[0], "open");
                insert_job(tx, 51, &codes[1], "delivered");
                insert_job(tx, 52, &codes[2], "cancelled");
                let mut quote_code = || {
                    let code = tx.allocate_code(CodeSeries::Quote, now(), AuditActor::Gui)?;
                    Ok::<_, BackendError>(code.as_str().to_owned())
                };
                let codes = [quote_code()?, quote_code()?, quote_code()?];
                insert_quote(tx, 60, &codes[0], "accepted", false);
                insert_quote(tx, 61, &codes[1], "rejected", false);
                insert_quote(tx, 62, &codes[2], "accepted", true);

                for reference in [
                    PricingRef::ServiceGroup(ServiceGroupId(id(1))),
                    PricingRef::Service(ServiceId(id(10))),
                    PricingRef::Unit(UnitId(id(20))),
                    PricingRef::Price(PriceId(id(40))),
                ] {
                    assert_eq!(tx.open_items_referencing(reference)?, 2, "{reference:?}");
                }
                // Unit 21 is only the source unit of the open quote item.
                let source = PricingRef::Unit(UnitId(id(21)));
                assert_eq!(tx.open_items_referencing(source)?, 1);
                let unused = PricingRef::Service(ServiceId(id(99)));
                assert_eq!(tx.open_items_referencing(unused)?, 0);
                Ok(())
            })
            .unwrap();
    }
}
