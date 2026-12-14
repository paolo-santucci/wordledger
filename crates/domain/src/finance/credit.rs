//! How an issued credit note splits between the unpaid balance and a
//! refundable remainder, and what it is worth in the base currency. It takes
//! the invoice's historical rate, so it realizes no FX.

use crate::{DomainError, Money};

use super::ledger::cumulative_target;
use super::{FinanceError, Ledger, LedgerSide};

/// The invoice as it stands when a credit note is issued on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditPosition {
    pub invoice_total: Money,
    pub invoice_base: Money,
    /// Totals of the active credit notes issued before this one.
    pub prior_credits: Money,
    pub outstanding: Money,
    /// Active payment allocations on the invoice.
    pub cash_received: Money,
    /// Refundable parts of the other active credit notes.
    pub refundable_granted: Money,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditSplit {
    pub reduction: Money,
    pub refundable: Money,
    pub base_total: Money,
    /// The credit note's first ledger leg; `None` when nothing is reduced.
    pub reduction_share: Option<Money>,
}

pub fn split_credit(
    credit_total: Money,
    invoice: &CreditPosition,
) -> Result<CreditSplit, FinanceError> {
    if credit_total.minor() <= 0 {
        return Err(DomainError::InvalidShare.into());
    }
    let credited = invoice.prior_credits.checked_add(credit_total)?;
    if credited.minor() > invoice.invoice_total.minor() {
        return Err(FinanceError::CreditExceedsInvoice);
    }
    let reduction = if credit_total.minor() < invoice.outstanding.minor() {
        credit_total
    } else {
        invoice.outstanding
    };
    let refundable = credit_total.checked_sub(reduction)?;
    let capacity = invoice
        .cash_received
        .checked_sub(invoice.refundable_granted)?;
    capacity.require_same_currency(refundable)?;
    if refundable.minor() > capacity.minor() {
        return Err(FinanceError::CreditExceedsRefundable);
    }
    let base_total = cumulative_target(
        invoice.invoice_base,
        invoice.invoice_total,
        invoice.prior_credits,
        credited,
    )?;
    Ok(CreditSplit {
        reduction,
        refundable,
        base_total,
        reduction_share: reduction_share(credit_total, base_total, reduction)?,
    })
}

fn reduction_share(
    credit_total: Money,
    base_total: Money,
    reduction: Money,
) -> Result<Option<Money>, FinanceError> {
    if reduction.minor() == 0 {
        return Ok(None);
    }
    Ledger::new(LedgerSide::Document, credit_total, Some(base_total))?.append(&[], reduction)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;

    use super::*;
    use crate::finance::codes::SettlementKind;
    use crate::finance::test_support::{eur, usd};
    use crate::finance::{LedgerEntry, settlement_difference};

    fn position(total: &str, base: &str, paid: &str) -> CreditPosition {
        CreditPosition {
            invoice_total: usd(total),
            invoice_base: eur(base),
            prior_credits: usd("0"),
            outstanding: usd(total).checked_sub(usd(paid)).expect("outstanding"),
            cash_received: usd(paid),
            refundable_granted: usd("0"),
        }
    }

    /// The residual of the reduction settlement against an invoice on which
    /// `consumed` is already settled.
    fn residual(invoice: &CreditPosition, consumed: Money, split: &CreditSplit) -> Money {
        let base = Some(invoice.invoice_base);
        let ledger =
            Ledger::new(LedgerSide::Document, invoice.invoice_total, base).expect("ledger");
        let entries = [LedgerEntry {
            amount: consumed,
            share: None,
            active: true,
        }];
        let target = ledger.append(&entries, split.reduction).expect("share");
        let kind = SettlementKind::CreditReduction;
        let found = settlement_difference(kind, target, split.reduction_share).expect("residual");
        found.amount.expect("available").expect("amount")
    }

    #[test]
    fn fr_fin_05_fin_fx_t12_credit_reduces_the_balance_first_at_the_invoice_rate() {
        let invoice = position("1000.00", "920.00", "700.00");
        let split = split_credit(usd("400.00"), &invoice).expect("split");
        assert_eq!(
            split,
            CreditSplit {
                reduction: usd("300.00"),
                refundable: usd("100.00"),
                base_total: eur("368.00"),
                reduction_share: Some(eur("276.00")),
            }
        );
        assert_eq!(residual(&invoice, usd("700.00"), &split), eur("0"));
    }

    #[test]
    fn fr_fin_05_fin_fx_t20_a_full_credit_after_full_payment_is_all_refundable() {
        let invoice = position("1000.00", "920.00", "1000.00");
        let split = split_credit(usd("1000.00"), &invoice).expect("split");
        assert_eq!(split.reduction, usd("0"));
        assert_eq!(split.refundable, usd("1000.00"));
        assert_eq!(split.base_total, eur("920.00"));
        assert_eq!(split.reduction_share, None);
    }

    #[test]
    fn fr_fin_09_a_credit_after_a_small_payment_leaves_a_one_cent_residual() {
        let invoice = position("1.00", "0.92", "0.07");
        let split = split_credit(usd("0.94"), &invoice).expect("split");
        assert_eq!(split.reduction, usd("0.93"));
        assert_eq!(split.refundable, usd("0.01"));
        assert_eq!(split.base_total, eur("0.86"));
        assert_eq!(split.reduction_share, Some(eur("0.85")));
        assert_eq!(residual(&invoice, usd("0.07"), &split), eur("-0.01"));
    }

    #[test]
    fn fr_fin_05_earlier_credits_move_the_base_along_the_same_sequence() {
        let mut invoice = position("1.00", "0.92", "0");
        invoice.prior_credits = usd("0.33");
        invoice.outstanding = usd("0.67");
        let split = split_credit(usd("0.33"), &invoice).expect("split");
        assert_eq!(split.base_total, eur("0.31"));
    }

    #[test]
    fn fr_fin_05_a_refundable_part_is_capped_by_cash_not_yet_granted() {
        let mut invoice = position("100.00", "100.00", "0");
        invoice.outstanding = usd("0");
        assert_eq!(
            split_credit(usd("0.01"), &invoice),
            Err(FinanceError::CreditExceedsRefundable)
        );
        invoice.cash_received = usd("50.00");
        invoice.refundable_granted = usd("40.00");
        assert_eq!(
            split_credit(usd("10.01"), &invoice),
            Err(FinanceError::CreditExceedsRefundable)
        );
        let split = split_credit(usd("10.00"), &invoice).expect("split");
        assert_eq!(split.refundable, usd("10.00"));
    }

    #[test]
    fn fr_fin_05_credits_never_exceed_the_invoice() {
        let mut invoice = position("100.00", "92.00", "0");
        invoice.prior_credits = usd("60.00");
        assert_eq!(
            split_credit(usd("40.01"), &invoice),
            Err(FinanceError::CreditExceedsInvoice)
        );
        assert_eq!(
            split_credit(usd("0"), &invoice),
            Err(DomainError::InvalidShare.into())
        );
    }

    #[test]
    fn fr_fin_09_the_reduction_residual_stays_within_two_minor_units() {
        const CASES: u32 = 10_000;
        let executed = Cell::new(0_u32);
        let mut runner = TestRunner::new(ProptestConfig {
            cases: CASES,
            failure_persistence: None,
            ..ProptestConfig::default()
        });
        let small = prop_oneof![1..=500_i64, 1..=1_000_000_000_000_i64];
        let strategy = (small, 0..=1_000_000_000_000_i64, any::<[u64; 3]>());
        let outcome = runner.run(&strategy, |(total, base, picks)| {
            executed.set(executed.get() + 1);
            let in_usd = |minor| Money::from_minor(usd("0").currency(), minor);
            let up_to = |pick: u64, limit: i64| (pick % (limit as u64 + 1)) as i64;
            let prior = up_to(picks[0], total - 1);
            let paid = up_to(picks[1], total - prior);
            let credit = 1 + up_to(picks[2], total - prior - 1);
            let outstanding = (total - prior - paid).max(0);
            let invoice = CreditPosition {
                invoice_total: in_usd(total),
                invoice_base: Money::from_minor(eur("0").currency(), base),
                prior_credits: in_usd(prior),
                outstanding: in_usd(outstanding),
                cash_received: in_usd(paid),
                refundable_granted: in_usd(0),
            };
            // The credit fits the invoice, so its refundable part fits the cash.
            let split = split_credit(in_usd(credit), &invoice).expect("split");
            if split.reduction.minor() > 0 {
                let consumed = in_usd(total - outstanding);
                let found = residual(&invoice, consumed, &split).minor();
                prop_assert!(found.abs() <= 2, "residual {found}");
            }
            Ok(())
        });
        if let Err(failure) = outcome {
            panic!("{failure}");
        }
        assert!(executed.get() >= CASES);
    }
}
