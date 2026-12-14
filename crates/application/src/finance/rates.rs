//! The exchange rate catalogue and rate snapshots.
//!
//! A rate is base-currency units per one unit of the other currency. A posted
//! record keeps its own snapshot, so the catalogue never changes it.

use wl_backend_api::{
    BackendError, Consequence, ConsequenceCode, ExchangeRateId, ExchangeRateView, Execution,
    FieldId, FieldReason, Fields, FinancialPreview, IdempotencyKey, NewExchangeRate, OperationId,
    Outcome, Page, PageRequest, PlannedRecord, RateDirection, RateInput, RateKey, RatePreview,
    RateQuery, RateSource, RecordKind, Result, RuleViolation,
};
use wl_domain::finance::RateSnapshot;
use wl_domain::{CodeSet, Currency, DomainError, ExactDecimal, Rate, RecordId, UtcTimestamp};

use crate::revision::expose;
use crate::runner::{Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, BusinessStore, BusinessTx, Fingerprinter, ProfileLock, RateTx, SettingsTx,
    StoredRate, StoredRateSnapshot,
};

use super::invoices::consequence;
use super::views::{
    Changed, base_currency, check_notes, created_position, filtered_page, invalid, subject,
};

pub fn list<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &RateQuery,
    page: &PageRequest,
) -> Result<Page<ExchangeRateView>> {
    let op = OperationId::FxRateList;
    run.read(op, |tx, _| {
        filtered_page(
            tx,
            op,
            page,
            |tx, after, limit| tx.list_rates(query, after, limit),
            |rate| created_position(rate.created_at, rate.id.0),
            |tx, rate| view(tx, &rate).map(Some),
        )
    })
}

/// The latest active rate not after the date asked about. It only suggests.
pub fn suggest<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    key: &RateKey,
) -> Result<Option<ExchangeRateView>> {
    run.read(OperationId::FxRateSuggest, |tx, _| {
        let base = base_currency(tx)?;
        tx.latest_rate(&key.currency, base.code().as_str(), key.on)?
            .map(|rate| view(tx, &rate))
            .transpose()
    })
}

pub fn add<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewExchangeRate,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<ExchangeRateView>> {
    let outcome = run.sensitive_keyed(
        OperationId::FxRateAdd,
        &request.fields(),
        key,
        execution,
        request,
        |tx, ctx| {
            let rate = checked(tx, ctx, request, None)?;
            plan(tx, &rate, None)
        },
        |tx, ctx| {
            let rate = checked(tx, ctx, request, None)?;
            store(tx, ctx, rate)
        },
        |tx, ids| {
            let id = *ids.first().ok_or(BackendError::DatasetDamaged)?;
            let rate = stored(tx, ExchangeRateId(id))?;
            Ok(changed(view(tx, &rate)?))
        },
    )?;
    Ok(applied(outcome))
}

/// Replaces a rate with a new one; the old row stays as it was.
pub fn supersede<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ExchangeRateId,
    rev: i64,
    request: &NewExchangeRate,
    execution: Execution,
) -> Result<Outcome<ExchangeRateView>> {
    let outcome = run.sensitive(
        OperationId::FxRateSupersede,
        &request.fields(),
        execution,
        &(id, rev, request),
        |tx, ctx| {
            let old = replaceable(tx, id, rev)?;
            let rate = checked(tx, ctx, request, Some(&old))?;
            plan(tx, &rate, Some(&old))
        },
        |tx, ctx| {
            let old = replaceable(tx, id, rev)?;
            let rate = checked(tx, ctx, request, Some(&old))?;
            // The old row leaves first: one active rate per currency and date.
            if !tx.mark_superseded(old.id, rate.id, ctx.now)? {
                return Err(BackendError::Conflict);
            }
            let mut done = store(tx, ctx, rate)?;
            done.affected = vec![subject(RecordKind::ExchangeRate, old.id.0)];
            Ok(done)
        },
    )?;
    Ok(applied(outcome))
}

fn applied(outcome: Outcome<Changed<ExchangeRateView>>) -> Outcome<ExchangeRateView> {
    match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(changed.view),
    }
}

fn changed(view: ExchangeRateView) -> Changed<ExchangeRateView> {
    let id = view.id.0;
    Changed::new(view, RecordKind::ExchangeRate, id)
}

fn stored(tx: &mut impl RateTx, id: ExchangeRateId) -> Result<StoredRate> {
    tx.rate(id)?.ok_or(BackendError::NotFound)
}

/// The rate named by a supersede, still active and at the revision read.
fn replaceable(
    tx: &mut (impl BusinessTx + RateTx),
    id: ExchangeRateId,
    rev: i64,
) -> Result<StoredRate> {
    let rate = stored(tx, id)?;
    if expose(tx.epoch()?, rate.revision)? != rev || rate.superseded_at.is_some() {
        return Err(BackendError::Conflict);
    }
    Ok(rate)
}

/// The row a request would add, replacing `old` if there is one.
fn checked(
    tx: &mut (impl SettingsTx + RateTx),
    ctx: &Ctx,
    request: &NewExchangeRate,
    old: Option<&StoredRate>,
) -> Result<StoredRate> {
    let base = base_currency(tx)?;
    let currency = known_currency(&request.currency)?;
    if currency == base {
        return Err(BackendError::Rule(RuleViolation::RateNotAllowed));
    }
    if old.is_some_and(|old| old.currency != request.currency) {
        return Err(invalid(FieldId::RateCurrency, FieldReason::Malformed));
    }
    let rate = parsed_rate(FieldId::RateValue, &request.rate)?;
    check_notes(FieldId::RateNote, request.note.as_deref())?;
    let same_day = tx
        .latest_rate(&request.currency, base.code().as_str(), request.rate_on)?
        .filter(|other| other.rate_on == request.rate_on);
    if same_day.is_some_and(|other| old.is_none_or(|old| old.id != other.id)) {
        return Err(invalid(FieldId::RateOn, FieldReason::Duplicate));
    }
    Ok(StoredRate {
        id: ExchangeRateId(ctx.ids.next_id()),
        currency: currency.code().as_str().to_owned(),
        base_currency: base.code().as_str().to_owned(),
        rate: rate.to_canonical_string(),
        rate_on: request.rate_on,
        note: request.note.clone(),
        supersedes: old.map(|old| old.id),
        superseded_at: None,
        created_at: ctx.now,
        revision: 0,
    })
}

fn plan(tx: &mut impl BusinessTx, rate: &StoredRate, old: Option<&StoredRate>) -> Result<PlanBody> {
    let mut affected = Vec::new();
    let mut consequences: Vec<Consequence> = Vec::new();
    let superseded = old.map(|old| view(tx, old)).transpose()?;
    if let Some(old) = &superseded {
        affected.push(PlannedRecord {
            kind: RecordKind::ExchangeRate,
            id: old.id.0,
            code: None,
            revision: old.revision,
        });
        consequences.push(consequence(ConsequenceCode::RateSuperseded, 1)?);
    }
    let preview = RatePreview {
        rate: ExchangeRateView {
            id: ExchangeRateId(RecordId::from_bytes([0; 16])),
            ..view(tx, rate)?
        },
        superseded,
    };
    Ok(PlanBody {
        affected,
        consequences,
        financial: Some(FinancialPreview::Rate(preview)),
        provisional: Vec::new(),
    })
}

fn store(
    tx: &mut (impl BusinessTx + RateTx),
    ctx: &Ctx,
    rate: StoredRate,
) -> Result<Changed<ExchangeRateView>> {
    ctx.audit_operation(tx, subject(RecordKind::ExchangeRate, rate.id.0))?;
    tx.insert_rate(&rate)?;
    Ok(changed(view(tx, &rate)?))
}

fn view(tx: &mut impl BusinessTx, rate: &StoredRate) -> Result<ExchangeRateView> {
    Ok(ExchangeRateView {
        id: rate.id,
        currency: rate.currency.clone(),
        base_currency: rate.base_currency.clone(),
        rate: rate.rate.clone(),
        rate_on: rate.rate_on,
        note: rate.note.clone(),
        superseded: rate.supersedes,
        revision: expose(tx.epoch()?, rate.revision)?,
    })
}

// Snapshots.

/// A currency a request names.
pub(crate) fn known_currency(code: &str) -> Result<Currency> {
    Ok(wl_domain::CurrencyTable::builtin().get(code)?)
}

pub(crate) fn refused_number(field: FieldId, error: DomainError) -> BackendError {
    match error {
        DomainError::ExcessScale => invalid(field, FieldReason::ExcessScale),
        DomainError::NonPositiveRate => invalid(field, FieldReason::NotPositive),
        DomainError::Overflow => BackendError::ArithmeticOverflow,
        _ => invalid(field, FieldReason::Malformed),
    }
}

pub(crate) fn parsed_rate(field: FieldId, text: &str) -> Result<Rate> {
    ExactDecimal::normalize(text)
        .and_then(|canonical| Rate::parse(&canonical))
        .map_err(|error| refused_number(field, error))
}

/// The rate entered for an amount in `currency`, checked against the catalogue
/// row it names. The base currency takes none.
pub(crate) fn entered(
    tx: &mut impl RateTx,
    field: FieldId,
    currency: Currency,
    base: Currency,
    input: Option<&RateInput>,
) -> Result<Option<(RateSnapshot, Option<ExchangeRateId>)>> {
    let Some(input) = input else {
        return Ok(None);
    };
    if currency == base {
        return Err(BackendError::Rule(RuleViolation::RateNotAllowed));
    }
    let rate = parsed_rate(field, &input.rate)?;
    let source = match input.catalogue_rate {
        None => RateSource::Entered,
        Some(id) => {
            let listed = stored(tx, id)?;
            let same = listed.currency == currency.code().as_str()
                && listed.base_currency == base.code().as_str()
                && listed.rate == rate.to_canonical_string()
                && listed.rate_on == input.rate_on;
            if !same {
                return Err(invalid(field, FieldReason::Malformed));
            }
            RateSource::Catalogue
        }
    };
    let snapshot = RateSnapshot::new(currency, base, rate, input.rate_on, source)?;
    Ok(Some((snapshot, input.catalogue_rate)))
}

pub(crate) fn snapshot_row(
    id: RecordId,
    (rate, catalogue_rate): (RateSnapshot, Option<ExchangeRateId>),
    created_at: UtcTimestamp,
) -> StoredRateSnapshot {
    StoredRateSnapshot {
        id,
        currency: rate.currency().code().as_str().to_owned(),
        base_currency: rate.base().code().as_str().to_owned(),
        rate: rate.rate().to_canonical_string(),
        direction: RateDirection::BasePerUnit.code().to_owned(),
        rate_on: rate.rate_on(),
        source: rate.source().code().to_owned(),
        catalogue_rate,
        created_at,
    }
}
