//! MC-02 property suites (FR-12 to FR-14, FR-25, FR-32, NFR-02, NFR-03):
//! rounding, cumulative residuals, allocation, credit-sequence conservation and
//! legal numbering over at least 10,000 generated cases each. They drive the
//! pure finance domain that the local backend posts with; random operation
//! sequences against a real store belong to `m4_invariants.rs`. Every expected
//! value comes from the integer oracle below, never from the code under test.

use std::cell::Cell;

use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestCaseResult, TestRunner};
use wl_domain::finance::codes::{
    ComponentKind, DifferenceKind, LegRole, ResetPeriod, SettlementKind,
};
use wl_domain::finance::{
    ComponentInput, ComponentValue, CreditLine, CreditPosition, CreditScope, CreditableComponent,
    CreditableInvoice, CreditableLine, Difference, FinanceError, Ledger, LedgerEntry, LedgerSide,
    NumberFormat, Percent, RateSnapshot, calculate, calculate_credit, difference_delta, percent_of,
    settlement_difference, split_credit, to_base,
};
use wl_domain::{CivilDate, Currency, CurrencyTable, Money, Rate};

const CASES: u32 = 10_000;

/// Runs `property` over `CASES` generated values and proves that it did.
fn holds<S: Strategy>(strategy: S, property: impl Fn(S::Value) -> TestCaseResult) {
    let executed = Cell::new(0_u32);
    let mut runner = TestRunner::new(ProptestConfig {
        cases: CASES,
        failure_persistence: None,
        ..ProptestConfig::default()
    });
    let outcome = runner.run(&strategy, |value| {
        executed.set(executed.get() + 1);
        property(value)
    });
    if let Err(failure) = outcome {
        panic!("{failure}");
    }
    assert!(executed.get() >= CASES, "only {} cases", executed.get());
}

// The oracle: exact integer arithmetic, written apart from the domain.

/// `numerator / denominator` rounded half away from zero; the denominator is
/// positive.
fn rounded(numerator: i128, denominator: i128) -> i64 {
    let magnitude = (2 * numerator.abs() + denominator) / (2 * denominator);
    i64::try_from(magnitude * numerator.signum()).expect("fits")
}

/// The base value that `part` of a record of `total` carries.
fn share_of(base: i64, part: i64, total: i64) -> i64 {
    rounded(i128::from(base) * i128::from(part), i128::from(total))
}

fn power(exponent: u32) -> i128 {
    10_i128.pow(exponent)
}

/// The canonical decimal text of `mantissa x 10^-scale`.
fn canonical(mantissa: i64, scale: u32) -> String {
    let unit = 10_i64.pow(scale);
    let fraction = format!("{:0width$}", mantissa % unit, width = scale as usize);
    let fraction = fraction.trim_end_matches('0');
    match (scale, fraction) {
        (0, _) => mantissa.to_string(),
        (_, "") => (mantissa / unit).to_string(),
        _ => format!("{}.{fraction}", mantissa / unit),
    }
}

fn currency(code: &str) -> Currency {
    CurrencyTable::builtin()
        .get(code)
        .expect("built-in currency")
}

fn usd(minor: i64) -> Money {
    Money::from_minor(currency("USD"), minor)
}

fn eur(minor: i64) -> Money {
    Money::from_minor(currency("EUR"), minor)
}

/// A number from 1 to `limit`, chosen by `pick`.
fn up_to(pick: u64, limit: i64) -> i64 {
    1 + (pick % limit.unsigned_abs()) as i64
}

/// Small totals meet rounding ties often; large ones meet the wide products.
fn total_minor() -> impl Strategy<Value = i64> {
    prop_oneof![1..=500_i64, 1..=1_000_000_000_000_i64]
}

fn base_minor() -> impl Strategy<Value = i64> {
    prop_oneof![0..=500_i64, 0..=1_000_000_000_000_i64]
}

// Rounding (NFR-02).

#[test]
fn should_round_ties_away_from_zero_when_given_the_t09_vectors() {
    let ten = Percent::parse("10").expect("percent");
    assert_eq!(percent_of(eur(1005), ten), Ok(eur(101)));
    assert_eq!(percent_of(eur(-1005), ten), Ok(eur(-101)));
    let one = Rate::parse("1").expect("rate");
    let day = CivilDate::new(2026, 1, 10).expect("date");
    let source = wl_domain::finance::codes::RateSource::Entered;
    let kwd = currency("KWD");
    let snapshot = RateSnapshot::new(kwd, currency("EUR"), one, day, source).expect("rate");
    assert_eq!(
        to_base(Money::from_minor(kwd, 1005), &snapshot),
        Ok(eur(101))
    );
    assert_eq!(
        to_base(Money::from_minor(kwd, -1005), &snapshot),
        Ok(eur(-101))
    );
}

#[test]
fn should_match_exact_half_up_and_stay_symmetric_when_taking_a_percentage() {
    let amount = prop_oneof![-2000..=2000_i64, -1_000_000_000_000..=1_000_000_000_000_i64];
    let percent = (0..=6_u32).prop_flat_map(|scale| (0..=100 * 10_i64.pow(scale), Just(scale)));
    holds((amount, percent), |(amount, (mantissa, scale))| {
        let percent = Percent::parse(&canonical(mantissa, scale)).expect("percent");
        let expected = rounded(
            i128::from(amount) * i128::from(mantissa),
            100 * power(scale),
        );
        prop_assert_eq!(percent_of(eur(amount), percent), Ok(eur(expected)));
        prop_assert_eq!(percent_of(eur(-amount), percent), Ok(eur(-expected)));
        Ok(())
    });
}

#[test]
fn should_match_exact_half_up_when_converting_between_currency_scales() {
    let pair = prop::sample::select(vec![
        ("JPY", "EUR"),
        ("KWD", "EUR"),
        ("EUR", "JPY"),
        ("USD", "KWD"),
        ("USD", "EUR"),
    ]);
    let amount = prop_oneof![-2000..=2000_i64, -1_000_000_000..=1_000_000_000_i64];
    // At most 10^18 minor units after conversion, so the result fits.
    let rate = (1..=10_000_000_i64, 0..=6_u32);
    holds(
        (pair, amount, rate),
        |((from, to), amount, (mantissa, scale))| {
            let (from, to) = (currency(from), currency(to));
            let rate = Rate::parse(&canonical(mantissa, scale)).expect("rate");
            let day = CivilDate::new(2026, 1, 10).expect("date");
            let source = wl_domain::finance::codes::RateSource::Entered;
            let snapshot = RateSnapshot::new(from, to, rate, day, source).expect("snapshot");
            let numerator = i128::from(amount) * i128::from(mantissa) * power(to.scale().into());
            let expected = rounded(numerator, power(u32::from(from.scale()) + scale));
            prop_assert_eq!(
                to_base(Money::from_minor(from, amount), &snapshot),
                Ok(Money::from_minor(to, expected))
            );
            Ok(())
        },
    );
}

// The books: every record has a ledger, every settlement one or two legs.

struct Account {
    ledger: Ledger,
    total: i64,
    /// `None` for a net-only movement.
    base: Option<i64>,
    entries: Vec<LedgerEntry>,
    /// The settlement and role of each entry.
    owners: Vec<(usize, LegRole)>,
}

impl Account {
    fn consumed(&self) -> i64 {
        let active = self.entries.iter().filter(|entry| entry.active);
        active.map(|entry| entry.amount.minor()).sum()
    }

    fn open(&self) -> i64 {
        self.total - self.consumed()
    }
}

/// A leg of a settlement: which account and which of its entries.
type LegAt = (usize, usize);

struct Settlement {
    kind: SettlementKind,
    target: LegAt,
    source: Option<LegAt>,
    /// As posted.
    posted: Difference,
    /// The posted difference plus every delta appended since.
    difference: Option<i64>,
    active: bool,
}

#[derive(Default)]
struct Books {
    accounts: Vec<Account>,
    settlements: Vec<Settlement>,
}

impl Books {
    fn open(&mut self, side: LedgerSide, total: Money, base: Option<i64>) -> usize {
        let ledger = Ledger::new(side, total, base.map(eur)).expect("ledger");
        self.accounts.push(Account {
            ledger,
            total: total.minor(),
            base,
            entries: Vec::new(),
            owners: Vec::new(),
        });
        self.accounts.len() - 1
    }

    fn share(&self, (account, position): LegAt) -> Option<Money> {
        self.accounts[account].entries[position].share
    }

    fn push(
        &mut self,
        account: usize,
        amount: Money,
        share: Option<Money>,
        role: LegRole,
    ) -> LegAt {
        let id = self.settlements.len();
        let account_ref = &mut self.accounts[account];
        account_ref.entries.push(LedgerEntry {
            amount,
            share,
            active: true,
        });
        account_ref.owners.push((id, role));
        (account, account_ref.entries.len() - 1)
    }

    /// Posts both legs or neither.
    fn post(
        &mut self,
        kind: SettlementKind,
        target: (usize, Money),
        source: Option<(usize, Money)>,
    ) -> Result<usize, FinanceError> {
        let append = |(account, amount): (usize, Money)| {
            let account = &self.accounts[account];
            account.ledger.append(&account.entries, amount)
        };
        let target_share = append(target)?;
        let source_share = source.map(append).transpose()?.flatten();
        let posted = settlement_difference(kind, target_share, source_share)?;
        let target = self.push(target.0, target.1, target_share, LegRole::Target);
        let source = source
            .map(|(account, amount)| self.push(account, amount, source_share, LegRole::Source));
        let difference = posted.amount.ok().flatten().map(Money::minor);
        self.settlements.push(Settlement {
            kind,
            target,
            source,
            posted,
            difference,
            active: true,
        });
        Ok(self.settlements.len() - 1)
    }

    /// Takes both legs out and appends the share and difference adjustments.
    fn reverse(&mut self, id: usize) {
        let settlement = &self.settlements[id];
        let legs: Vec<LegAt> = [Some(settlement.target), settlement.source]
            .into_iter()
            .flatten()
            .collect();
        for (account, position) in legs {
            let ledger = &self.accounts[account];
            let changes = ledger.ledger.retarget(&ledger.entries, position);
            for change in changes.expect("retarget") {
                let (moved, role) = self.accounts[account].owners[change.position];
                let entry = &mut self.accounts[account].entries[change.position];
                let share = entry.share.expect("share");
                entry.share = Some(share.checked_add(change.base_delta).expect("fits"));
                let moved = &mut self.settlements[moved];
                let delta = difference_delta(moved.kind, &moved.posted, role, change.base_delta);
                if let Some(delta) = delta.expect("delta") {
                    moved.difference = moved.difference.map(|sum| sum + delta.minor());
                }
            }
            self.accounts[account].entries[position].active = false;
        }
        self.settlements[id].active = false;
    }

    /// What must hold at every moment, whatever was posted and reversed.
    fn audit(&self) -> TestCaseResult {
        for account in &self.accounts {
            audit_account(account)?;
        }
        for settlement in &self.settlements {
            self.audit_difference(settlement)?;
        }
        Ok(())
    }

    fn audit_difference(&self, settlement: &Settlement) -> TestCaseResult {
        let target = self.share(settlement.target).map(Money::minor);
        let source = settlement.source.and_then(|leg| self.share(leg));
        let both = target.zip(source.map(Money::minor));
        let (kind, signed) = match settlement.kind {
            SettlementKind::PaymentAllocation => {
                (DifferenceKind::RealizedFx, both.map(|(t, s)| s - t))
            }
            SettlementKind::RefundAllocation => {
                (DifferenceKind::RealizedFx, both.map(|(t, s)| t - s))
            }
            SettlementKind::CreditReduction => {
                (DifferenceKind::RoundingResidual, both.map(|(t, s)| s - t))
            }
            _ => (DifferenceKind::NoDifference, None),
        };
        prop_assert_eq!(settlement.posted.kind, kind);
        if settlement.active {
            prop_assert_eq!(settlement.difference, signed, "{:?}", settlement.kind);
        } else {
            prop_assert_eq!(settlement.difference.unwrap_or(0), 0, "reversed");
        }
        if kind == DifferenceKind::RoundingResidual {
            let residual = settlement.difference.unwrap_or(0);
            prop_assert!(residual.abs() <= 2, "residual {}", residual);
        }
        Ok(())
    }
}

/// The active shares add up to `R(B x S / N)`, every prefix of them too after
/// an append only, so partials plus the residual are exactly `B`.
fn audit_account(account: &Account) -> TestCaseResult {
    let consumed = account.consumed();
    prop_assert!((0..=account.total).contains(&consumed), "{}", consumed);
    let Some(base) = account.base else {
        prop_assert!(account.entries.iter().all(|entry| entry.share.is_none()));
        return Ok(());
    };
    let (mut settled, mut shares) = (0, 0);
    for entry in account.entries.iter().filter(|entry| entry.active) {
        let share = entry.share.expect("share").minor();
        settled += entry.amount.minor();
        shares += share;
        prop_assert!(share >= 0, "negative share {}", share);
        // Monotonic: each prefix holds its own rounded cumulative share.
        prop_assert_eq!(shares, share_of(base, settled, account.total));
    }
    let remaining = base - shares;
    prop_assert!(remaining >= 0);
    if consumed == account.total {
        prop_assert_eq!(remaining, 0);
    }
    Ok(())
}

// Cumulative residuals and allocation (FR-25, FR-FIN-04, FR-FIN-09).

#[test]
fn should_conserve_the_base_when_legs_are_appended_and_retargeted_at_random() {
    let side = prop::sample::select(vec![LedgerSide::Document, LedgerSide::Cash]);
    let steps = prop::collection::vec((0..4_u8, any::<u64>()), 1..24);
    holds(
        (side, total_minor(), base_minor(), steps),
        |(side, total, base, steps)| {
            let mut books = Books::default();
            let ledger = books.open(side, usd(total), Some(base));
            for (action, pick) in steps {
                let open = books.accounts[ledger].open();
                let live: Vec<usize> = active(&books);
                let before = books.accounts[ledger].entries.clone();
                let untouched = match action {
                    0 if !live.is_empty() => {
                        let gone = live[pick as usize % live.len()];
                        books.reverse(gone);
                        books.settlements[gone].target.1
                    }
                    1 => {
                        let excess = usd(open + up_to(pick, 100));
                        let refused = books.post(SettlementKind::WriteOff, (ledger, excess), None);
                        let expected = match side {
                            LedgerSide::Document => FinanceError::OverAllocatedDocument,
                            LedgerSide::Cash => FinanceError::OverAllocatedCash,
                        };
                        prop_assert_eq!(refused.err(), Some(expected));
                        before.len()
                    }
                    _ if open > 0 => {
                        // Action 3 takes everything left, so full consumption is common.
                        let amount = if action == 3 { open } else { up_to(pick, open) };
                        let posted =
                            books.post(SettlementKind::WriteOff, (ledger, usd(amount)), None);
                        prop_assert!(posted.is_ok());
                        before.len()
                    }
                    _ => before.len(),
                };
                let after = &books.accounts[ledger].entries;
                prop_assert_eq!(&after[..untouched], &before[..untouched]);
                books.audit()?;
            }
            Ok(())
        },
    );
}

fn active(books: &Books) -> Vec<usize> {
    let all = 0..books.settlements.len();
    all.filter(|&id| books.settlements[id].active).collect()
}

/// A payment of `total`; `base` is `None` when only the net is known.
type PaymentSpec = (i64, Option<i64>);
/// Reverse or allocate, and three choices.
type AllocationStep = (bool, u64, u64, u64);

fn allocate_at_random(
    invoices: &[(i64, i64)],
    payments: &[PaymentSpec],
    steps: &[AllocationStep],
) -> Result<Books, TestCaseError> {
    let mut books = Books::default();
    for &(total, base) in invoices {
        books.open(LedgerSide::Document, usd(total), Some(base));
    }
    for &(total, base) in payments {
        let gbp = Money::from_minor(currency("GBP"), total);
        books.open(LedgerSide::Cash, gbp, base);
    }
    for &(reverse, first, second, third) in steps {
        let live = active(&books);
        if reverse && !live.is_empty() {
            books.reverse(live[first as usize % live.len()]);
        } else {
            let invoice = first as usize % invoices.len();
            let payment = invoices.len() + second as usize % payments.len();
            let open = books.accounts[invoice].open();
            let cash = books.accounts[payment].open();
            if open > 0 && cash > 0 {
                let document = usd(up_to(third, open));
                let paid = Money::from_minor(currency("GBP"), up_to(third >> 7, cash));
                let kind = SettlementKind::PaymentAllocation;
                let posted = books.post(kind, (invoice, document), Some((payment, paid)));
                prop_assert!(posted.is_ok());
            }
        }
        books.audit()?;
    }
    Ok(books)
}

/// Difference, whether active, and the target and source shares.
type SettlementRow = (Option<i64>, bool, Option<Money>, Option<Money>);

/// The settlement history as it can be compared between two runs.
fn history(books: &Books) -> Vec<SettlementRow> {
    let row = |s: &Settlement| {
        let source = s.source.and_then(|leg| books.share(leg));
        (s.difference, s.active, books.share(s.target), source)
    };
    books.settlements.iter().map(row).collect()
}

#[test]
fn should_link_every_share_to_its_difference_when_allocations_are_many_to_many() {
    let invoices = prop::collection::vec((total_minor(), base_minor()), 1..4);
    let payments = prop::collection::vec((total_minor(), prop::option::of(base_minor())), 1..4);
    let steps = prop::collection::vec(any::<AllocationStep>(), 1..20);
    holds(
        (invoices, payments, steps),
        |(invoices, payments, steps)| {
            let books = allocate_at_random(&invoices, &payments, &steps)?;
            // No FX is left anywhere but on active allocations of known value.
            let (documents, cash) = books.accounts.split_at(invoices.len());
            let valued = |s: &&Settlement| s.difference.is_some() && s.active;
            let posted: i64 = books.settlements.iter().filter_map(|s| s.difference).sum();
            let links: i64 = books
                .settlements
                .iter()
                .filter(valued)
                .map(|s| {
                    let source = s.source.and_then(|leg| books.share(leg));
                    source.expect("share").minor() - books.share(s.target).expect("share").minor()
                })
                .sum();
            prop_assert_eq!(posted, links);
            if cash.iter().all(|account| account.base.is_some()) {
                prop_assert_eq!(posted, shares(cash) - shares(documents));
            }
            let again = allocate_at_random(&invoices, &payments, &steps)?;
            prop_assert_eq!(history(&books), history(&again), "same input, same output");
            Ok(())
        },
    );
}

fn shares(accounts: &[Account]) -> i64 {
    let entries = accounts.iter().flat_map(|account| &account.entries);
    let active = entries.filter(|entry| entry.active);
    active
        .filter_map(|entry| entry.share)
        .map(Money::minor)
        .sum()
}

// Credit notes: split, conservation and limits (FR-32, FR-FIN-05).

const INVOICE: usize = 0;

struct Credit {
    account: usize,
    total: i64,
    refundable: i64,
    base: i64,
    reduction: Option<usize>,
    void: bool,
}

/// One foreign-currency invoice and everything posted against it.
struct Invoice {
    books: Books,
    total: i64,
    base: i64,
    credits: Vec<Credit>,
}

impl Invoice {
    fn new(total: i64, base: i64) -> Self {
        let mut books = Books::default();
        books.open(LedgerSide::Document, usd(total), Some(base));
        Self {
            books,
            total,
            base,
            credits: Vec::new(),
        }
    }

    fn standing(&self) -> impl Iterator<Item = &Credit> {
        self.credits.iter().filter(|credit| !credit.void)
    }

    fn credited(&self) -> i64 {
        self.standing().map(|credit| credit.total).sum()
    }

    fn granted(&self) -> i64 {
        self.standing().map(|credit| credit.refundable).sum()
    }

    fn outstanding(&self) -> i64 {
        self.books.accounts[INVOICE].open()
    }

    fn settled_by(&self, kind: SettlementKind) -> Vec<usize> {
        let mut live = active(&self.books);
        live.retain(|&id| self.books.settlements[id].kind == kind);
        live
    }

    /// Cash received: the active payment allocations.
    fn paid(&self) -> i64 {
        let allocations = self.settled_by(SettlementKind::PaymentAllocation);
        allocations
            .into_iter()
            .map(|id| {
                let (account, position) = self.books.settlements[id].target;
                self.books.accounts[account].entries[position]
                    .amount
                    .minor()
            })
            .sum()
    }

    /// Allocates a payment that may keep an unallocated advance.
    fn pay(&mut self, pick: u64) -> TestCaseResult {
        let open = self.outstanding();
        if open == 0 {
            return Ok(());
        }
        let amount = up_to(pick, open);
        let gross = usd(amount + (pick >> 40) as i64 % 3);
        let base = (pick >> 9) as i64 % 1_000_000_000_000;
        let payment = self.books.open(LedgerSide::Cash, gross, Some(base));
        let kind = SettlementKind::PaymentAllocation;
        let source = Some((payment, usd(amount)));
        let posted = self.books.post(kind, (INVOICE, usd(amount)), source);
        prop_assert!(posted.is_ok());
        Ok(())
    }

    fn adjust(&mut self, pick: u64) -> TestCaseResult {
        let open = self.outstanding();
        if open == 0 {
            return Ok(());
        }
        let kinds = [
            SettlementKind::WriteOff,
            SettlementKind::Rounding,
            SettlementKind::LegacyPhantom,
        ];
        let kind = kinds[(pick >> 40) as usize % kinds.len()];
        let amount = usd(up_to(pick, open));
        prop_assert!(self.books.post(kind, (INVOICE, amount), None).is_ok());
        Ok(())
    }

    /// Undoes an allocation or an adjustment, unless granted credit needs it.
    fn reverse(&mut self, pick: u64) -> bool {
        let mut live = active(&self.books);
        live.retain(|&id| {
            let settlement = &self.books.settlements[id];
            let amount = |(account, position): LegAt| {
                self.books.accounts[account].entries[position]
                    .amount
                    .minor()
            };
            match settlement.kind {
                SettlementKind::PaymentAllocation => {
                    self.paid() - amount(settlement.target) >= self.granted()
                }
                SettlementKind::CreditReduction => false,
                _ => true,
            }
        });
        if live.is_empty() {
            return false;
        }
        self.books.reverse(live[pick as usize % live.len()]);
        true
    }

    fn position(&self) -> CreditPosition {
        CreditPosition {
            invoice_total: usd(self.total),
            invoice_base: eur(self.base),
            prior_credits: usd(self.credited()),
            outstanding: usd(self.outstanding()),
            cash_received: usd(self.paid()),
            refundable_granted: usd(self.granted()),
        }
    }

    /// Issues a credit within both limits, after checking that one minor unit
    /// more than the tighter limit is refused.
    fn credit(&mut self, pick: u64) -> Result<bool, TestCaseError> {
        let position = self.position();
        let left = self.total - self.credited();
        let capacity = self.outstanding() + self.paid() - self.granted();
        let limit = left.min(capacity);
        let refusal = if capacity < left {
            FinanceError::CreditExceedsRefundable
        } else {
            FinanceError::CreditExceedsInvoice
        };
        prop_assert_eq!(split_credit(usd(limit + 1), &position), Err(refusal));
        if limit == 0 {
            return Ok(false);
        }
        // Every fourth credit takes the whole limit.
        let total = if pick.is_multiple_of(4) {
            limit
        } else {
            up_to(pick >> 2, limit)
        };
        let split = split_credit(usd(total), &position).expect("within both limits");
        let reduction = total.min(self.outstanding());
        prop_assert_eq!(split.reduction, usd(reduction));
        prop_assert_eq!(split.refundable, usd(total - reduction));
        let base = share_of(self.base, self.credited() + total, self.total)
            - share_of(self.base, self.credited(), self.total);
        prop_assert_eq!(split.base_total, eur(base));
        let account = self
            .books
            .open(LedgerSide::Document, usd(total), Some(base));
        let settlement = if reduction > 0 {
            let kind = SettlementKind::CreditReduction;
            let source = Some((account, usd(reduction)));
            let posted = self.books.post(kind, (INVOICE, usd(reduction)), source);
            let posted = posted.expect("reduction");
            let leg = self.books.settlements[posted].source.expect("credit leg");
            prop_assert_eq!(self.books.share(leg), split.reduction_share);
            Some(posted)
        } else {
            None
        };
        self.credits.push(Credit {
            account,
            total,
            refundable: total - reduction,
            base,
            reduction: settlement,
            void: false,
        });
        Ok(true)
    }

    fn refunded(&self, credit: &Credit) -> i64 {
        let reduction = credit.total - credit.refundable;
        self.books.accounts[credit.account].consumed() - reduction
    }

    /// Voids the latest credit note when nothing of it was refunded.
    fn void(&mut self) -> bool {
        let Some(last) = self.credits.iter().rposition(|credit| !credit.void) else {
            return false;
        };
        if self.refunded(&self.credits[last]) > 0 {
            return false;
        }
        if let Some(reduction) = self.credits[last].reduction {
            self.books.reverse(reduction);
        }
        self.credits[last].void = true;
        true
    }

    fn refund(&mut self, pick: u64) -> Result<bool, TestCaseError> {
        let open: Vec<usize> = self
            .standing()
            .map(|credit| credit.account)
            .filter(|&account| self.books.accounts[account].open() > 0)
            .collect();
        if open.is_empty() {
            return Ok(false);
        }
        let credit = open[pick as usize % open.len()];
        let amount = up_to(pick >> 8, self.books.accounts[credit].open());
        let base = (pick >> 16) as i64 % 1_000_000_000_000;
        let refund = self.books.open(LedgerSide::Cash, usd(amount), Some(base));
        let kind = SettlementKind::RefundAllocation;
        let source = Some((refund, usd(amount)));
        let posted = self.books.post(kind, (credit, usd(amount)), source);
        prop_assert!(posted.is_ok());
        Ok(true)
    }

    fn audit(&self) -> TestCaseResult {
        self.books.audit()?;
        prop_assert!(self.credited() <= self.total, "credits above the invoice");
        prop_assert!(self.granted() <= self.paid(), "refundable above the cash");
        let bases: i64 = self.standing().map(|credit| credit.base).sum();
        prop_assert_eq!(bases, share_of(self.base, self.credited(), self.total));
        for credit in self.standing() {
            prop_assert!(self.refunded(credit) <= credit.refundable);
        }
        Ok(())
    }
}

#[derive(Default)]
struct Reached {
    credits: Cell<u32>,
    voids: Cell<u32>,
    refunds: Cell<u32>,
    reversals: Cell<u32>,
}

fn count(counter: &Cell<u32>, happened: bool) {
    counter.set(counter.get() + u32::from(happened));
}

#[test]
fn should_keep_every_limit_and_link_when_invoice_operations_happen_in_any_order() {
    let steps = prop::collection::vec((0..7_u8, any::<u64>()), 1..30);
    let reached = Reached::default();
    holds(
        (total_minor(), base_minor(), steps),
        |(total, base, steps)| {
            let mut invoice = Invoice::new(total, base);
            for (action, pick) in steps {
                match action {
                    0 => invoice.pay(pick)?,
                    1 => invoice.adjust(pick)?,
                    2 => count(&reached.reversals, invoice.reverse(pick)),
                    3 => count(&reached.voids, invoice.void()),
                    4 => count(&reached.refunds, invoice.refund(pick)?),
                    _ => count(&reached.credits, invoice.credit(pick)?),
                }
                invoice.audit()?;
            }
            Ok(())
        },
    );
    // The property is empty unless these operations really ran.
    for (name, counter) in [
        ("credits", &reached.credits),
        ("voids", &reached.voids),
        ("refunds", &reached.refunds),
        ("reversals", &reached.reversals),
    ] {
        assert!(counter.get() > CASES / 10, "{name}: {}", counter.get());
    }
}

/// The base of each credit, issued in this order on an unpaid invoice.
fn credit_bases(total: i64, base: i64, credits: &[i64]) -> Result<Vec<i64>, TestCaseError> {
    let mut invoice = CreditPosition {
        invoice_total: usd(total),
        invoice_base: eur(base),
        prior_credits: usd(0),
        outstanding: usd(total),
        cash_received: usd(0),
        refundable_granted: usd(0),
    };
    let mut bases = Vec::new();
    for &credit in credits {
        let split = split_credit(usd(credit), &invoice).expect("within the invoice");
        prop_assert_eq!(split.refundable, usd(0));
        bases.push(split.base_total.minor());
        invoice.prior_credits = usd(invoice.prior_credits.minor() + credit);
        invoice.outstanding = usd(invoice.outstanding.minor() - credit);
    }
    Ok(bases)
}

#[test]
fn should_conserve_the_credit_sequence_when_credits_are_issued_in_any_order() {
    let credits = prop::collection::vec(1..=1_000_000_i64, 1..12)
        .prop_flat_map(|credits| (Just(credits.clone()), Just(credits).prop_shuffle()));
    holds(
        (credits, 0..=1_000_i64, base_minor(), any::<bool>()),
        |((first, second), spare, base, full)| {
            let credited: i64 = first.iter().sum();
            let total = credited + if full { 0 } else { spare };
            let expected = share_of(base, credited, total);
            for order in [&first, &second] {
                let bases = credit_bases(total, base, order)?;
                prop_assert_eq!(bases.iter().sum::<i64>(), expected);
            }
            if total == credited {
                prop_assert_eq!(expected, base);
            }
            Ok(())
        },
    );
}

/// Line amounts, discount, markup and tax percents, and two fixed items.
type InvoiceSpec = (Vec<i64>, (u8, u8, u8, u8), (i64, i64));

fn components(spec: &InvoiceSpec) -> Vec<ComponentInput> {
    let (_, (discount, markup, first_tax, second_tax), (taxable, untaxed)) = spec;
    let percent =
        |value: u8| ComponentValue::Percent(Percent::parse(&value.to_string()).expect("percent"));
    let input = |kind, value, taxable| ComponentInput {
        kind,
        value,
        taxable,
    };
    vec![
        input(ComponentKind::Discount, percent(*discount), false),
        input(ComponentKind::Markup, percent(*markup), false),
        input(ComponentKind::Tax, percent(*first_tax), false),
        input(ComponentKind::Tax, percent(*second_tax), false),
        input(
            ComponentKind::Expense,
            ComponentValue::Fixed(eur(*taxable)),
            true,
        ),
        input(
            ComponentKind::Expense,
            ComponentValue::Fixed(eur(*untaxed)),
            false,
        ),
    ]
}

#[test]
fn should_never_credit_above_the_invoice_when_line_credits_end_in_a_remainder() {
    let amount = || prop_oneof![1..=50_i64, 1..=1_000_000_000_i64];
    let spec = (
        prop::collection::vec(amount(), 1..4),
        (0..=100_u8, 0..=100_u8, 0..=50_u8, 0..=50_u8),
        (0..=1000_i64, 0..=1000_i64),
    );
    let picks = prop::collection::vec((any::<u64>(), any::<u64>()), 0..6);
    holds((spec, picks), |(spec, picks)| {
        let lines: Vec<Money> = spec.0.iter().map(|&minor| eur(minor)).collect();
        let issued = calculate(currency("EUR"), &lines, None, &components(&spec)).expect("invoice");
        let mut creditable_lines: Vec<CreditableLine> = lines
            .iter()
            .map(|&amount| CreditableLine {
                amount,
                credited: eur(0),
            })
            .collect();
        let mut creditable: Vec<CreditableComponent> = issued
            .components
            .iter()
            .map(|component| CreditableComponent {
                kind: component.kind,
                value: component.value,
                taxable: component.taxable,
                amount: component.amount,
                credited: eur(0),
            })
            .collect();
        let mut credited = 0;
        for (which, share) in picks {
            let line = which as usize % lines.len();
            let left = spec.0[line] - creditable_lines[line].credited.minor();
            if left == 0 {
                continue;
            }
            let entered = [CreditLine {
                line,
                amount: eur(up_to(share, left)),
            }];
            let invoice = CreditableInvoice {
                total: issued.total,
                credited_total: eur(credited),
                lines: &creditable_lines,
                components: &creditable,
            };
            match calculate_credit(&invoice, CreditScope::Lines(&entered)) {
                Ok(credit) => {
                    credited += credit.calculation.total.minor();
                    prop_assert!(credited <= issued.total.minor());
                    let sum = creditable_lines[line].credited.minor() + entered[0].amount.minor();
                    creditable_lines[line].credited = eur(sum);
                    for component in &credit.calculation.components {
                        let source = component.source.expect("copied component");
                        let sum = creditable[source].credited.minor() + component.amount.minor();
                        creditable[source].credited = eur(sum);
                    }
                }
                Err(refused) => prop_assert_eq!(refused, FinanceError::CreditExceedsInvoice),
            }
        }
        let invoice = CreditableInvoice {
            total: issued.total,
            credited_total: eur(credited),
            lines: &creditable_lines,
            components: &creditable,
        };
        let remainder = calculate_credit(&invoice, CreditScope::Remainder);
        let left = issued.total.minor() - credited;
        if left == 0 {
            prop_assert_eq!(remainder.err(), Some(FinanceError::CreditNothingLeft));
        } else {
            let total = remainder.expect("remainder").calculation.total;
            prop_assert_eq!(total, eur(left), "all credits add up to the invoice");
        }
        Ok(())
    });
}

// Legal numbering (FR-12 to FR-14).

const SEGMENTS: [&str; 10] = [
    "INV", "-", "/", " ", "7", "0", "{YYYY}", "{YY}", "{MM}", ".",
];

fn template() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(SEGMENTS.to_vec()), 0..4)
        .prop_map(|segments| segments.concat())
}

fn expanded(template: &str, date: CivilDate) -> String {
    template
        .replace("{YYYY}", &format!("{:04}", date.year()))
        .replace("{YY}", &format!("{:02}", date.year() % 100))
        .replace("{MM}", &format!("{:02}", date.month()))
}

/// A date of one century, so that `{YY}` still tells years apart.
fn date() -> impl Strategy<Value = CivilDate> {
    (2026..=2028_i32, 1..=12_u8, 1..=28_u8)
        .prop_map(|(year, month, day)| CivilDate::new(year, month, day).expect("date"))
}

fn value() -> impl Strategy<Value = u64> {
    prop_oneof![1..=12_u64, 1..=1_000_000_000_000_000_u64]
}

#[test]
fn should_render_one_number_per_period_and_value_when_the_format_is_accepted() {
    let reset = prop::sample::select(vec![
        ResetPeriod::Never,
        ResetPeriod::Yearly,
        ResetPeriod::Monthly,
    ]);
    let format = (template(), template(), 0..=13_u8, reset);
    let used = (date(), value(), date(), value());
    holds((format, used), |((prefix, suffix, digits, reset), used)| {
        let (first_on, first, second_on, second) = used;
        let shows = |token: &str| prefix.contains(token) || suffix.contains(token);
        let year = shows("{YYYY}") || shows("{YY}");
        let period_shown = match reset {
            ResetPeriod::Never => true,
            ResetPeriod::Yearly => year,
            ResetPeriod::Monthly => year && shows("{MM}"),
        };
        let format = NumberFormat::new(&prefix, &suffix, digits, reset);
        if !(1..=12).contains(&digits) || !period_shown {
            prop_assert_eq!(format.err(), Some(FinanceError::SequenceFormat));
            return Ok(());
        }
        let format = format.expect("accepted");
        let number = format.render(first_on, first);
        let expected = format!(
            "{}{first:0width$}{}",
            expanded(&prefix, first_on),
            expanded(&suffix, first_on),
            width = usize::from(digits)
        );
        prop_assert_eq!(&number, &expected);
        prop_assert_eq!(&format.render(first_on, first), &number);
        if format.render(second_on, second) == number {
            prop_assert_eq!(first, second, "one number for two values");
            prop_assert_eq!(format.period_key(first_on), format.period_key(second_on));
        }
        Ok(())
    });
}
