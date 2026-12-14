//! Balances and derived status as of a date. Nothing here is ever stored.

use crate::{CivilDate, Currency, DomainError, Money};

use super::LedgerEntry;
use super::codes::SettlementKind;

/// A change to a posted share, counted from its effective date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareAdjustment {
    pub effective_on: CivilDate,
    pub base_delta: Money,
}

/// One posted leg of a record's ledger with the dates that decide whether it
/// counts.
#[derive(Debug, Clone, Copy)]
pub struct Posting<'a> {
    pub kind: SettlementKind,
    pub amount: Money,
    /// The posted share; `None` for a net-only movement.
    pub share: Option<Money>,
    pub effective_on: CivilDate,
    pub reversed_on: Option<CivilDate>,
    pub adjustments: &'a [ShareAdjustment],
}

impl Posting<'_> {
    /// The leg as it stood on `as_of`.
    pub fn at(&self, as_of: CivilDate) -> Result<LedgerEntry, DomainError> {
        self.entry(|date| date <= as_of)
    }

    /// The leg with everything registered so far, which is what a new posting
    /// or a reversal works on.
    pub fn current(&self) -> Result<LedgerEntry, DomainError> {
        self.entry(|_| true)
    }

    fn entry(&self, counts: impl Fn(CivilDate) -> bool) -> Result<LedgerEntry, DomainError> {
        let share = self
            .share
            .map(|posted| {
                self.adjustments
                    .iter()
                    .filter(|adjustment| counts(adjustment.effective_on))
                    .try_fold(posted, |share, adjustment| {
                        share.checked_add(adjustment.base_delta)
                    })
            })
            .transpose()?;
        Ok(LedgerEntry {
            amount: self.amount,
            share,
            active: counts(self.effective_on) && !self.reversed_on.is_some_and(&counts),
        })
    }
}

/// What is settled and left on any ledger. For a payment or refund `open` is
/// the unallocated amount, for a credit note the unrefunded one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerBalance {
    pub consumed: Money,
    pub open: Money,
    /// The historical base of `open`.
    pub base_remaining: Option<Money>,
}

pub fn ledger_balance(
    total: Money,
    base_total: Option<Money>,
    postings: &[Posting<'_>],
    as_of: CivilDate,
) -> Result<LedgerBalance, DomainError> {
    let mut consumed = Money::zero(total.currency());
    let mut base_remaining = base_total;
    for posting in postings {
        let entry = posting.at(as_of)?;
        if !entry.active {
            continue;
        }
        consumed = consumed.checked_add(entry.amount)?;
        if let Some(remaining) = base_remaining {
            let share = entry.share.ok_or(DomainError::InvalidValue)?;
            base_remaining = Some(remaining.checked_sub(share)?);
        }
    }
    Ok(LedgerBalance {
        consumed,
        open: total.checked_sub(consumed)?,
        base_remaining,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettlementState {
    Open,
    PartiallySettled,
    Settled,
}

/// The refundable part of one active credit note and what is left to refund.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditRefundability {
    pub refundable: Money,
    pub unrefunded: Money,
}

/// An issued, non-void invoice: the only kind that has a balance.
#[derive(Debug, Clone, Copy)]
pub struct InvoiceLedger<'a> {
    pub total: Money,
    pub base_total: Money,
    pub due_on: CivilDate,
    pub postings: &'a [Posting<'a>],
    /// The credit notes active on the date of the view.
    pub credits: &'a [CreditRefundability],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvoiceBalance {
    pub ledger: LedgerBalance,
    /// Active payment allocations, which is also the cash received.
    pub paid: Money,
    pub credited_reduction: Money,
    pub adjusted: Money,
    pub refundable_credit: Money,
    /// Cash received less the refundable credit already granted.
    pub refundable_capacity: Money,
    pub state: SettlementState,
    pub overdue: bool,
}

pub fn invoice_balance(
    invoice: &InvoiceLedger<'_>,
    as_of: CivilDate,
) -> Result<InvoiceBalance, DomainError> {
    let currency = invoice.total.currency();
    let ledger = ledger_balance(
        invoice.total,
        Some(invoice.base_total),
        invoice.postings,
        as_of,
    )?;
    let settled_by = |kinds: &[SettlementKind]| sum_of(currency, invoice.postings, kinds, as_of);
    let paid = settled_by(&[SettlementKind::PaymentAllocation])?;
    let credits = invoice.credits.iter();
    let granted = Money::checked_sum(currency, credits.clone().map(|credit| credit.refundable))?;
    Ok(InvoiceBalance {
        ledger,
        paid,
        credited_reduction: settled_by(&[SettlementKind::CreditReduction])?,
        adjusted: settled_by(&[
            SettlementKind::WriteOff,
            SettlementKind::Rounding,
            SettlementKind::LegacyPhantom,
        ])?,
        refundable_credit: Money::checked_sum(currency, credits.map(|credit| credit.unrefunded))?,
        refundable_capacity: paid.checked_sub(granted)?,
        state: state(ledger),
        overdue: ledger.open.minor() > 0 && as_of > invoice.due_on,
    })
}

fn state(balance: LedgerBalance) -> SettlementState {
    if balance.open.minor() == 0 {
        SettlementState::Settled
    } else if balance.consumed.minor() > 0 {
        SettlementState::PartiallySettled
    } else {
        SettlementState::Open
    }
}

fn sum_of(
    currency: Currency,
    postings: &[Posting<'_>],
    kinds: &[SettlementKind],
    as_of: CivilDate,
) -> Result<Money, DomainError> {
    let mut sum = Money::zero(currency);
    for posting in postings.iter().filter(|p| kinds.contains(&p.kind)) {
        if posting.at(as_of)?.active {
            sum = sum.checked_add(posting.amount)?;
        }
    }
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finance::test_support::{date, eur, usd};

    fn posting(kind: SettlementKind, amount: &str, share: &str, on: &str) -> Posting<'static> {
        Posting {
            kind,
            amount: usd(amount),
            share: Some(eur(share)),
            effective_on: date(on),
            reversed_on: None,
            adjustments: &[],
        }
    }

    fn payment(amount: &str, share: &str, on: &str) -> Posting<'static> {
        posting(SettlementKind::PaymentAllocation, amount, share, on)
    }

    fn balance(postings: &[Posting<'_>], as_of: &str) -> InvoiceBalance {
        let invoice = InvoiceLedger {
            total: usd("100.00"),
            base_total: eur("92.00"),
            due_on: date("2027-03-01"),
            postings,
            credits: &[],
        };
        invoice_balance(&invoice, date(as_of)).expect("balance")
    }

    #[test]
    fn fr_fin_01_state_is_derived_from_the_active_postings() {
        let open = balance(&[], "2027-01-31");
        assert_eq!(open.state, SettlementState::Open);
        assert_eq!(open.ledger.open, usd("100.00"));
        let part = balance(&[payment("40.00", "36.80", "2027-01-10")], "2027-01-31");
        assert_eq!(part.state, SettlementState::PartiallySettled);
        assert_eq!(part.ledger.base_remaining, Some(eur("55.20")));
        let full = balance(&[payment("100.00", "92.00", "2027-01-10")], "2027-01-31");
        assert_eq!(full.state, SettlementState::Settled);
        assert_eq!(full.ledger.open, usd("0"));
    }

    #[test]
    fn fr_fin_01_an_invoice_is_overdue_only_after_its_due_date_with_a_balance() {
        assert!(!balance(&[], "2027-03-01").overdue);
        assert!(balance(&[], "2027-03-02").overdue);
        let paid = [payment("100.00", "92.00", "2027-02-01")];
        assert!(!balance(&paid, "2027-03-02").overdue);
    }

    #[test]
    fn fr_fin_01_consumed_amounts_split_by_kind() {
        let postings = [
            payment("40.00", "36.80", "2027-01-10"),
            posting(
                SettlementKind::CreditReduction,
                "30.00",
                "27.60",
                "2027-01-11",
            ),
            posting(SettlementKind::WriteOff, "3.00", "2.76", "2027-01-12"),
            posting(SettlementKind::Rounding, "0.02", "0.02", "2027-01-12"),
            posting(SettlementKind::LegacyPhantom, "1.00", "0.92", "2027-01-12"),
        ];
        let found = balance(&postings, "2027-01-31");
        assert_eq!(found.paid, usd("40.00"));
        assert_eq!(found.credited_reduction, usd("30.00"));
        assert_eq!(found.adjusted, usd("4.02"));
        assert_eq!(found.ledger.consumed, usd("74.02"));
        assert_eq!(found.ledger.open, usd("25.98"));
    }

    #[test]
    fn fr_fin_05_refundable_credit_and_capacity_come_from_the_active_credit_notes() {
        let postings = [payment("70.00", "64.40", "2027-01-10")];
        let credits = [
            CreditRefundability {
                refundable: usd("10.00"),
                unrefunded: usd("4.00"),
            },
            CreditRefundability {
                refundable: usd("5.00"),
                unrefunded: usd("5.00"),
            },
        ];
        let invoice = InvoiceLedger {
            total: usd("100.00"),
            base_total: eur("92.00"),
            due_on: date("2027-03-01"),
            postings: &postings,
            credits: &credits,
        };
        let found = invoice_balance(&invoice, date("2027-01-31")).expect("balance");
        assert_eq!(found.refundable_credit, usd("9.00"));
        assert_eq!(found.refundable_capacity, usd("55.00"));
    }

    #[test]
    fn fr_fin_09_as_of_views_follow_effective_dates_not_registration_order() {
        // Registered second, effective first.
        let postings = [
            payment("0.33", "0.30", "2027-02-10"),
            payment("0.33", "0.31", "2027-01-05"),
        ];
        let found = balance(&postings, "2027-01-31");
        assert_eq!(found.ledger.consumed, usd("0.33"));
        assert_eq!(found.ledger.base_remaining, Some(eur("91.69")));
    }

    #[test]
    fn fr_fin_09_a_reversal_counts_from_its_effective_date_with_its_adjustments() {
        let undone = [ShareAdjustment {
            effective_on: date("2027-02-15"),
            base_delta: eur("-92.00"),
        }];
        let mut reversed = payment("100.00", "92.00", "2027-01-10");
        reversed.reversed_on = Some(date("2027-02-15"));
        reversed.adjustments = &undone;
        let before = balance(&[reversed], "2027-02-14");
        assert_eq!(before.state, SettlementState::Settled);
        assert_eq!(before.ledger.base_remaining, Some(eur("0")));
        let after = balance(&[reversed], "2027-02-15");
        assert_eq!(after.state, SettlementState::Open);
        assert_eq!(after.ledger.base_remaining, Some(eur("92.00")));
        assert_eq!(reversed.current().expect("entry").share, Some(eur("0")));
        assert!(!reversed.current().expect("entry").active);
    }

    #[test]
    fn fr_fin_09_a_later_adjustment_changes_the_share_only_from_its_date() {
        let moved = [ShareAdjustment {
            effective_on: date("2027-02-15"),
            base_delta: eur("0.01"),
        }];
        let mut later = payment("0.34", "0.31", "2027-01-10");
        later.adjustments = &moved;
        let at = |as_of| later.at(date(as_of)).expect("entry").share;
        assert_eq!(at("2027-02-14"), Some(eur("0.31")));
        assert_eq!(at("2027-02-15"), Some(eur("0.32")));
    }

    #[test]
    fn fr_fin_12_a_ledger_without_a_base_has_no_base_remaining() {
        let mut advance = payment("40.00", "0", "2027-01-10");
        advance.share = None;
        let found =
            ledger_balance(usd("100.00"), None, &[advance], date("2027-01-31")).expect("balance");
        assert_eq!(found.open, usd("60.00"));
        assert_eq!(found.base_remaining, None);
    }
}
