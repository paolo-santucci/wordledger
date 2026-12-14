//! Potential FX on open positions, and totals that never hide an unavailable
//! figure. Nothing here is ever stored.

use crate::{CivilDate, Currency, DomainError, Money, Rate, convert};

use super::{Posting, Unavailable, ledger_balance};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionKind {
    Receivable,
    RefundableCredit,
}

/// An issued invoice or credit note with its ledger.
#[derive(Debug, Clone, Copy)]
pub struct ValuedDocument<'a> {
    pub kind: PositionKind,
    pub issue_on: CivilDate,
    pub voided_on: Option<CivilDate>,
    pub total: Money,
    pub base_total: Money,
    pub postings: &'a [Posting<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub kind: PositionKind,
    /// The open native amount.
    pub exposure: Money,
    pub historical_base: Money,
}

/// The position of a document on `as_of`: `None` before its issue, from its
/// void, in the base currency, or with nothing open.
pub fn open_position(
    document: &ValuedDocument<'_>,
    as_of: CivilDate,
) -> Result<Option<Position>, DomainError> {
    let voided = document.voided_on.is_some_and(|date| date <= as_of);
    let local = document.total.currency() == document.base_total.currency();
    if as_of < document.issue_on || voided || local {
        return Ok(None);
    }
    let balance = ledger_balance(
        document.total,
        Some(document.base_total),
        document.postings,
        as_of,
    )?;
    if balance.open.minor() == 0 {
        return Ok(None);
    }
    Ok(Some(Position {
        kind: document.kind,
        exposure: balance.open,
        historical_base: balance.base_remaining.ok_or(DomainError::InvalidValue)?,
    }))
}

/// An active catalogue rate of one currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueRate {
    pub rate_on: CivilDate,
    pub rate: Rate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValuationRate {
    pub rate: Rate,
    /// `None` for an override.
    pub rate_on: Option<CivilDate>,
}

/// The override, else the latest catalogue rate dated on or before `as_of`,
/// however old.
pub fn valuation_rate(
    override_rate: Option<Rate>,
    catalogue: &[CatalogueRate],
    as_of: CivilDate,
) -> Option<ValuationRate> {
    if let Some(rate) = override_rate {
        return Some(ValuationRate {
            rate,
            rate_on: None,
        });
    }
    let dated = catalogue.iter().filter(|entry| entry.rate_on <= as_of);
    dated
        .max_by_key(|entry| entry.rate_on)
        .map(|entry| ValuationRate {
            rate: entry.rate,
            rate_on: Some(entry.rate_on),
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Valuation {
    pub current_base: Result<Money, Unavailable>,
    /// Positive for a gain.
    pub potential: Result<Money, Unavailable>,
}

pub fn value_position(position: &Position, rate: Option<Rate>) -> Result<Valuation, DomainError> {
    let Some(rate) = rate else {
        return Ok(Valuation {
            current_base: Err(Unavailable::NoValuationRate),
            potential: Err(Unavailable::NoValuationRate),
        });
    };
    let historical = position.historical_base;
    let current = convert(position.exposure, rate, historical.currency())?;
    let potential = match position.kind {
        PositionKind::Receivable => current.checked_sub(historical)?,
        PositionKind::RefundableCredit => historical.checked_sub(current)?,
    };
    Ok(Valuation {
        current_base: Ok(current),
        potential: Ok(potential),
    })
}

/// A sum of base figures of which some may be unavailable. It is unavailable
/// itself only when none could be valued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Total {
    pub amount: Result<Money, Unavailable>,
    pub valued: usize,
    pub unavailable: usize,
}

impl Total {
    pub fn complete(&self) -> bool {
        self.unavailable == 0
    }
}

pub fn total(
    base: Currency,
    figures: impl IntoIterator<Item = Result<Money, Unavailable>>,
) -> Result<Total, DomainError> {
    let mut sum = Money::zero(base);
    let (mut valued, mut unavailable, mut reason) = (0, 0, None);
    for figure in figures {
        match figure {
            Ok(amount) => {
                sum = sum.checked_add(amount)?;
                valued += 1;
            }
            Err(why) => {
                unavailable += 1;
                reason = reason.or(Some(why));
            }
        }
    }
    let amount = match reason {
        Some(why) if valued == 0 => Err(why),
        _ => Ok(sum),
    };
    Ok(Total {
        amount,
        valued,
        unavailable,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RealizedTotals {
    pub gains: Total,
    pub losses: Total,
    pub net: Total,
}

/// Gains and losses of the realized FX rows of a period, by sign. An
/// unavailable row has no sign, so it leaves all three incomplete.
pub fn realized_totals(
    base: Currency,
    rows: &[Result<Money, Unavailable>],
) -> Result<RealizedTotals, DomainError> {
    let side = |wanted: fn(i64) -> bool| {
        let rows = rows.iter().copied();
        total(
            base,
            rows.filter(|row| row.map_or(true, |amount| wanted(amount.minor()))),
        )
    };
    Ok(RealizedTotals {
        gains: side(|minor| minor > 0)?,
        losses: side(|minor| minor < 0)?,
        net: side(|_| true)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finance::codes::SettlementKind;
    use crate::finance::test_support::{date, eur, money, rate, usd};

    fn allocation(amount: &str, share: &str, on: &str) -> Posting<'static> {
        Posting {
            kind: SettlementKind::PaymentAllocation,
            amount: usd(amount),
            share: Some(eur(share)),
            effective_on: date(on),
            reversed_on: None,
            adjustments: &[],
        }
    }

    fn document<'a>(kind: PositionKind, total: &str, base: &str) -> ValuedDocument<'a> {
        ValuedDocument {
            kind,
            issue_on: date("2027-01-10"),
            voided_on: None,
            total: usd(total),
            base_total: eur(base),
            postings: &[],
        }
    }

    fn valued(document: &ValuedDocument<'_>, as_of: &str, value: &str) -> Valuation {
        let position = open_position(document, date(as_of))
            .expect("position")
            .expect("open");
        value_position(&position, Some(rate(value))).expect("valuation")
    }

    #[test]
    fn fr_fin_11_fin_fx_t16_potential_sign_depends_on_the_position_kind() {
        let receivable = document(PositionKind::Receivable, "1000.00", "920.00");
        let found = valued(&receivable, "2027-03-31", "0.98");
        assert_eq!(found.current_base, Ok(eur("980.00")));
        assert_eq!(found.potential, Ok(eur("60.00")));
        let credit = document(PositionKind::RefundableCredit, "100.00", "92.00");
        let found = valued(&credit, "2027-03-31", "0.98");
        assert_eq!(found.current_base, Ok(eur("98.00")));
        assert_eq!(found.potential, Ok(eur("-6.00")));
    }

    #[test]
    fn fr_fin_11_fin_fx_t17_exposure_is_the_balance_effective_on_the_date() {
        let postings = [
            allocation("400.00", "368.00", "2027-02-01"),
            allocation("600.00", "552.00", "2027-04-15"),
        ];
        let mut invoice = document(PositionKind::Receivable, "1000.00", "920.00");
        invoice.postings = &postings;
        let position = open_position(&invoice, date("2027-03-31"))
            .expect("position")
            .expect("open");
        assert_eq!(position.exposure, usd("600.00"));
        assert_eq!(position.historical_base, eur("552.00"));
        let found = valued(&invoice, "2027-03-31", "0.98");
        assert_eq!(found.potential, Ok(eur("36.00")));
        assert_eq!(open_position(&invoice, date("2027-04-30")), Ok(None));
    }

    #[test]
    fn fr_fin_11_no_position_before_issue_after_void_or_in_the_base_currency() {
        let mut invoice = document(PositionKind::Receivable, "1000.00", "920.00");
        invoice.voided_on = Some(date("2027-02-01"));
        assert_eq!(open_position(&invoice, date("2027-01-09")), Ok(None));
        assert!(matches!(
            open_position(&invoice, date("2027-01-10")),
            Ok(Some(_))
        ));
        assert_eq!(open_position(&invoice, date("2027-02-01")), Ok(None));
        let mut local = document(PositionKind::Receivable, "1.00", "1.00");
        local.total = eur("1.00");
        assert_eq!(open_position(&local, date("2027-03-31")), Ok(None));
    }

    #[test]
    fn fr_fin_11_the_override_wins_and_the_catalogue_rate_is_the_latest_up_to_the_date() {
        let dated = |on, value| CatalogueRate {
            rate_on: date(on),
            rate: rate(value),
        };
        let catalogue = [
            dated("2027-03-31", "0.98"),
            dated("2027-01-01", "0.92"),
            dated("2027-04-01", "0.99"),
        ];
        let at = |as_of| valuation_rate(None, &catalogue, date(as_of));
        let chosen = |on, value| {
            Some(ValuationRate {
                rate: rate(value),
                rate_on: Some(date(on)),
            })
        };
        assert_eq!(at("2027-03-31"), chosen("2027-03-31", "0.98"));
        assert_eq!(at("2027-03-30"), chosen("2027-01-01", "0.92"));
        assert_eq!(at("2026-12-31"), None);
        assert_eq!(
            valuation_rate(Some(rate("1.1")), &catalogue, date("2027-03-31")),
            Some(ValuationRate {
                rate: rate("1.1"),
                rate_on: None,
            })
        );
    }

    fn base() -> Currency {
        eur("0").currency()
    }

    #[test]
    fn fr_fin_11_fin_fx_t18_a_missing_rate_is_unavailable_and_marks_the_total_incomplete() {
        let position = Position {
            kind: PositionKind::Receivable,
            exposure: money("CHF", "500.00"),
            historical_base: eur("525.00"),
        };
        let missing = value_position(&position, None).expect("valuation");
        assert_eq!(missing.current_base, Err(Unavailable::NoValuationRate));
        assert_eq!(missing.potential, Err(Unavailable::NoValuationRate));
        let partly = total(base(), [Ok(eur("60.00")), missing.potential]).expect("total");
        assert_eq!(partly.amount, Ok(eur("60.00")));
        assert_eq!((partly.valued, partly.unavailable), (1, 1));
        assert!(!partly.complete());
        let none = total(base(), [missing.potential]).expect("total");
        assert_eq!(none.amount, Err(Unavailable::NoValuationRate));
        assert!(!none.complete());
        let empty = total(base(), []).expect("total");
        assert_eq!(empty.amount, Ok(eur("0")));
        assert!(empty.complete());
    }

    #[test]
    fn fr_fin_14_realized_gains_and_losses_split_by_sign() {
        let rows = [Ok(eur("12.00")), Ok(eur("-12.00")), Ok(eur("30.00"))];
        let found = realized_totals(base(), &rows).expect("totals");
        assert_eq!(found.gains.amount, Ok(eur("42.00")));
        assert_eq!(found.losses.amount, Ok(eur("-12.00")));
        assert_eq!(found.net.amount, Ok(eur("30.00")));
        assert!(found.net.complete());
    }

    #[test]
    fn fr_fin_14_an_unavailable_row_marks_gains_losses_and_net_incomplete() {
        let rows = [Ok(eur("-4.00")), Err(Unavailable::NetOnlyMovement)];
        let found = realized_totals(base(), &rows).expect("totals");
        assert_eq!(found.losses.amount, Ok(eur("-4.00")));
        assert_eq!(found.gains.amount, Err(Unavailable::NetOnlyMovement));
        assert_eq!(found.net.amount, Ok(eur("-4.00")));
        assert!(!found.gains.complete() && !found.losses.complete() && !found.net.complete());
    }
}
