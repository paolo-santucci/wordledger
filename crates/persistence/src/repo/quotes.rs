//! Quotations and their items. Reads return stored snapshots only: nothing here
//! joins to a current price, unit or ratio, and nothing is summed in SQL.

use rusqlite::{Params, Row, named_params, params};
use wl_application::{
    QuoteTx, StoredConversion, StoredConversionSnapshot, StoredPricing, StoredQuote,
    StoredQuoteItem, StoredUnitSnapshot, query::Keyset,
};
use wl_backend_api::{
    BackendError, ClientId, ContactId, JobId, PriceId, ProjectId, QuoteId, QuoteItemId, QuoteQuery,
    Result, RuleViolation, ServiceGroupId, ServiceId, UnitId,
};
use wl_domain::{CivilDate, CodeSet, HumanCode, RecordId, UtcTimestamp};

use crate::{SqliteBusinessTx, error::sql};

const SELECT_QUOTE: &str = "SELECT id, code, client_id, contact_id, title, currency, status,
    requested_on, answered_on, notes, total_minor, converted_at, conversion_target, project_id,
    cloned_from_id, created_at, revision FROM quote";

// ?N is the N-th column of SELECT_QUOTE, in both statements.
const INSERT_QUOTE: &str = "INSERT INTO quote(id, code, client_id, contact_id, title, currency,
    status, requested_on, answered_on, notes, total_minor, converted_at, conversion_target,
    project_id, cloned_from_id, created_at, revision)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)";

const UPDATE_QUOTE: &str = "UPDATE quote SET code=?2, client_id=?3, contact_id=?4, title=?5,
    currency=?6, status=?7, requested_on=?8, answered_on=?9, notes=?10, total_minor=?11,
    converted_at=?12, conversion_target=?13, project_id=?14, cloned_from_id=?15, created_at=?16,
    revision=?17 WHERE id=?1";

const SELECT_ITEMS: &str = "SELECT id, position, name, service_group_id, service_id, notes,
    pricing_mode, rate, quantity, unit_id, unit_kind, unit_name, source_quantity, source_unit_id,
    source_unit_kind, source_unit_name, conversion_ratio, price_source, price_id,
    minimum_fee_minor, amount_minor
    FROM quote_item WHERE quote_id=?1 ORDER BY position, id";

const INSERT_ITEM: &str = "INSERT INTO quote_item(id, quote_id, position, name, service_group_id,
    service_id, notes, pricing_mode, rate, quantity, unit_id, unit_kind, unit_name,
    source_quantity, source_unit_id, source_unit_kind, source_unit_name, conversion_ratio,
    price_source, price_id, minimum_fee_minor, amount_minor)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
    ?19, ?20, ?21, ?22)";

impl QuoteTx for SqliteBusinessTx<'_> {
    fn quote(&mut self, id: QuoteId) -> Result<Option<StoredQuote>> {
        let query = format!("{SELECT_QUOTE} WHERE id=?1");
        let found = self.select(&query, params![id.0.to_string()], read_quote)?;
        Ok(found.into_iter().next())
    }

    /// Ordered by creation then id; the keyset key is the creation timestamp.
    fn list_quotes(
        &mut self,
        query: &QuoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredQuote>> {
        // Every stored row sorts after the pair of empty strings.
        let list = format!(
            "{SELECT_QUOTE} WHERE (created_at, id) > (:after_key, :after_id)
                AND (:client IS NULL OR client_id = :client)
                AND (:status IS NULL OR status = :status)
                ORDER BY created_at, id LIMIT :limit"
        );
        self.select(
            &list,
            named_params! {
                ":after_key": after.map_or("", |after| after.key.as_str()),
                ":after_id": after.map(|after| after.id.to_string()).unwrap_or_default(),
                ":client": query.client.map(|client| client.0.to_string()),
                ":status": query.status.map(CodeSet::code),
                ":limit": limit,
            },
            read_quote,
        )
    }

    fn insert_quote(&mut self, quote: &StoredQuote) -> Result<()> {
        self.write_quote(INSERT_QUOTE, quote)?;
        Ok(())
    }

    fn update_quote(&mut self, quote: &StoredQuote) -> Result<()> {
        match self.write_quote(UPDATE_QUOTE, quote)? {
            0 => Err(BackendError::NotFound),
            _ => Ok(()),
        }
    }

    fn items(&mut self, quote: QuoteId) -> Result<Vec<StoredQuoteItem>> {
        self.select(SELECT_ITEMS, params![quote.0.to_string()], read_item)
    }

    fn replace_items(&mut self, quote: QuoteId, items: &[StoredQuoteItem]) -> Result<()> {
        if self
            .quote(quote)?
            .is_some_and(|row| row.conversion.is_some())
        {
            return Err(BackendError::Rule(RuleViolation::QuoteNotEditable));
        }
        self.atomically(|database| {
            database
                .execute(
                    "DELETE FROM quote_item WHERE quote_id=?1",
                    params![quote.0.to_string()],
                )
                .map_err(sql)?;
            let mut insert = database.prepare(INSERT_ITEM).map_err(sql)?;
            for item in items {
                insert_item(&mut insert, quote, item)?;
            }
            Ok(())
        })
    }

    /// Leaves the revision to [`QuoteTx::update_quote`].
    fn mark_converted(&mut self, quote: QuoteId, conversion: &StoredConversion) -> Result<bool> {
        let changed = self
            .connection()
            .execute(
                "UPDATE quote SET converted_at=?2, conversion_target=?3, project_id=?4
                    WHERE id=?1 AND converted_at IS NULL",
                params![
                    quote.0.to_string(),
                    conversion.converted_at.to_rfc3339(),
                    conversion.target,
                    conversion.project.map(|project| project.0.to_string()),
                ],
            )
            .map_err(sql)?;
        Ok(changed == 1)
    }

    /// In the position order of the items they were made from.
    fn converted_jobs(&mut self, quote: QuoteId) -> Result<Vec<JobId>> {
        self.select(
            "SELECT job.id FROM quote_item
                JOIN job ON job.origin_quote_item_id = quote_item.id
                WHERE quote_item.quote_id=?1 ORDER BY quote_item.position, quote_item.id",
            params![quote.0.to_string()],
            |row| required_id(row, 0).map(JobId),
        )
    }
}

impl SqliteBusinessTx<'_> {
    /// Every row of `query`, each read by `read`.
    fn select<T>(
        &self,
        query: &str,
        parameters: impl Params,
        read: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.connection().prepare(query).map_err(sql)?;
        let mut rows = statement.query(parameters).map_err(sql)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            found.push(read(row)?);
        }
        Ok(found)
    }

    /// Runs `statement`, which binds the columns of a quote, and counts the rows.
    fn write_quote(&self, statement: &str, quote: &StoredQuote) -> Result<usize> {
        let conversion = quote.conversion.as_ref();
        self.connection()
            .execute(
                statement,
                params![
                    quote.id.0.to_string(),
                    quote.code.as_str(),
                    quote.client.0.to_string(),
                    quote.contact.map(|contact| contact.0.to_string()),
                    quote.title,
                    quote.currency,
                    quote.status,
                    quote.requested_on.map(|date| date.to_string()),
                    quote.answered_on.map(|date| date.to_string()),
                    quote.notes,
                    quote.total_minor,
                    conversion.map(|done| done.converted_at.to_rfc3339()),
                    conversion.map(|done| done.target.as_str()),
                    conversion.and_then(|done| done.project.map(|project| project.0.to_string())),
                    quote.cloned_from.map(|origin| origin.0.to_string()),
                    quote.created_at.to_rfc3339(),
                    quote.revision,
                ],
            )
            .map_err(sql)
    }
}

fn insert_item(
    insert: &mut rusqlite::Statement<'_>,
    quote: QuoteId,
    item: &StoredQuoteItem,
) -> Result<()> {
    let pricing = &item.pricing;
    let unit = pricing.unit.as_ref();
    let conversion = pricing.conversion.as_ref();
    let source = conversion.map(|conversion| &conversion.source_unit);
    insert
        .execute(params![
            item.id.0.to_string(),
            quote.0.to_string(),
            item.position,
            item.name,
            item.service_group.map(|group| group.0.to_string()),
            item.service.map(|service| service.0.to_string()),
            item.notes,
            pricing.mode,
            pricing.rate,
            pricing.quantity,
            unit.map(|unit| unit.id.0.to_string()),
            unit.map(|unit| unit.kind.as_str()),
            unit.map(|unit| unit.name.as_str()),
            conversion.map(|conversion| conversion.source_quantity.as_str()),
            source.map(|unit| unit.id.0.to_string()),
            source.map(|unit| unit.kind.as_str()),
            source.map(|unit| unit.name.as_str()),
            conversion.map(|conversion| conversion.ratio.as_str()),
            pricing.price_source,
            pricing.price.map(|price| price.0.to_string()),
            pricing.minimum_fee_minor,
            pricing.amount_minor,
        ])
        .map_err(sql)?;
    Ok(())
}

/// A row of [`SELECT_QUOTE`].
fn read_quote(row: &Row<'_>) -> Result<StoredQuote> {
    let code: String = column(row, 1)?;
    Ok(StoredQuote {
        id: QuoteId(required_id(row, 0)?),
        code: HumanCode::parse(&code).map_err(|_| BackendError::DatasetDamaged)?,
        client: ClientId(required_id(row, 2)?),
        contact: optional_id(row, 3)?.map(ContactId),
        title: column(row, 4)?,
        currency: column(row, 5)?,
        status: column(row, 6)?,
        requested_on: optional(row, 7, CivilDate::parse)?,
        answered_on: optional(row, 8, CivilDate::parse)?,
        notes: column(row, 9)?,
        total_minor: column(row, 10)?,
        conversion: read_conversion(row)?,
        cloned_from: optional_id(row, 14)?.map(QuoteId),
        created_at: stored(&column::<String>(row, 15)?, UtcTimestamp::parse_rfc3339)?,
        revision: column(row, 16)?,
    })
}

fn read_conversion(row: &Row<'_>) -> Result<Option<StoredConversion>> {
    let Some(converted_at) = optional(row, 11, UtcTimestamp::parse_rfc3339)? else {
        return Ok(None);
    };
    Ok(Some(StoredConversion {
        converted_at,
        target: column::<Option<String>>(row, 12)?.ok_or(BackendError::DatasetDamaged)?,
        project: optional_id(row, 13)?.map(ProjectId),
    }))
}

/// A row of [`SELECT_ITEMS`].
fn read_item(row: &Row<'_>) -> Result<StoredQuoteItem> {
    Ok(StoredQuoteItem {
        id: QuoteItemId(required_id(row, 0)?),
        position: column(row, 1)?,
        name: column(row, 2)?,
        service_group: optional_id(row, 3)?.map(ServiceGroupId),
        service: optional_id(row, 4)?.map(ServiceId),
        notes: column(row, 5)?,
        pricing: StoredPricing {
            mode: column(row, 6)?,
            rate: column(row, 7)?,
            quantity: column(row, 8)?,
            unit: read_unit(row, 9)?,
            conversion: read_unit_conversion(row)?,
            price_source: column(row, 17)?,
            price: optional_id(row, 18)?.map(PriceId),
            minimum_fee_minor: column(row, 19)?,
            amount_minor: column(row, 20)?,
        },
    })
}

/// The unit snapshot in the three columns from `first`: all present or all null.
fn read_unit(row: &Row<'_>, first: usize) -> Result<Option<StoredUnitSnapshot>> {
    let id = optional_id(row, first)?.map(UnitId);
    let kind: Option<String> = column(row, first + 1)?;
    let name: Option<String> = column(row, first + 2)?;
    match (id, kind, name) {
        (Some(id), Some(kind), Some(name)) => Ok(Some(StoredUnitSnapshot { id, kind, name })),
        (None, None, None) => Ok(None),
        _ => Err(BackendError::DatasetDamaged),
    }
}

/// The source quantity, source unit and ratio: all present or all null.
fn read_unit_conversion(row: &Row<'_>) -> Result<Option<StoredConversionSnapshot>> {
    let source_quantity: Option<String> = column(row, 12)?;
    let source_unit = read_unit(row, 13)?;
    let ratio: Option<String> = column(row, 16)?;
    match (source_quantity, source_unit, ratio) {
        (Some(source_quantity), Some(source_unit), Some(ratio)) => {
            Ok(Some(StoredConversionSnapshot {
                source_quantity,
                source_unit,
                ratio,
            }))
        }
        (None, None, None) => Ok(None),
        _ => Err(BackendError::DatasetDamaged),
    }
}

fn column<T: rusqlite::types::FromSql>(row: &Row<'_>, index: usize) -> Result<T> {
    row.get(index).map_err(sql)
}

/// Text that does not parse means the dataset was not written by us.
fn stored<T, E>(text: &str, parse: impl FnOnce(&str) -> std::result::Result<T, E>) -> Result<T> {
    parse(text).map_err(|_| BackendError::DatasetDamaged)
}

fn optional<T, E>(
    row: &Row<'_>,
    index: usize,
    parse: impl FnOnce(&str) -> std::result::Result<T, E>,
) -> Result<Option<T>> {
    column::<Option<String>>(row, index)?
        .map(|text| stored(&text, parse))
        .transpose()
}

fn required_id(row: &Row<'_>, index: usize) -> Result<RecordId> {
    stored(&column::<String>(row, index)?, RecordId::parse)
}

fn optional_id(row: &Row<'_>, index: usize) -> Result<Option<RecordId>> {
    optional(row, index, RecordId::parse)
}

#[cfg(test)]
mod tests {
    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, CodeSeries, QuoteTx, StoredConversion,
        StoredConversionSnapshot, StoredPricing, StoredQuote, StoredQuoteItem, StoredUnitSnapshot,
        query::Keyset,
    };
    use wl_backend_api::{
        BackendError, ClientId, JobId, ProjectId, QuoteId, QuoteItemId, QuoteQuery, Result,
        RuleViolation, UnitId,
    };
    use wl_domain::{CivilDate, QuoteStatus, UtcTimestamp};

    use crate::{
        SqliteBusinessStore, SqliteBusinessTx,
        repo::testing::{id, now, store},
    };

    const CLIENT: u8 = 2;
    const OTHER_CLIENT: u8 = 3;

    fn seed_client(tx: &mut SqliteBusinessTx<'_>, byte: u8) -> Result<()> {
        let code = tx.allocate_code(CodeSeries::Client, now(), AuditActor::Gui)?;
        tx.connection()
            .execute(
                "INSERT INTO client(id, code, display_name, default_currency, created_at)
                    VALUES (?1, ?2, 'Synthetic client', 'EUR', ?3)",
                [id(byte).to_string(), code.to_string(), now().to_rfc3339()],
            )
            .map_err(crate::error::sql)?;
        Ok(())
    }

    fn seeded() -> (tempfile::TempDir, SqliteBusinessStore) {
        let (root, store) = store();
        store
            .write(|tx| {
                seed_client(tx, CLIENT)?;
                seed_client(tx, OTHER_CLIENT)
            })
            .unwrap();
        (root, store)
    }

    fn quote(tx: &mut SqliteBusinessTx<'_>, byte: u8) -> Result<StoredQuote> {
        let code = tx.allocate_code(CodeSeries::Quote, now(), AuditActor::Gui)?;
        Ok(StoredQuote {
            id: QuoteId(id(byte)),
            code,
            client: ClientId(id(CLIENT)),
            contact: None,
            title: "Synthetic quote".into(),
            currency: "EUR".into(),
            status: "received".into(),
            requested_on: Some(CivilDate::parse("2026-12-01").unwrap()),
            answered_on: None,
            notes: Some("note".into()),
            total_minor: 1234,
            conversion: None,
            cloned_from: None,
            created_at: now(),
            revision: 0,
        })
    }

    fn inserted(store: &SqliteBusinessStore, byte: u8) -> StoredQuote {
        store
            .write(|tx| {
                let stored = quote(tx, byte)?;
                tx.insert_quote(&stored)?;
                Ok(stored)
            })
            .unwrap()
    }

    fn unit(byte: u8) -> StoredUnitSnapshot {
        StoredUnitSnapshot {
            id: UnitId(id(byte)),
            kind: "kind-from-the-future".into(),
            name: "Synthetic unit".into(),
        }
    }

    fn seed_unit(tx: &mut SqliteBusinessTx<'_>, byte: u8) -> Result<()> {
        tx.connection()
            .execute(
                "INSERT INTO unit(id, kind, name, created_at) VALUES (?1, 'word', ?2, ?3)",
                [
                    id(byte).to_string(),
                    format!("unit {byte}"),
                    now().to_rfc3339(),
                ],
            )
            .map_err(crate::error::sql)?;
        Ok(())
    }

    fn flat_item(byte: u8, position: u16) -> StoredQuoteItem {
        StoredQuoteItem {
            id: QuoteItemId(id(byte)),
            position,
            name: format!("item {position}"),
            service_group: None,
            service: None,
            notes: None,
            pricing: StoredPricing {
                mode: "flat".into(),
                rate: None,
                quantity: "1".into(),
                unit: None,
                conversion: None,
                price_source: "manual".into(),
                price: None,
                minimum_fee_minor: None,
                amount_minor: 500,
            },
        }
    }

    fn converted_item(byte: u8, position: u16) -> StoredQuoteItem {
        StoredQuoteItem {
            notes: Some("item note".into()),
            pricing: StoredPricing {
                mode: "mode-from-the-future".into(),
                rate: Some("0.1050".into()),
                quantity: "1500.50".into(),
                unit: Some(unit(20)),
                conversion: Some(StoredConversionSnapshot {
                    source_quantity: "6.000".into(),
                    source_unit: unit(21),
                    ratio: "250.0833".into(),
                }),
                price_source: "source-from-the-future".into(),
                price: None,
                minimum_fee_minor: Some(2500),
                amount_minor: 15_755,
            },
            ..flat_item(byte, position)
        }
    }

    fn converted() -> StoredConversion {
        StoredConversion {
            converted_at: UtcTimestamp::parse_rfc3339("2026-12-13T08:30:00.000Z").unwrap(),
            target: "independent".into(),
            project: None,
        }
    }

    fn items(store: &SqliteBusinessStore, quote: QuoteId) -> Vec<StoredQuoteItem> {
        store.read(|tx| tx.items(quote)).unwrap()
    }

    #[test]
    fn a_quote_and_its_items_round_trip_in_position_order() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);
        let (first, second) = (converted_item(30, 1), flat_item(31, 2));

        store
            .write(|tx| {
                seed_unit(tx, 20)?;
                seed_unit(tx, 21)?;
                tx.replace_items(stored.id, &[second.clone(), first.clone()])
            })
            .unwrap();

        let found = store.read(|tx| tx.quote(stored.id)).unwrap();
        assert_eq!(found, Some(stored.clone()));
        assert_eq!(items(&store, stored.id), [first, second]);
        assert_eq!(store.read(|tx| tx.quote(QuoteId(id(99)))).unwrap(), None);
    }

    #[test]
    fn item_pricing_columns_are_stored_byte_for_byte() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);
        store
            .write(|tx| {
                seed_unit(tx, 20)?;
                seed_unit(tx, 21)?;
                tx.replace_items(stored.id, &[converted_item(30, 1)])
            })
            .unwrap();

        let columns: String = store
            .read(|tx| {
                tx.connection()
                    .query_row(
                        "SELECT concat_ws('|', pricing_mode, rate, quantity, unit_kind, unit_name,
                            source_quantity, source_unit_kind, conversion_ratio, price_source,
                            minimum_fee_minor, amount_minor) FROM quote_item",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(crate::error::sql)
            })
            .unwrap();

        assert_eq!(
            columns,
            "mode-from-the-future|0.1050|1500.50|kind-from-the-future|Synthetic unit|6.000|\
             kind-from-the-future|250.0833|source-from-the-future|2500|15755"
        );
    }

    #[test]
    fn replacing_items_drops_the_ones_left_out() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);
        store
            .write(|tx| tx.replace_items(stored.id, &[flat_item(30, 1), flat_item(31, 2)]))
            .unwrap();

        store
            .write(|tx| tx.replace_items(stored.id, &[flat_item(31, 1)]))
            .unwrap();

        assert_eq!(items(&store, stored.id), [flat_item(31, 1)]);
    }

    #[test]
    fn a_refused_replacement_keeps_the_previous_items() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);
        store
            .write(|tx| tx.replace_items(stored.id, &[flat_item(30, 1)]))
            .unwrap();

        store
            .write(|tx| {
                let duplicated = [flat_item(31, 1), flat_item(31, 2)];
                assert!(tx.replace_items(stored.id, &duplicated).is_err());
                Ok(())
            })
            .unwrap();

        assert_eq!(items(&store, stored.id), [flat_item(30, 1)]);
    }

    #[test]
    fn mark_converted_answers_true_once_and_keeps_the_first_conversion() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);
        let again = StoredConversion {
            target: "project".into(),
            ..converted()
        };

        let answers = store
            .write(|tx| {
                Ok((
                    tx.mark_converted(stored.id, &converted())?,
                    tx.mark_converted(stored.id, &again)?,
                ))
            })
            .unwrap();

        assert_eq!(answers, (true, false));
        let found = store.read(|tx| tx.quote(stored.id)).unwrap().unwrap();
        assert_eq!(found.conversion, Some(converted()));
    }

    #[test]
    fn replace_items_is_refused_after_conversion() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);
        store
            .write(|tx| {
                tx.replace_items(stored.id, &[flat_item(30, 1)])?;
                tx.mark_converted(stored.id, &converted())
            })
            .unwrap();

        let refused = store.write(|tx| tx.replace_items(stored.id, &[]));

        assert_eq!(
            refused,
            Err(BackendError::Rule(RuleViolation::QuoteNotEditable))
        );
        assert_eq!(items(&store, stored.id), [flat_item(30, 1)]);
    }

    #[test]
    fn update_quote_writes_the_whole_row() {
        let (_root, store) = seeded();
        let original = inserted(&store, 11);
        let stored = inserted(&store, 10);

        let changed = store
            .write(|tx| {
                tx.connection()
                    .execute(
                        "INSERT INTO contact(id, client_id, name, created_at)
                            VALUES (?1, ?2, 'Synthetic contact', ?3)",
                        [
                            id(40).to_string(),
                            id(CLIENT).to_string(),
                            now().to_rfc3339(),
                        ],
                    )
                    .map_err(crate::error::sql)?;
                let code = tx.allocate_code(CodeSeries::Project, now(), AuditActor::Gui)?;
                tx.connection()
                    .execute(
                        "INSERT INTO project(id, code, client_id, name, status, created_at)
                            VALUES (?1, ?2, ?3, 'Synthetic project', 'open', ?4)",
                        [
                            id(50).to_string(),
                            code.to_string(),
                            id(CLIENT).to_string(),
                            now().to_rfc3339(),
                        ],
                    )
                    .map_err(crate::error::sql)?;
                let changed = StoredQuote {
                    contact: Some(wl_backend_api::ContactId(id(40))),
                    title: "Renamed".into(),
                    status: "status-from-the-future".into(),
                    requested_on: None,
                    answered_on: Some(CivilDate::parse("2026-12-05").unwrap()),
                    notes: None,
                    total_minor: 99,
                    conversion: Some(StoredConversion {
                        target: "project".into(),
                        project: Some(ProjectId(id(50))),
                        ..converted()
                    }),
                    cloned_from: Some(original.id),
                    revision: 1,
                    ..stored.clone()
                };
                tx.update_quote(&changed)?;
                Ok(changed)
            })
            .unwrap();

        let found = store.read(|tx| tx.quote(stored.id)).unwrap();
        assert_eq!(found, Some(changed));
        let untouched = store.read(|tx| tx.quote(original.id)).unwrap();
        assert_eq!(untouched, Some(original));
    }

    #[test]
    fn updating_a_missing_quote_is_not_found() {
        let (_root, store) = seeded();

        let missing = store.write(|tx| {
            let absent = quote(tx, 10)?;
            tx.update_quote(&absent)
        });

        assert_eq!(missing, Err(BackendError::NotFound));
    }

    #[test]
    fn quotes_are_listed_by_creation_then_id_after_the_keyset_and_filtered() {
        let (_root, store) = seeded();
        let earlier = UtcTimestamp::parse_rfc3339("2026-12-11T10:00:00.000Z").unwrap();
        let (third, second, first) = store
            .write(|tx| {
                let third = StoredQuote {
                    client: ClientId(id(OTHER_CLIENT)),
                    ..quote(tx, 12)?
                };
                let second = StoredQuote {
                    status: "accepted".into(),
                    ..quote(tx, 11)?
                };
                let first = StoredQuote {
                    created_at: earlier,
                    ..quote(tx, 13)?
                };
                for stored in [&third, &second, &first] {
                    tx.insert_quote(stored)?;
                }
                Ok((third, second, first))
            })
            .unwrap();
        let list = |query: QuoteQuery, after: Option<&Keyset>, limit| {
            store
                .read(|tx| tx.list_quotes(&query, after, limit))
                .unwrap()
        };

        let page = list(QuoteQuery::default(), None, 2);
        assert_eq!(page, [first.clone(), second.clone()]);
        let after = Keyset {
            key: second.created_at.to_rfc3339(),
            id: second.id.0,
        };
        let rest = list(QuoteQuery::default(), Some(&after), 2);
        assert_eq!(rest, std::slice::from_ref(&third));

        let of_client = QuoteQuery {
            client: Some(ClientId(id(OTHER_CLIENT))),
            status: None,
        };
        assert_eq!(list(of_client, None, 10), [third]);
        let accepted = QuoteQuery {
            client: None,
            status: Some(QuoteStatus::Accepted),
        };
        assert_eq!(list(accepted, None, 10), [second]);
    }

    #[test]
    fn converted_jobs_follow_the_item_positions() {
        let (_root, store) = seeded();
        let stored = inserted(&store, 10);

        let jobs = store
            .write(|tx| {
                tx.replace_items(stored.id, &[flat_item(30, 1), flat_item(31, 2)])?;
                for (job, item) in [(60, 31), (61, 30)] {
                    let code = tx.allocate_code(CodeSeries::Job, now(), AuditActor::Gui)?;
                    tx.connection()
                        .execute(
                            "INSERT INTO job(id, code, client_id, title, status, currency,
                                quantity, unit_price_minor, amount_minor, created_at,
                                origin_quote_id, origin_quote_item_id)
                                VALUES (?1, ?2, ?3, 'job', 'open', 'EUR', '1', 0, 0, ?4, ?5, ?6)",
                            [
                                id(job).to_string(),
                                code.to_string(),
                                id(CLIENT).to_string(),
                                now().to_rfc3339(),
                                stored.id.0.to_string(),
                                id(item).to_string(),
                            ],
                        )
                        .map_err(crate::error::sql)?;
                }
                tx.converted_jobs(stored.id)
            })
            .unwrap();

        assert_eq!(jobs, [JobId(id(61)), JobId(id(60))]);
    }
}
