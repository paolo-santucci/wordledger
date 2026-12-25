//! Period summaries, realized FX detail and potential FX (ALG-9, ALG-10). Every
//! figure is derived from posted rows; an unknown value is unavailable, never
//! zero, and nothing is stored.

use std::collections::BTreeMap;

use wl_backend_api::{
    Amount, Availability, BackendError, CurrencyExposure, FieldId, FieldReason, Figure,
    FinancialSummaryView, OperationId, Page, PageRequest, PositionKind, RateOverride,
    RealizedCause, RealizedFxRow, RecordId, RecordKind, RecordRef, RequestProblem, Result,
    RuleViolation, SettlementId, SettlementKindView, SummaryQuery, UnavailableReason,
    ValuationPosition, ValuationQuery, ValuationRate, ValuationRateSource, ValuationTotals,
    ValuationView,
};
use wl_domain::finance::codes::{DifferenceKind, LegRole};
use wl_domain::finance::{
    self as domain, CatalogueRate, Unavailable, realized_totals, total, valuation_rate,
    value_position,
};
use wl_domain::{CivilDate, CodeSet, Currency, Money, Rate};

use crate::query::Keyset;
use crate::runner::UseCase;
use crate::{
    AccessGate, AuditSeq, BusinessStore, CashRef, DifferencePosition, FinanceReportTx,
    Fingerprinter, LedgerRef, ProfileLock, StoredDocument, StoredSettlement, StoredSettlementRow,
    WorkTx,
};

use super::rates::{known_currency, parsed_rate};
use super::settlement::{SettlementTx, account_of};
use super::views::{
    ALLOCATION_POLICY, amount, base_currency, currency, filtered_page, invalid, invoice_ref, legs,
    number_text, position_at, posted_base, record_ref, status,
};

/// The most positions one valuation returns.
const MAX_POSITIONS: usize = 500;

/// Every port a report reads.
pub(crate) trait ReportTx: SettlementTx + WorkTx + FinanceReportTx {}

impl<T: SettlementTx + WorkTx + FinanceReportTx> ReportTx for T {}

pub fn summary<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &SummaryQuery,
) -> Result<FinancialSummaryView> {
    run.read(OperationId::FinanceSummary, |tx, _| summary_of(tx, query))
}

pub fn realized_fx<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &SummaryQuery,
    page: &PageRequest,
) -> Result<Page<RealizedFxRow>> {
    let op = OperationId::FinanceRealizedFx;
    run.read(op, |tx, _| {
        period(query)?;
        let base = base_currency(tx)?;
        filtered_page(
            tx,
            op,
            page,
            |tx, after, limit| {
                let after = after.map(difference_position).transpose()?;
                tx.difference_positions(
                    DifferenceKind::RealizedFx.code(),
                    query.from,
                    query.to,
                    query.client,
                    after.as_ref(),
                    limit,
                )
            },
            keyset_of,
            |tx, at| realized_at(tx, base, &at),
        )
    })
}

/// The row at `at`; none when what a reversal changed adds up to nothing.
fn realized_at(
    tx: &mut impl ReportTx,
    base: Currency,
    at: &DifferencePosition,
) -> Result<Option<RealizedFxRow>> {
    let rows = tx.difference_rows(at)?;
    let found = differences(base, &rows, DifferenceKind::RealizedFx)?;
    let row = found.into_iter().next();
    row.map(|difference| Ok(realized_row(tx, difference)?.row))
        .transpose()
}

/// The keyset of a realized row: its whole position, since the settlement alone
/// does not tell apart two reversals registered by one operation.
fn keyset_of(at: &DifferencePosition) -> Keyset {
    let reversal = at.reversal.map(|id| id.to_string()).unwrap_or_default();
    Keyset {
        key: format!("{}|{:020}|{reversal}", at.effective_on, at.audit_seq.0),
        id: at.settlement.0,
    }
}

fn difference_position(at: &Keyset) -> Result<DifferencePosition> {
    let parsed = || {
        let mut parts = at.key.split('|');
        let effective_on = CivilDate::parse(parts.next()?).ok()?;
        let audit_seq = AuditSeq(parts.next()?.parse().ok()?);
        let reversal = match parts.next()? {
            "" => None,
            id => Some(RecordId::parse(id).ok()?),
        };
        Some(DifferencePosition {
            effective_on,
            audit_seq,
            settlement: SettlementId(at.id),
            reversal,
        })
    };
    parsed().ok_or(BackendError::InvalidRequest(RequestProblem::Cursor))
}

pub fn valuation<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &ValuationQuery,
) -> Result<ValuationView> {
    run.read(OperationId::FinanceValuation, |tx, _| {
        let mut view = valuation_of(tx, query)?;
        view.truncated = view.positions.len() > MAX_POSITIONS;
        view.positions.truncate(MAX_POSITIONS);
        Ok(view)
    })
}

fn period(query: &SummaryQuery) -> Result<()> {
    if query.to < query.from {
        return Err(invalid(FieldId::SummaryTo, FieldReason::DateOrder));
    }
    Ok(())
}

fn available(figure: std::result::Result<Money, Unavailable>) -> Availability<Amount> {
    match figure {
        Ok(money) => Availability::Available(amount(money)),
        Err(Unavailable::NetOnlyMovement) => {
            Availability::Unavailable(UnavailableReason::NetOnlyMovement)
        }
        Err(Unavailable::NoValuationRate) => {
            Availability::Unavailable(UnavailableReason::NoValuationRate)
        }
    }
}

// Valuation.

fn overrides(entered: &[RateOverride], base: Currency) -> Result<BTreeMap<String, Rate>> {
    let mut rates = BTreeMap::new();
    for entry in entered {
        let currency = known_currency(&entry.currency)?;
        if currency == base {
            return Err(BackendError::Rule(RuleViolation::RateNotAllowed));
        }
        let rate = parsed_rate(FieldId::RateValue, &entry.rate)?;
        let code = currency.code().as_str().to_owned();
        if rates.insert(code, rate).is_some() {
            return Err(invalid(FieldId::RateCurrency, FieldReason::Duplicate));
        }
    }
    Ok(rates)
}

/// The rate that values `currency` on `as_of`, and where it comes from.
fn rate_for(
    tx: &mut impl ReportTx,
    currency: Currency,
    base: Currency,
    entered: Option<Rate>,
    as_of: CivilDate,
) -> Result<Option<(Rate, ValuationRate)>> {
    let code = currency.code().as_str().to_owned();
    let listed = match entered {
        Some(_) => None,
        None => tx.latest_rate(&code, base.code().as_str(), as_of)?,
    };
    let catalogue = listed
        .as_ref()
        .map(|row| {
            Ok::<_, BackendError>(CatalogueRate {
                rate_on: row.rate_on,
                rate: Rate::parse(&row.rate)?,
            })
        })
        .transpose()?;
    let Some(found) = valuation_rate(entered, catalogue.as_slice(), as_of) else {
        return Ok(None);
    };
    let source = listed.map_or(ValuationRateSource::Override, |row| {
        ValuationRateSource::Catalogue(row.id)
    });
    let view = ValuationRate {
        rate: found.rate.to_canonical_string(),
        rate_on: found.rate_on,
        source,
    };
    Ok(Some((found.rate, view)))
}

/// What one currency of a valuation adds up to.
struct Exposure {
    receivable: Money,
    refundable: Money,
    rate: Option<ValuationRate>,
    potential: Vec<std::result::Result<Money, Unavailable>>,
}

/// The open position of a document on `as_of`, with what names it.
fn open_document(
    tx: &mut impl ReportTx,
    document: &StoredDocument,
    as_of: CivilDate,
) -> Result<Option<(RecordRef, domain::Position)>> {
    let (kind, owner, reference, posting, code, voided_on) = match document {
        StoredDocument::Invoice(row) => (
            domain::PositionKind::Receivable,
            LedgerRef::Invoice(row.id),
            invoice_ref(row),
            row.posting.as_ref(),
            &row.currency,
            row.void.as_ref().map(|void| void.voided_on),
        ),
        StoredDocument::CreditNote(row) => (
            domain::PositionKind::RefundableCredit,
            LedgerRef::CreditNote(row.id),
            RecordRef {
                code: Some(row.code.as_str().to_owned()),
                number: number_text(row.posting.as_ref()),
                ..record_ref(RecordKind::CreditNote, row.id.0)
            },
            row.posting.as_ref(),
            &row.currency,
            row.void.as_ref().map(|void| void.voided_on),
        ),
    };
    let posting = posting.ok_or(BackendError::DatasetDamaged)?;
    let totals = (
        Money::from_minor(currency(code)?, posting.total_minor),
        posted_base(posting)?,
    );
    let legs = legs(tx, owner)?;
    let dates = (posting.issue_on, voided_on);
    let position = position_at(kind, dates, totals, &legs, as_of)?;
    Ok(position.map(|position| (reference, position)))
}

/// Every open foreign position on a date, with its totals.
pub(crate) fn valuation_of(
    tx: &mut impl ReportTx,
    query: &ValuationQuery,
) -> Result<ValuationView> {
    let base = base_currency(tx)?;
    let entered = overrides(&query.overrides, base)?;
    let as_of = query.as_of;
    let mut positions = Vec::new();
    let mut figures = Vec::new();
    let mut exposures: BTreeMap<String, Exposure> = BTreeMap::new();
    for document in tx.open_documents(as_of, query.client)? {
        let Some((record, position)) = open_document(tx, &document, as_of)? else {
            continue;
        };
        let native = position.exposure.currency();
        let code = native.code().as_str().to_owned();
        let rate = rate_for(tx, native, base, entered.get(&code).copied(), as_of)?;
        let value = value_position(&position, rate.as_ref().map(|(rate, _)| *rate))?;
        let rate = rate.map(|(_, view)| view);
        figures.push(value.potential);
        let exposure = exposures.entry(code.clone()).or_insert_with(|| Exposure {
            receivable: Money::zero(native),
            refundable: Money::zero(native),
            rate: rate.clone(),
            potential: Vec::new(),
        });
        let kind = match position.kind {
            domain::PositionKind::Receivable => {
                exposure.receivable = exposure.receivable.checked_add(position.exposure)?;
                PositionKind::Receivable
            }
            domain::PositionKind::RefundableCredit => {
                exposure.refundable = exposure.refundable.checked_add(position.exposure)?;
                PositionKind::RefundableCredit
            }
        };
        exposure.potential.push(value.potential);
        positions.push(ValuationPosition {
            record,
            kind,
            currency: code,
            native_exposure: amount(position.exposure),
            historical_base: amount(position.historical_base),
            rate,
            current_base: available(value.current_base),
            potential: available(value.potential),
        });
    }
    let by_currency = exposures
        .into_iter()
        .map(|(currency, exposure)| {
            Ok(CurrencyExposure {
                currency,
                receivable: amount(exposure.receivable),
                refundable: amount(exposure.refundable),
                rate: exposure.rate,
                potential: available(total(base, exposure.potential)?.amount),
            })
        })
        .collect::<Result<_>>()?;
    let sum = total(base, figures)?;
    let count = |rows: usize| u32::try_from(rows).map_err(|_| BackendError::InvalidValue);
    Ok(ValuationView {
        totals: ValuationTotals {
            as_of,
            by_currency,
            potential: available(sum.amount),
            valued: count(sum.valued)?,
            unavailable: count(sum.unavailable)?,
            complete: sum.complete(),
        },
        positions,
        truncated: false,
    })
}

// Realized FX.

/// A difference a settlement posted, or a later change of it.
struct Difference {
    settlement: StoredSettlement,
    effective_on: CivilDate,
    audit_seq: AuditSeq,
    cause: RealizedCause,
    amount: std::result::Result<Money, Unavailable>,
}

/// The differences of `wanted` kind with their date in the period: the posted
/// ones, then the deltas a reversal or a conguaglio registered.
fn differences(
    base: Currency,
    rows: &[StoredSettlementRow],
    wanted: DifferenceKind,
) -> Result<Vec<Difference>> {
    let mut found = Vec::new();
    let mut deltas: BTreeMap<(SettlementId, wl_domain::RecordId), Difference> = BTreeMap::new();
    for row in rows {
        match row {
            StoredSettlementRow::Posting(settlement) => {
                if settlement.difference_kind != wanted.code() {
                    continue;
                }
                let amount = match settlement.difference_minor {
                    Some(minor) => Ok(Money::from_minor(base, minor)),
                    None => Err(Unavailable::NetOnlyMovement),
                };
                found.push(Difference {
                    effective_on: settlement.effective_on,
                    audit_seq: settlement.audit_seq,
                    cause: RealizedCause::Posting,
                    amount,
                    settlement: settlement.clone(),
                });
            }
            StoredSettlementRow::Reversal { .. } => {}
            StoredSettlementRow::Adjustment { adjustment, of } => {
                let Some(minor) = adjustment.difference_delta_minor else {
                    continue;
                };
                if of.difference_kind != wanted.code() {
                    continue;
                }
                // The reversal is effective on the date of its adjustments, so
                // it is among the rows of the period.
                let reversal = rows.iter().find_map(|row| match row {
                    StoredSettlementRow::Reversal { reversal, .. }
                        if reversal.id == adjustment.reversal =>
                    {
                        Some(reversal)
                    }
                    _ => None,
                });
                let reversal = reversal.ok_or(BackendError::DatasetDamaged)?;
                let delta = Money::from_minor(base, minor);
                let entry = deltas
                    .entry((of.id, reversal.id))
                    .or_insert_with(|| Difference {
                        settlement: of.clone(),
                        effective_on: adjustment.effective_on,
                        audit_seq: reversal.audit_seq,
                        cause: if reversal.settlement == of.id {
                            RealizedCause::Reversal
                        } else {
                            RealizedCause::Conguaglio
                        },
                        amount: Ok(Money::zero(base)),
                    });
                entry.amount = match entry.amount {
                    Ok(sum) => Ok(sum.checked_add(delta)?),
                    unavailable => unavailable,
                };
            }
        }
    }
    let changed = deltas
        .into_values()
        .filter(|delta| delta.amount != Ok(Money::zero(base)));
    found.extend(changed);
    Ok(found)
}

/// A realized FX row, with its place in the list and the leg it is read from.
pub(crate) struct Realized {
    pub at: Keyset,
    pub row: RealizedFxRow,
    /// The currency of the document, and of the movement when there is one:
    /// a side in the base currency has no rate to name it.
    pub document_currency: String,
    pub movement_currency: Option<String>,
    /// The registration order of the document leg.
    pub seq: i64,
}

/// Every realized FX row of the period, in date order.
pub(crate) fn realized_rows(tx: &mut impl ReportTx, query: &SummaryQuery) -> Result<Vec<Realized>> {
    period(query)?;
    let base = base_currency(tx)?;
    let rows = tx.settlement_rows_in(query.from, query.to, query.client)?;
    let mut found = Vec::new();
    for difference in differences(base, &rows, DifferenceKind::RealizedFx)? {
        found.push(realized_row(tx, difference)?);
    }
    found.sort_by(|a, b| (&a.at.key, a.at.id).cmp(&(&b.at.key, b.at.id)));
    Ok(found)
}

fn realized_row(tx: &mut impl ReportTx, difference: Difference) -> Result<Realized> {
    let settlement = difference.settlement;
    let (mut document, mut movement) = (None, None);
    for leg in &settlement.legs {
        let account = account_of(tx, leg.record)?;
        match leg.record {
            LedgerRef::Invoice(_) | LedgerRef::CreditNote(_) => {
                // The target of a reduction is the invoice, so it wins.
                if document.is_none() || leg.role == LegRole::Target.code() {
                    document = Some((account, leg.seq));
                }
            }
            LedgerRef::Payment(_) | LedgerRef::Refund(_) => movement = Some(account),
        }
    }
    let (document, seq) = document.ok_or(BackendError::DatasetDamaged)?;
    let kind = SettlementKindView::parse_code(&settlement.kind);
    let key = format!("{}|{:020}", difference.effective_on, difference.audit_seq.0);
    Ok(Realized {
        at: Keyset {
            key,
            id: settlement.id.0,
        },
        document_currency: document.ledger.currency,
        movement_currency: movement
            .as_ref()
            .map(|account| account.ledger.currency.clone()),
        row: RealizedFxRow {
            settlement: settlement.id,
            kind: kind.ok_or(BackendError::NeedsReview)?,
            client: settlement.client,
            effective_on: difference.effective_on,
            document: document.reference,
            document_rate: document.rate,
            movement: movement.as_ref().map(|account| account.reference.clone()),
            movement_rate: movement.and_then(|account| account.rate),
            amount: available(difference.amount),
            cause: difference.cause,
            policy: settlement.policy,
        },
        seq,
    })
}

// Summaries.

/// One figure of a summary while it is being added up.
struct Tally {
    base: Currency,
    native: BTreeMap<String, Money>,
    converted: Vec<std::result::Result<Money, Unavailable>>,
}

impl Tally {
    fn new(base: Currency) -> Self {
        Self {
            base,
            native: BTreeMap::new(),
            converted: Vec::new(),
        }
    }

    fn add_native(&mut self, value: Money) -> Result<()> {
        let code = value.currency().code().as_str().to_owned();
        let sum = self
            .native
            .entry(code)
            .or_insert_with(|| Money::zero(value.currency()));
        *sum = sum.checked_add(value)?;
        Ok(())
    }

    fn add_base(&mut self, value: std::result::Result<Money, Unavailable>) {
        self.converted.push(value);
    }

    /// Adds an amount, or takes it away when `sign` is negative.
    fn add(
        &mut self,
        sign: Sign,
        native: Money,
        base: std::result::Result<Money, Unavailable>,
    ) -> Result<()> {
        self.add_native(sign.apply(native)?)?;
        self.add_base(match base {
            Ok(value) => Ok(sign.apply(value)?),
            unavailable => unavailable,
        });
        Ok(())
    }

    fn figure(self) -> Result<Figure> {
        let sum = total(self.base, self.converted)?;
        Ok(Figure {
            by_currency: self.native.into_values().map(amount).collect(),
            complete: sum.complete(),
            base: available(sum.amount),
        })
    }
}

#[derive(Clone, Copy)]
enum Sign {
    Plus,
    Minus,
}

impl Sign {
    fn apply(self, value: Money) -> Result<Money> {
        Ok(match self {
            Self::Plus => value,
            Self::Minus => value.checked_neg()?,
        })
    }
}

/// The issued totals of the period: invoices less credit notes.
fn turnover(tx: &mut impl ReportTx, query: &SummaryQuery, base: Currency) -> Result<Figure> {
    let mut tally = Tally::new(base);
    for document in tx.documents_in(query.from, query.to, query.client)? {
        let (sign, state, code, posting) = match &document {
            StoredDocument::Invoice(row) => {
                (Sign::Plus, &row.status, &row.currency, row.posting.as_ref())
            }
            StoredDocument::CreditNote(row) => (
                Sign::Minus,
                &row.status,
                &row.currency,
                row.posting.as_ref(),
            ),
        };
        // A void document is left out whole, whenever it was voided.
        if status(state)? != wl_backend_api::DocumentStatus::Issued {
            continue;
        }
        let posting = posting.ok_or(BackendError::DatasetDamaged)?;
        let native = Money::from_minor(currency(code)?, posting.total_minor);
        tally.add(sign, native, Ok(posted_base(posting)?))?;
    }
    tally.figure()
}

struct CashFigures {
    gross_receipts: Figure,
    net_receipts: Figure,
    refunds: Figure,
    bank_fees: Figure,
}

/// The movements and fees of the period, less those whose movement is reversed
/// in it.
fn cash_figures(
    tx: &mut impl ReportTx,
    query: &SummaryQuery,
    base: Currency,
) -> Result<CashFigures> {
    let within = |date: CivilDate| query.from <= date && date <= query.to;
    let mut gross = Tally::new(base);
    let mut net = Tally::new(base);
    let mut refunds = Tally::new(base);
    let mut fees = Tally::new(base);
    for row in tx.movements_in(query.from, query.to, query.client)? {
        let reversal = tx.cash_reversal_of(row.movement)?;
        let fee = tx.fee_of(row.movement)?;
        let undone = reversal.is_some_and(|reversal| within(reversal.effective_on));
        let received = matches!(row.movement, CashRef::Payment(_));
        let native = currency(&row.currency)?;
        let counted = [
            within(row.date).then_some(Sign::Plus),
            undone.then_some(Sign::Minus),
        ];
        for sign in counted.into_iter().flatten() {
            let Some(value) = row.gross_minor else {
                let observed = row.observed_net_minor.ok_or(BackendError::DatasetDamaged)?;
                let observed = Money::from_minor(native, observed);
                if received {
                    gross.add_base(Err(Unavailable::NetOnlyMovement));
                    net.add(sign, observed, Err(Unavailable::NetOnlyMovement))?;
                } else {
                    refunds.add_base(Err(Unavailable::NetOnlyMovement));
                }
                // The split is unknown, so any fee in it is unknown too.
                fees.add_base(Err(Unavailable::NetOnlyMovement));
                continue;
            };
            let value = Money::from_minor(native, value);
            // An imported payment whose source gave no rate has no base value.
            let converted = row
                .base_gross_minor
                .map(|minor| Money::from_minor(base, minor))
                .ok_or(Unavailable::NoValuationRate);
            if received {
                gross.add(sign, value, converted)?;
                net.add(sign, value, converted)?;
            } else {
                refunds.add(sign, value, converted)?;
            }
        }
        let Some(fee) = fee else {
            continue;
        };
        let value = Money::from_minor(currency(&fee.currency)?, fee.amount_minor);
        let converted = Ok(Money::from_minor(base, fee.base_minor));
        let counted = [
            within(fee.fee_on).then_some(Sign::Plus),
            undone.then_some(Sign::Minus),
        ];
        for sign in counted.into_iter().flatten() {
            fees.add(sign, value, converted)?;
            // A refund's fee is a cost, never part of what was received.
            if received {
                let less = match sign {
                    Sign::Plus => Sign::Minus,
                    Sign::Minus => Sign::Plus,
                };
                net.add(less, value, converted)?;
            }
        }
    }
    Ok(CashFigures {
        gross_receipts: gross.figure()?,
        net_receipts: net.figure()?,
        refunds: refunds.figure()?,
        bank_fees: fees.figure()?,
    })
}

fn is_adjustment(settlement: &StoredSettlement) -> Result<bool> {
    let kind = SettlementKindView::parse_code(&settlement.kind);
    Ok(matches!(
        kind.ok_or(BackendError::NeedsReview)?,
        SettlementKindView::WriteOff
            | SettlementKindView::Rounding
            | SettlementKindView::LegacyPhantom
    ))
}

/// Write-offs, roundings and legacy phantom payments, less their reversals.
fn adjustments(rows: &[StoredSettlementRow], base: Currency) -> Result<Figure> {
    let mut tally = Tally::new(base);
    for row in rows {
        match row {
            StoredSettlementRow::Posting(settlement)
            | StoredSettlementRow::Reversal { of: settlement, .. }
                if is_adjustment(settlement)? =>
            {
                let target = settlement
                    .legs
                    .iter()
                    .find(|leg| leg.role == LegRole::Target.code())
                    .ok_or(BackendError::DatasetDamaged)?;
                let native = Money::from_minor(currency(&target.currency)?, target.amount_minor);
                if matches!(row, StoredSettlementRow::Reversal { .. }) {
                    // Its base value leaves with the share adjustment.
                    tally.add_native(native.checked_neg()?)?;
                } else {
                    tally.add_native(native)?;
                    let share = target.base_minor.ok_or(BackendError::DatasetDamaged)?;
                    tally.add_base(Ok(Money::from_minor(base, share)));
                }
            }
            StoredSettlementRow::Adjustment { adjustment, of } if is_adjustment(of)? => {
                let delta = Money::from_minor(base, adjustment.base_delta_minor);
                tally.add_base(Ok(delta));
            }
            _ => {}
        }
    }
    tally.figure()
}

/// A base-only figure.
fn base_figure(sum: domain::Total) -> Figure {
    Figure {
        by_currency: Vec::new(),
        complete: sum.complete(),
        base: available(sum.amount),
    }
}

pub(crate) fn summary_of(
    tx: &mut impl ReportTx,
    query: &SummaryQuery,
) -> Result<FinancialSummaryView> {
    period(query)?;
    let base = base_currency(tx)?;
    let net_turnover = turnover(tx, query, base)?;
    let cash = cash_figures(tx, query, base)?;
    let rows = tx.settlement_rows_in(query.from, query.to, query.client)?;
    let non_cash_adjustments = adjustments(&rows, base)?;
    let amounts = |kind| -> Result<Vec<_>> {
        let found = differences(base, &rows, kind)?;
        Ok(found
            .into_iter()
            .map(|difference| difference.amount)
            .collect())
    };
    let realized = realized_totals(base, &amounts(DifferenceKind::RealizedFx)?)?;
    let residual = total(base, amounts(DifferenceKind::RoundingResidual)?)?;
    let valuation = ValuationQuery {
        as_of: query.to,
        client: query.client,
        overrides: Vec::new(),
    };
    let potential = valuation_of(tx, &valuation)?.totals;
    let mut view = FinancialSummaryView {
        from: query.from,
        to: query.to,
        base_currency: base.code().as_str().to_owned(),
        net_turnover,
        gross_receipts: cash.gross_receipts,
        net_receipts: cash.net_receipts,
        refunds: cash.refunds,
        bank_fees: cash.bank_fees,
        non_cash_adjustments,
        realized_gains: base_figure(realized.gains),
        realized_losses: base_figure(realized.losses),
        realized_net: base_figure(realized.net),
        credit_rounding_residual: base_figure(residual),
        potential,
        policy: ALLOCATION_POLICY.to_owned(),
        complete: false,
    };
    view.complete = view.potential.complete
        && [
            &view.net_turnover,
            &view.gross_receipts,
            &view.net_receipts,
            &view.refunds,
            &view.bank_fees,
            &view.non_cash_adjustments,
            &view.realized_gains,
            &view.realized_losses,
            &view.realized_net,
            &view.credit_rounding_residual,
        ]
        .iter()
        .all(|figure| figure.complete);
    Ok(view)
}
