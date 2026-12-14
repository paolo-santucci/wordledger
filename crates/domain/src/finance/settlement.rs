//! The amounts of a settlement and the difference between its two base shares.

use crate::{Currency, DomainError, Money};

use super::codes::{DifferenceKind, LegRole, SettlementKind};
use super::{FinanceError, Unavailable};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Difference {
    pub kind: DifferenceKind,
    /// `Ok(None)` when the kind has no difference.
    pub amount: Result<Option<Money>, Unavailable>,
}

/// The cash side of a settlement: within one currency it is the document
/// amount, across two currencies it must have been entered.
pub fn cash_amount(
    document_amount: Money,
    cash_currency: Currency,
    entered: Option<Money>,
) -> Result<Money, FinanceError> {
    if entered.is_some_and(|cash| cash.currency() != cash_currency) {
        return Err(DomainError::CurrencyMismatch.into());
    }
    if document_amount.currency() != cash_currency {
        return entered.ok_or(FinanceError::AmountsRequired);
    }
    match entered {
        Some(cash) if cash != document_amount => Err(FinanceError::SameCurrencyAmountsDiffer),
        _ => Ok(document_amount),
    }
}

/// The difference of the kind, signed so that a gain is positive. The shares
/// are the effective base shares of the two legs.
pub fn settlement_difference(
    kind: SettlementKind,
    target_share: Option<Money>,
    source_share: Option<Money>,
) -> Result<Difference, FinanceError> {
    let Some((difference, added)) = formula(kind) else {
        return Ok(Difference {
            kind: DifferenceKind::NoDifference,
            amount: Ok(None),
        });
    };
    let amount = match (target_share, source_share) {
        (Some(target), Some(source)) => Ok(Some(match added {
            LegRole::Target => target.checked_sub(source)?,
            LegRole::Source => source.checked_sub(target)?,
        })),
        _ => Err(Unavailable::NetOnlyMovement),
    };
    Ok(Difference {
        kind: difference,
        amount,
    })
}

/// How much a share adjustment of `base_delta` on the leg `role` changes the
/// difference; `None` when there is no difference to change.
pub fn difference_delta(
    kind: SettlementKind,
    difference: &Difference,
    role: LegRole,
    base_delta: Money,
) -> Result<Option<Money>, FinanceError> {
    let (Some((_, added)), Ok(Some(_))) = (formula(kind), difference.amount) else {
        return Ok(None);
    };
    let delta = if role == added {
        base_delta
    } else {
        base_delta.checked_neg()?
    };
    Ok(Some(delta))
}

/// The kind of difference and the leg whose share the other is subtracted
/// from; `None` for the non-cash adjustments.
fn formula(kind: SettlementKind) -> Option<(DifferenceKind, LegRole)> {
    match kind {
        SettlementKind::PaymentAllocation => Some((DifferenceKind::RealizedFx, LegRole::Source)),
        SettlementKind::RefundAllocation => Some((DifferenceKind::RealizedFx, LegRole::Target)),
        SettlementKind::CreditReduction => {
            Some((DifferenceKind::RoundingResidual, LegRole::Source))
        }
        SettlementKind::WriteOff | SettlementKind::Rounding | SettlementKind::LegacyPhantom => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finance::codes::{DifferenceKind, LegRole, SettlementKind};
    use crate::finance::test_support::{eur, money, usd};
    use crate::finance::{Ledger, LedgerSide, implied_rate};

    fn difference(kind: SettlementKind, target: &str, source: &str) -> Difference {
        settlement_difference(kind, Some(eur(target)), Some(eur(source))).expect("difference")
    }

    fn fx(kind: SettlementKind, target: &str, source: &str) -> Result<Option<Money>, Unavailable> {
        let found = difference(kind, target, source);
        assert_eq!(found.kind, DifferenceKind::RealizedFx);
        found.amount
    }

    #[test]
    fn fr_fin_08_fin_fx_t01_t02_t13_t15_payment_fx_is_source_less_target() {
        let paid = SettlementKind::PaymentAllocation;
        assert_eq!(fx(paid, "920.00", "950.00"), Ok(Some(eur("30.00"))));
        assert_eq!(fx(paid, "920.00", "900.00"), Ok(Some(eur("-20.00"))));
        let implied = implied_rate(usd("1000.00"), money("GBP", "800.00")).expect("implied");
        assert_eq!(implied.to_canonical_string(), "1.25");
    }

    #[test]
    fn fr_fin_08_fin_fx_t10_t11_refund_fx_is_target_less_source() {
        let refunded = SettlementKind::RefundAllocation;
        assert_eq!(fx(refunded, "920.00", "900.00"), Ok(Some(eur("20.00"))));
        assert_eq!(fx(refunded, "920.00", "950.00"), Ok(Some(eur("-30.00"))));
    }

    #[test]
    fn fr_fin_09_fin_fx_t14_two_currencies_split_the_payment_base_by_shares() {
        let base = Some(eur("950.00"));
        let payment = Ledger::new(LedgerSide::Cash, money("GBP", "800.00"), base).expect("ledger");
        let first = payment.append(&[], money("GBP", "400.00")).expect("first");
        let entries = [crate::finance::LedgerEntry {
            amount: money("GBP", "400.00"),
            share: first,
            active: true,
        }];
        let second = payment
            .append(&entries, money("GBP", "400.00"))
            .expect("second");
        for (target, source, expected) in [("460.00", first, "15.00"), ("480.00", second, "-5.00")]
        {
            let kind = SettlementKind::PaymentAllocation;
            let found = settlement_difference(kind, Some(eur(target)), source).expect("fx");
            assert_eq!(found.amount, Ok(Some(eur(expected))));
        }
    }

    #[test]
    fn fr_fin_08_a_credit_reduction_leaves_a_residual_and_never_fx() {
        let found = difference(SettlementKind::CreditReduction, "0.86", "0.85");
        assert_eq!(found.kind, DifferenceKind::RoundingResidual);
        assert_eq!(found.amount, Ok(Some(eur("-0.01"))));
    }

    #[test]
    fn fr_fin_16_non_cash_adjustments_have_no_difference() {
        for kind in [
            SettlementKind::WriteOff,
            SettlementKind::Rounding,
            SettlementKind::LegacyPhantom,
        ] {
            let found = settlement_difference(kind, Some(eur("3.00")), None).expect("difference");
            assert_eq!(found.kind, DifferenceKind::NoDifference);
            assert_eq!(found.amount, Ok(None));
            assert_eq!(
                difference_delta(kind, &found, LegRole::Target, eur("0.01")),
                Ok(None)
            );
        }
    }

    #[test]
    fn fr_fin_12_a_net_only_share_makes_the_difference_and_its_deltas_unavailable() {
        let kind = SettlementKind::PaymentAllocation;
        let found = settlement_difference(kind, Some(eur("920.00")), None).expect("difference");
        assert_eq!(found.kind, DifferenceKind::RealizedFx);
        assert_eq!(found.amount, Err(Unavailable::NetOnlyMovement));
        assert_eq!(
            difference_delta(kind, &found, LegRole::Target, eur("0.01")),
            Ok(None)
        );
    }

    #[test]
    fn fr_fin_09_a_share_delta_moves_the_difference_by_the_sign_of_its_leg() {
        for (kind, role, expected) in [
            (SettlementKind::PaymentAllocation, LegRole::Source, "0.01"),
            (SettlementKind::PaymentAllocation, LegRole::Target, "-0.01"),
            (SettlementKind::RefundAllocation, LegRole::Target, "0.01"),
            (SettlementKind::RefundAllocation, LegRole::Source, "-0.01"),
            (SettlementKind::CreditReduction, LegRole::Source, "0.01"),
            (SettlementKind::CreditReduction, LegRole::Target, "-0.01"),
        ] {
            let found = difference(kind, "1.00", "1.00");
            assert_eq!(
                difference_delta(kind, &found, role, eur("0.01")),
                Ok(Some(eur(expected))),
                "{kind:?} {role:?}"
            );
        }
    }

    #[test]
    fn fr_fin_10_both_amounts_are_needed_across_currencies_and_equal_within_one() {
        let gbp = money("GBP", "800.00");
        let currency = gbp.currency();
        let document = usd("1000.00");
        assert_eq!(cash_amount(document, currency, Some(gbp)), Ok(gbp));
        assert_eq!(
            cash_amount(document, currency, None),
            Err(FinanceError::AmountsRequired)
        );
        let same = document.currency();
        assert_eq!(cash_amount(document, same, None), Ok(document));
        assert_eq!(cash_amount(document, same, Some(document)), Ok(document));
        assert_eq!(
            cash_amount(document, same, Some(usd("999.99"))),
            Err(FinanceError::SameCurrencyAmountsDiffer)
        );
        assert_eq!(
            cash_amount(document, currency, Some(document)),
            Err(DomainError::CurrencyMismatch.into())
        );
    }
}
