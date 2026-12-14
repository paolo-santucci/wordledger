//! The repository of [`wl_application::RateTx`]. Rates stay exact decimal
//! text: nothing here reads them as numbers.

use rusqlite::{Row, named_params, params};
use wl_application::{StoredRate, StoredRateSnapshot, query::Keyset};
use wl_backend_api::{ExchangeRateId, RateQuery, RecordId, Result};
use wl_domain::{CivilDate, UtcTimestamp};

use super::invoices::{
    after_values, execute, first, get, optional, optional_id, parsed, record_id, select, timestamp,
};
use crate::SqliteBusinessTx;

const RATE: &str = "SELECT id, currency, base_currency, rate, rate_on, note, supersedes_id,
    superseded_at, created_at, revision FROM fin_exchange_rate";

pub(super) fn insert_snapshot(
    tx: &mut SqliteBusinessTx<'_>,
    snapshot: &StoredRateSnapshot,
) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_rate_snapshot(id, currency, base_currency, rate, direction, rate_on,
            source, catalogue_rate_id, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            snapshot.id.to_string(),
            snapshot.currency,
            snapshot.base_currency,
            snapshot.rate,
            snapshot.direction,
            snapshot.rate_on.to_string(),
            snapshot.source,
            snapshot.catalogue_rate.map(|rate| rate.0.to_string()),
            snapshot.created_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub(super) fn snapshot(
    tx: &mut SqliteBusinessTx<'_>,
    id: RecordId,
) -> Result<Option<StoredRateSnapshot>> {
    first(
        tx.connection(),
        "SELECT id, currency, base_currency, rate, direction, rate_on, source,
            catalogue_rate_id, created_at FROM fin_rate_snapshot WHERE id = ?1",
        params![id.to_string()],
        |row| {
            Ok(StoredRateSnapshot {
                id: record_id(row, "id")?,
                currency: get(row, "currency")?,
                base_currency: get(row, "base_currency")?,
                rate: get(row, "rate")?,
                direction: get(row, "direction")?,
                rate_on: parsed(row, "rate_on", CivilDate::parse)?,
                source: get(row, "source")?,
                catalogue_rate: optional_id(row, "catalogue_rate_id")?.map(ExchangeRateId),
                created_at: timestamp(row, "created_at")?,
            })
        },
    )
}

pub(super) fn rate(
    tx: &mut SqliteBusinessTx<'_>,
    id: ExchangeRateId,
) -> Result<Option<StoredRate>> {
    let query = format!("{RATE} WHERE id = ?1");
    let key = params![id.0.to_string()];
    first(tx.connection(), &query, key, rate_row)
}

/// Superseded rates included, ordered by creation then id; the keyset key is
/// the creation timestamp.
pub(super) fn list_rates(
    tx: &mut SqliteBusinessTx<'_>,
    filter: &RateQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredRate>> {
    let query = format!(
        "{RATE} WHERE (created_at, id) > (:after_key, :after_id)
            AND (:currency IS NULL OR currency = :currency)
            ORDER BY created_at, id LIMIT :limit"
    );
    let (after_key, after_id) = after_values(after);
    select(
        tx.connection(),
        &query,
        named_params! {
            ":after_key": after_key,
            ":after_id": after_id,
            ":currency": filter.currency,
            ":limit": limit,
        },
        rate_row,
    )
}

pub(super) fn latest_rate(
    tx: &mut SqliteBusinessTx<'_>,
    currency: &str,
    base_currency: &str,
    on_or_before: CivilDate,
) -> Result<Option<StoredRate>> {
    // Dates are stored as YYYY-MM-DD, so text order is date order.
    let query = format!(
        "{RATE} WHERE currency = ?1 AND base_currency = ?2 AND rate_on <= ?3
            AND superseded_at IS NULL ORDER BY rate_on DESC LIMIT 1"
    );
    let key = params![currency, base_currency, on_or_before.to_string()];
    first(tx.connection(), &query, key, rate_row)
}

/// The rate this one replaces must be superseded first: only one rate of a
/// currency and date is active.
pub(super) fn insert_rate(tx: &mut SqliteBusinessTx<'_>, rate: &StoredRate) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_exchange_rate(id, currency, base_currency, rate, rate_on, note,
            supersedes_id, superseded_at, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            rate.id.0.to_string(),
            rate.currency,
            rate.base_currency,
            rate.rate,
            rate.rate_on.to_string(),
            rate.note,
            rate.supersedes.map(|old| old.0.to_string()),
            rate.superseded_at.map(UtcTimestamp::to_rfc3339),
            rate.created_at.to_rfc3339(),
            rate.revision,
        ],
    )?;
    Ok(())
}

/// The link between the two rates is the `supersedes_id` of the new one, so the
/// replacement is not written on the old row.
pub(super) fn mark_superseded(
    tx: &mut SqliteBusinessTx<'_>,
    id: ExchangeRateId,
    _by: ExchangeRateId,
    at: UtcTimestamp,
) -> Result<bool> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_exchange_rate SET superseded_at = ?2, revision = revision + 1
            WHERE id = ?1 AND superseded_at IS NULL",
        params![id.0.to_string(), at.to_rfc3339()],
    )?;
    Ok(changed == 1)
}

fn rate_row(row: &Row<'_>) -> Result<StoredRate> {
    Ok(StoredRate {
        id: ExchangeRateId(record_id(row, "id")?),
        currency: get(row, "currency")?,
        base_currency: get(row, "base_currency")?,
        rate: get(row, "rate")?,
        rate_on: parsed(row, "rate_on", CivilDate::parse)?,
        note: get(row, "note")?,
        supersedes: optional_id(row, "supersedes_id")?.map(ExchangeRateId),
        superseded_at: optional(row, "superseded_at", UtcTimestamp::parse_rfc3339)?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}
