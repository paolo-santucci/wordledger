//! Prices, price resolution and pricing snapshots.
//!
//! [`snapshot`] is the one place an item is priced: jobs and quote items store
//! what it returns and [`view`] shows it, without reading the price again.

use std::collections::HashSet;

use wl_backend_api::{
    Amount, BackendError, ClientId, Coded, Consequence, ConsequenceCode, CopyPrices, Execution,
    FieldError, FieldId, FieldReason, Fields, IdempotencyKey, ItemPreview, ItemPricing, NewPrice,
    OperationId, Outcome, Page, PageRequest, PlannedRecord, PriceId, PriceKey, PricePatch,
    PriceQuery, PriceResolution, PriceView, PricingView, RateChoice, RecordKind, ResolutionSource,
    Result, RuleViolation, ServiceId, UnitConversion, UnitConversionView, UnitId, UnitSnapshot,
};
use wl_domain::{
    CodeSet, Currency, CurrencyCode, CurrencyTable, DomainError, ExactDecimal, MinimumFeeScope,
    Money, PriceSource, PricingMode, Quantity, RecordId, UnitPrice, UtcTimestamp, ValueError,
    price_item,
};

use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::revision::expose;
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, Fingerprinter, PricingRef, PricingTx,
    ProfileLock, ReferenceTx, StoredConversionSnapshot, StoredPrice, StoredPriceKey, StoredPricing,
    StoredUnitSnapshot,
};

const MAX_COPY_SOURCES: usize = 500;

/// The quantity of an item that is not priced per unit.
const SINGLE: &str = "1";

pub fn list_prices<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    query: &PriceQuery,
    page: &PageRequest,
) -> Result<Page<PriceView>> {
    let op = OperationId::PriceList;
    runner.read(op, |tx, _| {
        let limit = page.limit()?;
        let after = page
            .cursor
            .as_ref()
            .map(|cursor| decode_cursor(op, cursor))
            .transpose()?;
        // One row more than the page tells whether another page follows.
        let mut found = tx.list_prices(query, after.as_ref(), limit + 1)?;
        let more = found.len() > usize::from(limit);
        found.truncate(usize::from(limit));
        let next = match found.last() {
            Some(last) if more => Some(encode_cursor(
                op,
                &Keyset {
                    key: last.created_at.to_rfc3339(),
                    id: last.id.0,
                },
            )?),
            _ => None,
        };
        let epoch = tx.epoch()?;
        let rows = found
            .into_iter()
            .map(|price| price_view(epoch, price))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn price<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    id: PriceId,
) -> Result<PriceView> {
    runner.read(OperationId::PriceGet, |tx, _| read_view(tx, id))
}

pub fn create_price<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    request: &NewPrice,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<PriceView>> {
    runner.sensitive_keyed(
        OperationId::PriceCreate,
        &request.fields(),
        key,
        execution,
        request,
        |tx, _| {
            new_price(tx, request)?;
            Ok(PlanBody {
                affected: Vec::new(),
                consequences: vec![consequence(ConsequenceCode::RecordCreated, 1)],
                financial: None,
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let unit_price = new_price(tx, request)?;
            let price = StoredPrice {
                id: PriceId(ctx.ids.next_id()),
                client: request.client,
                service: request.service,
                unit: request.unit,
                currency: request.currency.clone(),
                unit_price: unit_price.to_canonical_string(),
                copied_from: None,
                archived_at: None,
                created_at: ctx.now,
                revision: 0,
            };
            tx.insert_price(&price)?;
            price_view(tx.epoch()?, price)
        },
        |tx, ids| read_view(tx, first_price(ids)?),
    )
}

/// The key of a price is immutable, so only its unit price can change.
pub fn update_price<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    id: PriceId,
    revision: i64,
    patch: &PricePatch,
    execution: Execution,
) -> Result<Outcome<PriceView>> {
    let changed = |tx: &mut S::Tx<'_>| {
        let mut price = current(tx, id, revision)?;
        if let Some(text) = &patch.unit_price {
            let currency = CurrencyTable::builtin()
                .get(&price.currency)
                .map_err(|_| BackendError::NeedsReview)?;
            price.unit_price =
                parse_unit_price(currency, text, FieldId::PriceUnitPrice)?.to_canonical_string();
        }
        Ok::<_, BackendError>(price)
    };
    runner.sensitive(
        OperationId::PriceUpdate,
        &patch.fields(),
        execution,
        &(id, revision, patch),
        |tx, _| {
            let price = changed(tx)?;
            change_plan(tx, &price, ConsequenceCode::ValueChanged)
        },
        |tx, _| {
            let price = changed(tx)?;
            store_change(tx, price)
        },
    )
}

pub fn archive_price<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    id: PriceId,
    revision: i64,
    execution: Execution,
) -> Result<Outcome<PriceView>> {
    let archived = |tx: &mut S::Tx<'_>, at: UtcTimestamp| {
        let mut price = current(tx, id, revision)?;
        if price.archived_at.is_some() {
            return Err(rule(RuleViolation::InvalidTransition));
        }
        price.archived_at = Some(at);
        Ok(price)
    };
    runner.sensitive(
        OperationId::PriceArchive,
        &[],
        execution,
        &(id, revision),
        |tx, ctx| {
            let price = archived(tx, ctx.now)?;
            change_plan(tx, &price, ConsequenceCode::RecordArchived)
        },
        |tx, ctx| {
            let price = archived(tx, ctx.now)?;
            store_change(tx, price)
        },
    )
}

pub fn unarchive_price<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    id: PriceId,
    revision: i64,
    execution: Execution,
) -> Result<Outcome<PriceView>> {
    let restored = |tx: &mut S::Tx<'_>| {
        let mut price = current(tx, id, revision)?;
        if price.archived_at.take().is_none() {
            return Err(rule(RuleViolation::InvalidTransition));
        }
        require_usable(tx, price.client, price.service, price.unit)?;
        require_free_key(tx, &key_of(&price))?;
        Ok(price)
    };
    runner.sensitive(
        OperationId::PriceUnarchive,
        &[],
        execution,
        &(id, revision),
        |tx, _| {
            let price = restored(tx)?;
            change_plan(tx, &price, ConsequenceCode::RecordUnarchived)
        },
        |tx, _| {
            let price = restored(tx)?;
            store_change(tx, price)
        },
    )
}

/// Copies active general prices to a client as overrides: all of them, or none.
pub fn copy_prices_to_client<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    request: &CopyPrices,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<Vec<PriceView>>> {
    let outcome = runner.sensitive_keyed(
        OperationId::PriceCopyToClient,
        &request.fields(),
        key,
        execution,
        request,
        |tx, _| copy_plan(tx, request),
        |tx, ctx| {
            let copies = insert_copies(tx, ctx, request)?;
            Ok(Copied {
                client: request.client,
                prices: copies,
            })
        },
        |tx, ids| {
            let prices = ids
                .iter()
                .map(|id| read_view(tx, PriceId(*id)))
                .collect::<Result<_>>()?;
            Ok(Copied {
                client: request.client,
                prices,
            })
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(copied) => Outcome::Applied(copied.prices),
    })
}

pub fn resolve_price<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    request: &PriceKey,
) -> Result<PriceResolution> {
    runner.read(OperationId::PriceResolve, |tx, _| {
        CurrencyTable::builtin().get(&request.currency)?;
        let key = StoredPriceKey {
            client: request.client,
            service: request.service,
            unit: request.unit,
            currency: request.currency.clone(),
        };
        let found = resolve(tx, &key)?;
        let epoch = tx.epoch()?;
        Ok(PriceResolution {
            source: match &found {
                Some(price) if price.client.is_some() => ResolutionSource::Client,
                Some(_) => ResolutionSource::General,
                None => ResolutionSource::None,
            },
            price: found.map(|price| price_view(epoch, price)).transpose()?,
        })
    })
}

/// What [`snapshot`] would store for an item, without storing it.
pub fn preview_item<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    request: &ItemPreview,
) -> Result<PricingView> {
    runner.read(OperationId::PricePreviewItem, |tx, _| {
        let currency = CurrencyTable::builtin().get(&request.currency)?;
        let pricing = snapshot(
            tx,
            request.client,
            currency.code(),
            request.service,
            &request.pricing,
        )?;
        view(currency, &pricing)
    })
}

/// The active price of the client of `key`, else the general one. No unit or
/// currency is ever converted.
pub fn resolve<T: PricingTx + ?Sized>(
    tx: &mut T,
    key: &StoredPriceKey,
) -> Result<Option<StoredPrice>> {
    if key.client.is_some()
        && let Some(own) = tx.active_price(key)?
    {
        return Ok(Some(own));
    }
    tx.active_price(&StoredPriceKey {
        client: None,
        ..key.clone()
    })
}

/// Prices one item of `client` as it is now. A job or quote item stores the
/// result and calls this again only when its pricing is edited.
///
/// Validation failures name [`FieldId::JobPricing`]; a quote service renames
/// the field.
pub fn snapshot<T: PricingTx + ReferenceTx + ?Sized>(
    tx: &mut T,
    client: ClientId,
    currency: CurrencyCode,
    service: Option<ServiceId>,
    pricing: &ItemPricing,
) -> Result<StoredPricing> {
    let currency = CurrencyTable::builtin().get(currency.as_str())?;
    let party = tx.party(client)?.ok_or(BackendError::NotFound)?;
    if let Some(service) = service {
        require_service(tx, service)?;
    }
    match pricing.mode {
        PricingMode::PerUnit => {
            let mut item = per_unit(tx, client, currency, service, pricing)?;
            let applies = party.currency == currency.code().as_str()
                && party.minimum_fee_scope.as_deref() == Some(MinimumFeeScope::Job.code());
            if let Some(minimum) = party.minimum_fee
                && applies
                && item.amount_minor < minimum
            {
                item.amount_minor = minimum;
                item.minimum_fee_minor = Some(minimum);
            }
            Ok(item)
        }
        PricingMode::Flat => flat(currency, pricing),
        PricingMode::Free => free(pricing),
    }
}

/// The view of a stored snapshot in `currency`, the currency of its record.
pub fn view(currency: Currency, pricing: &StoredPricing) -> Result<PricingView> {
    let amount = |minor| Amount {
        currency: currency.code().as_str().to_owned(),
        amount: Money::from_minor(currency, minor).to_canonical_string(),
    };
    let unit_view = |unit: &StoredUnitSnapshot| UnitSnapshot {
        id: unit.id,
        kind: coded(&unit.kind),
        name: unit.name.clone(),
    };
    Ok(PricingView {
        mode: coded(&pricing.mode),
        currency: currency.code().as_str().to_owned(),
        quantity: pricing.quantity.clone(),
        unit: pricing.unit.as_ref().map(unit_view),
        conversion: pricing
            .conversion
            .as_ref()
            .map(|conversion| UnitConversionView {
                ratio: conversion.ratio.clone(),
                source_quantity: conversion.source_quantity.clone(),
                source_unit: unit_view(&conversion.source_unit),
            }),
        rate: pricing.rate.clone(),
        price_source: coded(&pricing.price_source),
        price: pricing.price,
        minimum_fee_applied: pricing.minimum_fee_minor.map(amount),
        total: amount(pricing.amount_minor),
    })
}

fn per_unit<T: PricingTx + ReferenceTx + ?Sized>(
    tx: &mut T,
    client: ClientId,
    currency: Currency,
    service: Option<ServiceId>,
    pricing: &ItemPricing,
) -> Result<StoredPricing> {
    let unit = pricing
        .unit
        .ok_or_else(|| pricing_invalid(FieldReason::Required))?;
    let unit = unit_snapshot(tx, unit)?;
    let (quantity, conversion) = match (&pricing.quantity, &pricing.conversion) {
        (Some(text), None) => (parse_quantity(text)?, None),
        (None, Some(conversion)) => converted(tx, unit.id, conversion)
            .map(|(quantity, snapshot)| (quantity, Some(snapshot)))?,
        (None, None) => return Err(pricing_invalid(FieldReason::Required)),
        (Some(_), Some(_)) => return Err(pricing_invalid(FieldReason::Malformed)),
    };
    let (rate, source, price) = match &pricing.rate {
        RateChoice::Manual(text) => {
            let rate = parse_unit_price(currency, text, FieldId::JobPricing)?;
            (rate, PriceSource::Manual, None)
        }
        RateChoice::Resolve => {
            let key = StoredPriceKey {
                client: Some(client),
                service: service.ok_or_else(|| rule(RuleViolation::NoPrice))?,
                unit: unit.id,
                currency: currency.code().as_str().to_owned(),
            };
            let found = resolve(tx, &key)?.ok_or_else(|| rule(RuleViolation::NoPrice))?;
            let source = match found.client {
                Some(_) => PriceSource::Client,
                None => PriceSource::General,
            };
            let rate = UnitPrice::parse(currency, &found.unit_price)
                .map_err(|_| BackendError::DatasetDamaged)?;
            (rate, source, Some(found.id))
        }
    };
    let total = price_item(rate, quantity).map_err(|error| match error {
        ValueError::Overflow => BackendError::ArithmeticOverflow,
        _ => pricing_invalid(reason(error)),
    })?;
    Ok(StoredPricing {
        mode: PricingMode::PerUnit.code().to_owned(),
        rate: Some(rate.to_canonical_string()),
        quantity: quantity.to_canonical_string(),
        unit: Some(unit),
        conversion,
        price_source: source.code().to_owned(),
        price,
        minimum_fee_minor: None,
        amount_minor: total.minor(),
    })
}

/// A flat item states its total; there is no price to resolve.
fn flat(currency: Currency, pricing: &ItemPricing) -> Result<StoredPricing> {
    require_no_volume(pricing)?;
    let RateChoice::Manual(text) = &pricing.rate else {
        return Err(pricing_invalid(FieldReason::Required));
    };
    let total = ExactDecimal::normalize(text)
        .and_then(|text| Money::parse(currency, &text))
        .map_err(|error| match error {
            DomainError::ExcessScale => pricing_invalid(FieldReason::ExcessScale),
            DomainError::InvalidDecimal => pricing_invalid(FieldReason::Malformed),
            other => other.into(),
        })?;
    if total.minor() < 0 {
        return Err(pricing_invalid(FieldReason::OutOfRange));
    }
    Ok(single(
        PricingMode::Flat,
        PriceSource::Manual,
        Some(total.to_canonical_string()),
        total.minor(),
    ))
}

fn free(pricing: &ItemPricing) -> Result<StoredPricing> {
    require_no_volume(pricing)?;
    if pricing.rate != RateChoice::Resolve {
        return Err(pricing_invalid(FieldReason::Malformed));
    }
    Ok(single(PricingMode::Free, PriceSource::None, None, 0))
}

fn require_no_volume(pricing: &ItemPricing) -> Result<()> {
    let stated =
        pricing.unit.is_some() || pricing.quantity.is_some() || pricing.conversion.is_some();
    if stated {
        return Err(pricing_invalid(FieldReason::Malformed));
    }
    Ok(())
}

fn single(
    mode: PricingMode,
    source: PriceSource,
    rate: Option<String>,
    amount_minor: i64,
) -> StoredPricing {
    StoredPricing {
        mode: mode.code().to_owned(),
        rate,
        quantity: SINGLE.to_owned(),
        unit: None,
        conversion: None,
        price_source: source.code().to_owned(),
        price: None,
        minimum_fee_minor: None,
        amount_minor,
    }
}

/// The quantity in `target` of a volume stated in the source unit of a ratio.
fn converted<T: PricingTx + ReferenceTx + ?Sized>(
    tx: &mut T,
    target: UnitId,
    conversion: &UnitConversion,
) -> Result<(Quantity, StoredConversionSnapshot)> {
    let ratio = tx
        .ratio_ref(conversion.ratio)?
        .ok_or(BackendError::NotFound)?;
    if ratio.archived {
        return Err(rule(RuleViolation::ArchivedReference));
    }
    if ratio.to != target {
        return Err(rule(RuleViolation::UnitMismatch));
    }
    let source = parse_quantity(&conversion.source_quantity)?;
    let snapshot = StoredConversionSnapshot {
        source_quantity: source.to_canonical_string(),
        source_unit: unit_snapshot(tx, ratio.from)?,
        ratio: ratio.ratio,
    };
    let quantity = multiply(source, &snapshot.ratio)?;
    Ok((quantity, snapshot))
}

/// The exact product of a volume and a stored ratio. It is never rounded: a
/// product with more decimals than a quantity holds is refused.
fn multiply(volume: Quantity, ratio: &str) -> Result<Quantity> {
    let ratio = ExactDecimal::parse(ratio).map_err(|_| BackendError::DatasetDamaged)?;
    let (left, left_scale) = mantissa(&volume.to_canonical_string())?;
    let (right, right_scale) = mantissa(&ratio.to_canonical_string())?;
    let mut product = left
        .checked_mul(right)
        .ok_or(BackendError::ArithmeticOverflow)?;
    let mut scale = left_scale + right_scale;
    while scale > 0 && product % 10 == 0 {
        product /= 10;
        scale -= 1;
    }
    let digits = format!("{:0>width$}", product.unsigned_abs(), width = scale + 1);
    let (integer, fraction) = digits.split_at(digits.len() - scale);
    let sign = if product < 0 { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    Quantity::parse(&format!("{sign}{integer}{point}{fraction}")).map_err(|error| match error {
        DomainError::ExcessScale => pricing_invalid(FieldReason::ExcessScale),
        _ => BackendError::ArithmeticOverflow,
    })
}

/// The digits and scale of a canonical decimal.
fn mantissa(text: &str) -> Result<(i128, usize)> {
    let scale = text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let digits = text.replace('.', "");
    let value = digits
        .parse()
        .map_err(|_| BackendError::ArithmeticOverflow)?;
    Ok((value, scale))
}

fn parse_quantity(text: &str) -> Result<Quantity> {
    let quantity = ExactDecimal::normalize(text)
        .and_then(|text| Quantity::parse(&text))
        .map_err(|error| match error {
            DomainError::ExcessScale => pricing_invalid(FieldReason::ExcessScale),
            _ => pricing_invalid(FieldReason::Malformed),
        })?;
    if quantity.to_canonical_string().starts_with('-') {
        return Err(pricing_invalid(FieldReason::OutOfRange));
    }
    Ok(quantity)
}

fn parse_unit_price(currency: Currency, text: &str, field: FieldId) -> Result<UnitPrice> {
    ExactDecimal::normalize(text)
        .map_err(|_| ValueError::Malformed)
        .and_then(|text| UnitPrice::parse(currency, &text))
        .map_err(|error| invalid(field, reason(error)))
}

fn reason(error: ValueError) -> FieldReason {
    match error {
        ValueError::Malformed => FieldReason::Malformed,
        ValueError::ExcessScale => FieldReason::ExcessScale,
        ValueError::OutOfRange | ValueError::Overflow => FieldReason::OutOfRange,
    }
}

fn unit_snapshot<T: ReferenceTx + ?Sized>(tx: &mut T, id: UnitId) -> Result<StoredUnitSnapshot> {
    let unit = tx.unit_ref(id)?.ok_or(BackendError::NotFound)?;
    if unit.archived {
        return Err(rule(RuleViolation::ArchivedReference));
    }
    Ok(StoredUnitSnapshot {
        id,
        kind: unit.kind,
        name: unit.name,
    })
}

fn require_service<T: ReferenceTx + ?Sized>(tx: &mut T, id: ServiceId) -> Result<()> {
    if tx.service_ref(id)?.ok_or(BackendError::NotFound)?.archived {
        return Err(rule(RuleViolation::ArchivedReference));
    }
    Ok(())
}

/// A price is only set up for records that new work may refer to.
fn require_usable<T: ReferenceTx + ?Sized>(
    tx: &mut T,
    client: Option<ClientId>,
    service: ServiceId,
    unit: UnitId,
) -> Result<()> {
    if let Some(client) = client
        && tx.party(client)?.ok_or(BackendError::NotFound)?.archived
    {
        return Err(rule(RuleViolation::ArchivedReference));
    }
    require_service(tx, service)?;
    unit_snapshot(tx, unit)?;
    Ok(())
}

fn require_free_key<T: PricingTx + ?Sized>(tx: &mut T, key: &StoredPriceKey) -> Result<()> {
    match tx.active_price(key)? {
        Some(_) => Err(rule(RuleViolation::DuplicateActivePrice)),
        None => Ok(()),
    }
}

/// The checked unit price of a price to create.
fn new_price<T: PricingTx + ReferenceTx + ?Sized>(
    tx: &mut T,
    request: &NewPrice,
) -> Result<UnitPrice> {
    // The references first: a missing one is reported before a bad value.
    require_usable(tx, request.client, request.service, request.unit)?;
    let currency = CurrencyTable::builtin().get(&request.currency)?;
    let unit_price = parse_unit_price(currency, &request.unit_price, FieldId::PriceUnitPrice)?;
    require_free_key(
        tx,
        &StoredPriceKey {
            client: request.client,
            service: request.service,
            unit: request.unit,
            currency: request.currency.clone(),
        },
    )?;
    Ok(unit_price)
}

fn key_of(price: &StoredPrice) -> StoredPriceKey {
    StoredPriceKey {
        client: price.client,
        service: price.service,
        unit: price.unit,
        currency: price.currency.clone(),
    }
}

/// The general prices a copy request names, each checked against the client.
fn copy_sources<T: PricingTx + ReferenceTx + ?Sized>(
    tx: &mut T,
    request: &CopyPrices,
) -> Result<Vec<StoredPrice>> {
    let count = request.sources.len();
    if count == 0 {
        return Err(invalid(FieldId::PriceSources, FieldReason::Required));
    }
    if count > MAX_COPY_SOURCES {
        return Err(invalid(FieldId::PriceSources, FieldReason::TooLong));
    }
    let mut keys = HashSet::new();
    let mut sources = Vec::with_capacity(count);
    for id in &request.sources {
        let source = tx.price(*id)?.ok_or(BackendError::NotFound)?;
        if source.client.is_some() {
            return Err(invalid(FieldId::PriceSources, FieldReason::Malformed));
        }
        if source.archived_at.is_some() {
            return Err(rule(RuleViolation::ArchivedReference));
        }
        require_usable(tx, Some(request.client), source.service, source.unit)?;
        let key = StoredPriceKey {
            client: Some(request.client),
            ..key_of(&source)
        };
        require_free_key(tx, &key)?;
        // Two sources of one key would make two active prices of it.
        if !keys.insert((key.service, key.unit, key.currency)) {
            return Err(rule(RuleViolation::DuplicateActivePrice));
        }
        sources.push(source);
    }
    Ok(sources)
}

fn copy_plan<T: PricingTx + ReferenceTx + BusinessTx + ?Sized>(
    tx: &mut T,
    request: &CopyPrices,
) -> Result<PlanBody> {
    let sources = copy_sources(tx, request)?;
    let epoch = tx.epoch()?;
    let count = u32::try_from(sources.len()).unwrap_or(u32::MAX);
    let affected = sources
        .iter()
        .map(|source| planned(epoch, source))
        .collect::<Result<_>>()?;
    Ok(PlanBody {
        affected,
        consequences: vec![consequence(ConsequenceCode::RecordCreated, count)],
        financial: None,
        provisional: Vec::new(),
    })
}

fn insert_copies<T: PricingTx + ReferenceTx + BusinessTx + ?Sized>(
    tx: &mut T,
    ctx: &Ctx,
    request: &CopyPrices,
) -> Result<Vec<PriceView>> {
    let sources = copy_sources(tx, request)?;
    let epoch = tx.epoch()?;
    sources
        .into_iter()
        .map(|source| {
            let copy = StoredPrice {
                id: PriceId(ctx.ids.next_id()),
                client: Some(request.client),
                copied_from: Some(source.id),
                created_at: ctx.now,
                revision: 0,
                ..source
            };
            tx.insert_price(&copy)?;
            price_view(epoch, copy)
        })
        .collect()
}

/// The price `id` as last read by a caller that states `revision`.
fn current<T: PricingTx + BusinessTx + ?Sized>(
    tx: &mut T,
    id: PriceId,
    revision: i64,
) -> Result<StoredPrice> {
    let price = tx.price(id)?.ok_or(BackendError::NotFound)?;
    if expose(tx.epoch()?, price.revision)? != revision {
        return Err(BackendError::Conflict);
    }
    Ok(price)
}

fn change_plan<T: PricingTx + BusinessTx + ?Sized>(
    tx: &mut T,
    price: &StoredPrice,
    change: ConsequenceCode,
) -> Result<PlanBody> {
    let mut consequences = vec![consequence(change, 1)];
    let open = tx.open_items_referencing(PricingRef::Price(price.id))?;
    if open > 0 {
        consequences.push(consequence(ConsequenceCode::OpenItemsReferencing, open));
    }
    Ok(PlanBody {
        affected: vec![planned(tx.epoch()?, price)?],
        consequences,
        financial: None,
        provisional: Vec::new(),
    })
}

/// Writes a changed price under its next revision.
fn store_change<T: PricingTx + BusinessTx + ?Sized>(
    tx: &mut T,
    mut price: StoredPrice,
) -> Result<PriceView> {
    price.revision = price
        .revision
        .checked_add(1)
        .ok_or(BackendError::InvalidValue)?;
    tx.update_price(&price)?;
    price_view(tx.epoch()?, price)
}

fn read_view<T: PricingTx + BusinessTx + ?Sized>(tx: &mut T, id: PriceId) -> Result<PriceView> {
    let price = tx.price(id)?.ok_or(BackendError::NotFound)?;
    price_view(tx.epoch()?, price)
}

fn price_view(epoch: u32, price: StoredPrice) -> Result<PriceView> {
    Ok(PriceView {
        id: price.id,
        client: price.client,
        service: price.service,
        unit: price.unit,
        currency: price.currency,
        unit_price: price.unit_price,
        archived_at: price.archived_at,
        revision: expose(epoch, price.revision)?,
    })
}

fn planned(epoch: u32, price: &StoredPrice) -> Result<PlannedRecord> {
    Ok(PlannedRecord {
        kind: RecordKind::Price,
        id: price.id.0,
        code: None,
        revision: expose(epoch, price.revision)?,
    })
}

/// A replayed creation names the price it made.
fn first_price(ids: &[RecordId]) -> Result<PriceId> {
    ids.first()
        .map(|id| PriceId(*id))
        .ok_or(BackendError::DatasetDamaged)
}

fn consequence(code: ConsequenceCode, count: u32) -> Consequence {
    Consequence { code, count }
}

fn coded<T: CodeSet>(code: &str) -> Coded<T> {
    let value = T::parse_code(code);
    Coded {
        needs_review: value.is_none(),
        value,
        code: code.to_owned(),
    }
}

fn rule(violation: RuleViolation) -> BackendError {
    BackendError::Rule(violation)
}

fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}

fn pricing_invalid(reason: FieldReason) -> BackendError {
    invalid(FieldId::JobPricing, reason)
}

impl Audited for PriceView {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: RecordKind::Price.code(),
            id: self.id.0,
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

/// The overrides one copy made, audited against their client.
struct Copied {
    client: ClientId,
    prices: Vec<PriceView>,
}

impl Audited for Copied {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: RecordKind::Client.code(),
            id: self.client.0,
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        self.prices.iter().map(|price| price.id.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(volume: &str, ratio: &str) -> Result<String> {
        multiply(parse_quantity(volume)?, ratio).map(|total| total.to_canonical_string())
    }

    #[test]
    fn a_converted_quantity_is_the_exact_product_or_refused() {
        assert_eq!(product("4.5", "250"), Ok("1125".into()));
        assert_eq!(product("0.02", "0.5"), Ok("0.01".into()));
        assert_eq!(product("0", "250"), Ok("0".into()));
        assert_eq!(product("1000", "0.004"), Ok("4".into()));
        assert_eq!(
            product("0.001", "0.0001"),
            Err(pricing_invalid(FieldReason::ExcessScale))
        );
        assert_eq!(
            product("99999999999999999999", "99999999999999999999"),
            Err(BackendError::ArithmeticOverflow)
        );
    }
}
