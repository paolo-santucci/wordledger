//! The ledger of one record: each leg takes its share of the base total
//! cumulatively, so the shares of the active legs never drift from the rounded
//! share of what they settle (`fin-alloc/1`).

use crate::{DomainError, Money, cumulative_share};

use super::FinanceError;

/// Which limit a ledger enforces: invoices and credit notes are documents,
/// payments and refunds are cash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerSide {
    Document,
    Cash,
}

/// A record's native total and its base total, `None` for a net-only movement.
#[derive(Debug, Clone, Copy)]
pub struct Ledger {
    side: LedgerSide,
    total: Money,
    base_total: Option<Money>,
}

/// One leg as it stands, in registration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerEntry {
    pub amount: Money,
    /// The effective share: the posted one plus its adjustments.
    pub share: Option<Money>,
    pub active: bool,
}

/// The adjustment a deactivation appends to the leg at `position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareChange {
    pub position: usize,
    pub base_delta: Money,
}

impl Ledger {
    pub fn new(
        side: LedgerSide,
        total: Money,
        base_total: Option<Money>,
    ) -> Result<Self, FinanceError> {
        if total.minor() <= 0 || base_total.is_some_and(|base| base.minor() < 0) {
            return Err(DomainError::InvalidShare.into());
        }
        Ok(Self {
            side,
            total,
            base_total,
        })
    }

    /// The share to post for a new leg of `amount` after `entries`.
    pub fn append(
        &self,
        entries: &[LedgerEntry],
        amount: Money,
    ) -> Result<Option<Money>, FinanceError> {
        if amount.minor() <= 0 {
            return Err(DomainError::InvalidShare.into());
        }
        let active = entries.iter().filter(|entry| entry.active);
        let before = Money::checked_sum(self.total.currency(), active.map(|entry| entry.amount))?;
        let after = before.checked_add(amount)?;
        if after.minor() > self.total.minor() {
            return Err(self.over_allocated());
        }
        let share = self
            .base_total
            .map(|base| cumulative_target(base, self.total, before, after));
        Ok(share.transpose()?)
    }

    /// The share adjustments that deactivating the leg at `deactivated` causes:
    /// it loses its share and each later active leg is brought to its new
    /// target. Earlier legs never change.
    pub fn retarget(
        &self,
        entries: &[LedgerEntry],
        deactivated: usize,
    ) -> Result<Vec<ShareChange>, FinanceError> {
        let removed = entries.get(deactivated).ok_or(DomainError::InvalidValue)?;
        if !removed.active {
            return Err(FinanceError::AlreadyReversed);
        }
        let Some(base) = self.base_total else {
            return Ok(Vec::new());
        };
        let mut changes = Vec::new();
        let mut before = Money::zero(self.total.currency());
        for (position, entry) in entries.iter().enumerate().filter(|(_, e)| e.active) {
            let mut target = Money::zero(base.currency());
            if position != deactivated {
                let after = before.checked_add(entry.amount)?;
                target = cumulative_target(base, self.total, before, after)?;
                before = after;
            }
            if position >= deactivated {
                let share = entry.share.ok_or(DomainError::InvalidValue)?;
                let base_delta = target.checked_sub(share)?;
                if base_delta.minor() != 0 {
                    changes.push(ShareChange {
                        position,
                        base_delta,
                    });
                }
            }
        }
        Ok(changes)
    }

    fn over_allocated(&self) -> FinanceError {
        match self.side {
            LedgerSide::Document => FinanceError::OverAllocatedDocument,
            LedgerSide::Cash => FinanceError::OverAllocatedCash,
        }
    }
}

/// `R(base x after / total) - R(base x before / total)`.
pub(super) fn cumulative_target(
    base: Money,
    total: Money,
    before: Money,
    after: Money,
) -> Result<Money, DomainError> {
    let nothing = Money::zero(base.currency());
    let reached = cumulative_share(base, before.minor(), total.minor(), nothing)?;
    cumulative_share(base, after.minor(), total.minor(), reached)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use proptest::prelude::*;
    use proptest::test_runner::{TestCaseError, TestRunner};

    use super::*;
    use crate::finance::test_support::{eur, money, usd};

    fn invoice(total: &str, base: &str) -> Ledger {
        Ledger::new(LedgerSide::Document, usd(total), Some(eur(base))).expect("ledger")
    }

    fn post(ledger: &Ledger, entries: &mut Vec<LedgerEntry>, amount: Money) {
        let share = ledger.append(entries, amount).expect("append");
        entries.push(LedgerEntry {
            amount,
            share,
            active: true,
        });
    }

    fn shares(entries: &[LedgerEntry]) -> Vec<i64> {
        let shares = entries.iter().filter_map(|entry| entry.share);
        shares.map(Money::minor).collect()
    }

    #[test]
    fn fr_fin_09_fin_fx_t07_shares_follow_registration_order_on_every_ledger_and_scale() {
        for (code, total, parts) in [
            ("USD", "1.00", ["0.33", "0.33", "0.34"]),
            ("JPY", "100", ["33", "33", "34"]),
            ("KWD", "1.000", ["0.330", "0.330", "0.340"]),
        ] {
            for side in [LedgerSide::Document, LedgerSide::Cash] {
                let ledger =
                    Ledger::new(side, money(code, total), Some(eur("0.92"))).expect("ledger");
                let mut entries = Vec::new();
                for part in parts {
                    post(&ledger, &mut entries, money(code, part));
                }
                assert_eq!(shares(&entries), [30, 31, 31], "{code}");
            }
        }
    }

    #[test]
    fn fr_fin_04_over_allocation_is_refused_by_side() {
        for (side, expected) in [
            (LedgerSide::Document, FinanceError::OverAllocatedDocument),
            (LedgerSide::Cash, FinanceError::OverAllocatedCash),
        ] {
            let ledger = Ledger::new(side, usd("100.00"), None).expect("ledger");
            assert_eq!(ledger.append(&[], usd("100.00")), Ok(None));
            assert_eq!(ledger.append(&[], usd("100.01")), Err(expected));
        }
    }

    #[test]
    fn fr_fin_09_empty_totals_and_amounts_are_refused_and_a_zero_base_is_conserved() {
        let invalid = FinanceError::Domain(DomainError::InvalidShare);
        for (total, base) in [("0", "1.00"), ("-1.00", "1.00"), ("1.00", "-0.01")] {
            let refused = Ledger::new(LedgerSide::Document, usd(total), Some(eur(base)));
            assert_eq!(refused.err(), Some(invalid));
        }
        let ledger = invoice("1.00", "0");
        assert_eq!(ledger.append(&[], usd("0")), Err(invalid));
        assert_eq!(ledger.append(&[], usd("0.50")), Ok(Some(eur("0"))));
        assert_eq!(
            ledger.append(&[], eur("0.50")),
            Err(DomainError::CurrencyMismatch.into())
        );
    }

    fn three_parts() -> (Ledger, Vec<LedgerEntry>) {
        let ledger = invoice("1.00", "0.92");
        let mut entries = Vec::new();
        for part in ["0.33", "0.33", "0.34"] {
            post(&ledger, &mut entries, usd(part));
        }
        (ledger, entries)
    }

    fn change(position: usize, delta: &str) -> ShareChange {
        ShareChange {
            position,
            base_delta: eur(delta),
        }
    }

    #[test]
    fn fr_fin_09_fin_fx_t08_reversing_the_middle_leg_adjusts_it_and_the_later_one() {
        let (ledger, entries) = three_parts();
        assert_eq!(
            ledger.retarget(&entries, 1),
            Ok(vec![change(1, "-0.31"), change(2, "0.01")])
        );
        assert_eq!(ledger.retarget(&entries, 2), Ok(vec![change(2, "-0.31")]));
    }

    #[test]
    fn fr_fin_09_an_inactive_or_unknown_leg_cannot_be_deactivated() {
        let (ledger, mut entries) = three_parts();
        entries[1].active = false;
        assert_eq!(
            ledger.retarget(&entries, 1),
            Err(FinanceError::AlreadyReversed)
        );
        assert_eq!(
            ledger.retarget(&entries, 3),
            Err(DomainError::InvalidValue.into())
        );
    }

    #[test]
    fn fr_fin_12_a_net_only_ledger_has_no_share_to_adjust() {
        let ledger = Ledger::new(LedgerSide::Cash, usd("1.00"), None).expect("ledger");
        let mut entries = Vec::new();
        post(&ledger, &mut entries, usd("0.40"));
        assert_eq!(shares(&entries), Vec::<i64>::new());
        assert_eq!(ledger.retarget(&entries, 0), Ok(Vec::new()));
    }

    /// `base x part / total` in minor units, half-up, computed here on its own.
    fn rounded(base: i64, part: i64, total: i64) -> i64 {
        let twice = 2 * i128::from(base) * i128::from(part) + i128::from(total);
        i64::try_from(twice / (2 * i128::from(total))).expect("fits")
    }

    fn assert_conserved(
        entries: &[LedgerEntry],
        base: i64,
        total: i64,
    ) -> Result<(), TestCaseError> {
        let active = entries.iter().filter(|entry| entry.active);
        let amount: i64 = active.clone().map(|entry| entry.amount.minor()).sum();
        let share: i64 = active
            .filter_map(|entry| entry.share)
            .map(Money::minor)
            .sum();
        prop_assert_eq!(share, rounded(base, amount, total));
        Ok(())
    }

    #[test]
    fn fr_fin_09_active_shares_equal_the_rounded_cumulative_share_after_any_history() {
        const CASES: u32 = 10_000;
        let total = 1..=1_000_000_000_000_i64;
        let base = 0..=1_000_000_000_000_i64;
        let steps = prop::collection::vec((any::<bool>(), any::<u64>()), 1..24);
        let executed = Cell::new(0_u32);
        let mut runner = TestRunner::new(ProptestConfig {
            cases: CASES,
            failure_persistence: None,
            ..ProptestConfig::default()
        });
        let outcome = runner.run(&(total, base, steps), |(total, base, steps)| {
            executed.set(executed.get() + 1);
            let usd_minor = |minor| Money::from_minor(usd("0").currency(), minor);
            let eur_minor = |minor| Money::from_minor(eur("0").currency(), minor);
            let ledger = Ledger::new(LedgerSide::Cash, usd_minor(total), Some(eur_minor(base)))
                .expect("ledger");
            let mut entries: Vec<LedgerEntry> = Vec::new();
            for (reverse, pick) in steps {
                let live: Vec<usize> = (0..entries.len()).filter(|&i| entries[i].active).collect();
                let open = total - live.iter().map(|&i| entries[i].amount.minor()).sum::<i64>();
                if reverse && !live.is_empty() {
                    let gone = live[(pick % live.len() as u64) as usize];
                    for change in ledger.retarget(&entries, gone).expect("retarget") {
                        let share = entries[change.position].share.expect("share");
                        let moved = share.checked_add(change.base_delta).expect("fits");
                        entries[change.position].share = Some(moved);
                    }
                    prop_assert_eq!(entries[gone].share, Some(eur_minor(0)));
                    entries[gone].active = false;
                } else if open > 0 {
                    let amount = 1 + (pick % open as u64) as i64;
                    post(&ledger, &mut entries, usd_minor(amount));
                }
                assert_conserved(&entries, base, total)?;
            }
            Ok(())
        });
        if let Err(failure) = outcome {
            panic!("{failure}");
        }
        assert!(executed.get() >= CASES);
    }
}
