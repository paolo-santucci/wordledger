//! Exchange rates, cash movements and the settlements between records. Each
//! record keeps a ledger of `wl_domain::finance`, which gives every leg its
//! share of the base total.

use std::collections::BTreeMap;

use wl_domain::finance::codes::{Completeness, LegRole, RateDirection, RateSource, SettlementKind};
use wl_domain::finance::{
    Ledger, LedgerEntry, LedgerSide, RateSnapshot, base_amount, implied_rate, settlement_difference,
};
use wl_domain::{
    CodeSet, Currency, CurrencyTable, DomainError, FinBankFeeRow, FinCashRow, FinExchangeRateRow,
    FinRateSnapshotRow, FinSettlementLegRow, FinSettlementRow, FinanceRows, HumanCode, Money, Rate,
    RecordId, UtcTimestamp, convert,
};

use crate::billing::{Issued, exact};
use crate::rng::Stamps;

const BASE_CURRENCY: &str = "EUR";
const SETTLEMENT_POLICY: &str = "fin-alloc/1";
const PAYMENT_METHOD: &str = "bank_transfer";
/// In the minor units of the paid currency.
const FEE_MINOR: i64 = 100;
/// US dollars per euro, for a euro invoice paid in dollars.
const DOLLARS_PER_EURO: &str = "1.08";

/// Base units per unit of each foreign currency, one column per use, so that
/// every foreign movement realizes a gain or a loss.
struct Quotation {
    currency: &'static str,
    catalogue: &'static str,
    payment: &'static str,
    refund: &'static str,
}

const fn quotation(
    currency: &'static str,
    catalogue: &'static str,
    payment: &'static str,
    refund: &'static str,
) -> Quotation {
    Quotation {
        currency,
        catalogue,
        payment,
        refund,
    }
}

const QUOTATIONS: [Quotation; 5] = [
    quotation("CHF", "1.06", "1.04", "1.07"),
    quotation("GBP", "1.17", "1.19", "1.15"),
    quotation("JPY", "0.0062", "0.006", "0.0064"),
    quotation("KWD", "3.01", "3.05", "2.98"),
    quotation("USD", "0.92", "0.9", "0.94"),
];

pub fn currency_of(code: &str) -> Result<Currency, DomainError> {
    CurrencyTable::builtin().get(code)
}

fn quotation_of(currency: Currency) -> Result<&'static Quotation, DomainError> {
    let code = currency.code();
    (QUOTATIONS.iter())
        .find(|row| row.currency == code.as_str())
        .ok_or(DomainError::UnknownCurrency)
}

/// The record a ledger belongs to.
#[derive(Clone, Copy)]
pub enum Owner {
    Invoice(RecordId),
    CreditNote(RecordId),
    Payment(RecordId),
    Refund(RecordId),
}

impl Owner {
    fn id(self) -> RecordId {
        match self {
            Self::Invoice(id) | Self::CreditNote(id) | Self::Payment(id) | Self::Refund(id) => id,
        }
    }

    fn side(self) -> LedgerSide {
        match self {
            Self::Invoice(_) | Self::CreditNote(_) => LedgerSide::Document,
            Self::Payment(_) | Self::Refund(_) => LedgerSide::Cash,
        }
    }

    fn leg(self, id: RecordId, settlement_id: RecordId, role: LegRole) -> FinSettlementLegRow {
        let mut row = FinSettlementLegRow {
            id,
            settlement_id,
            role: role.code().to_owned(),
            invoice_id: None,
            credit_note_id: None,
            payment_id: None,
            refund_id: None,
            seq: 0,
            currency: String::new(),
            amount_minor: 0,
            base_minor: None,
        };
        let owner = match self {
            Self::Invoice(_) => &mut row.invoice_id,
            Self::CreditNote(_) => &mut row.credit_note_id,
            Self::Payment(_) => &mut row.payment_id,
            Self::Refund(_) => &mut row.refund_id,
        };
        *owner = Some(self.id());
        row
    }
}

/// Money moving in or out.
struct Movement {
    client_id: RecordId,
    amount: Money,
    completeness: Completeness,
    /// The rate of a foreign movement; unused when it is net only.
    rate: Option<&'static str>,
}

/// A recorded movement, with the rate snapshot it took.
struct Recorded {
    id: RecordId,
    at: UtcTimestamp,
    snapshot: Option<(RecordId, RateSnapshot)>,
}

/// The finance rows as they grow, and the ledger of every record.
pub struct Books<'a> {
    pub rows: FinanceRows,
    pub stamps: &'a mut Stamps,
    base: Currency,
    ledgers: BTreeMap<RecordId, (Ledger, Vec<LedgerEntry>)>,
}

impl<'a> Books<'a> {
    /// Starts with the catalogue rates that invoices take.
    pub fn open(stamps: &'a mut Stamps) -> Result<Self, DomainError> {
        let mut rows = FinanceRows::default();
        for quotation in &QUOTATIONS {
            let (id, created_at) = stamps.next()?;
            rows.exchange_rates.push(FinExchangeRateRow {
                id,
                currency: quotation.currency.to_owned(),
                base_currency: BASE_CURRENCY.to_owned(),
                rate: Rate::parse(quotation.catalogue)?,
                rate_on: created_at.date(),
                note: None,
                supersedes_id: None,
                superseded_at: None,
                created_at,
            });
        }
        Ok(Self {
            rows,
            stamps,
            base: currency_of(BASE_CURRENCY)?,
            ledgers: BTreeMap::new(),
        })
    }

    pub fn open_ledger(
        &mut self,
        owner: Owner,
        total: Money,
        base_total: Option<Money>,
    ) -> Result<(), DomainError> {
        let ledger = exact(Ledger::new(owner.side(), total, base_total))?;
        self.ledgers.insert(owner.id(), (ledger, Vec::new()));
        Ok(())
    }

    /// The base value of an invoice total at the catalogue rate.
    pub fn invoice_base(
        &mut self,
        total: Money,
        at: UtcTimestamp,
    ) -> Result<(Option<RecordId>, Money), DomainError> {
        let snapshot = if total.currency() == self.base {
            None
        } else {
            let code = total.currency().code();
            let catalogue = (self.rows.exchange_rates.iter())
                .find(|row| row.currency == code.as_str())
                .ok_or(DomainError::UnknownCurrency)?;
            let (rate, rate_on, id) = (catalogue.rate, catalogue.rate_on, catalogue.id);
            let snapshot = RateSnapshot::new(
                total.currency(),
                self.base,
                rate,
                rate_on,
                RateSource::Catalogue,
            );
            Some(self.keep(exact(snapshot)?, Some(id), at)?)
        };
        let base = base_amount(total, self.base, snapshot.as_ref().map(|(_, rate)| rate));
        Ok((snapshot.map(|(id, _)| id), exact(base)?))
    }

    fn keep(
        &mut self,
        snapshot: RateSnapshot,
        catalogue_rate_id: Option<RecordId>,
        at: UtcTimestamp,
    ) -> Result<(RecordId, RateSnapshot), DomainError> {
        let (id, _) = self.stamps.next()?;
        self.rows.rate_snapshots.push(FinRateSnapshotRow {
            id,
            currency: snapshot.currency().code().as_str().to_owned(),
            base_currency: snapshot.base().code().as_str().to_owned(),
            rate: snapshot.rate(),
            direction: RateDirection::BasePerUnit.code().to_owned(),
            rate_on: snapshot.rate_on(),
            source: snapshot.source().code().to_owned(),
            catalogue_rate_id,
            created_at: at,
        });
        Ok((id, snapshot))
    }

    /// A receipt of `amount` in the invoice currency, allocated to the invoice.
    pub fn pay(
        &mut self,
        invoice: &Issued,
        amount: Money,
        with_fee: bool,
    ) -> Result<(), DomainError> {
        let payment = self.receipt(invoice.client_id, amount, Completeness::Complete)?;
        if with_fee {
            self.fee(&payment, amount)?;
        }
        self.allocate(invoice, amount, payment.id, amount)
    }

    /// Settles a foreign invoice in euros, and a euro invoice in dollars.
    pub fn pay_across(&mut self, invoice: &Issued) -> Result<(), DomainError> {
        let total = invoice.total;
        let cash = if total.currency() == self.base {
            convert(total, Rate::parse(DOLLARS_PER_EURO)?, currency_of("USD")?)?
        } else {
            let rate = Rate::parse(quotation_of(total.currency())?.payment)?;
            convert(total, rate, self.base)?
        };
        let cash = Money::from_minor(cash.currency(), cash.minor().max(1));
        let payment = self.receipt(invoice.client_id, cash, Completeness::Complete)?;
        self.allocate(invoice, total, payment.id, cash)
    }

    /// A receipt whose gross amount and fee are unknown.
    pub fn receive_net(&mut self, invoice: &Issued, amount: Money) -> Result<(), DomainError> {
        let payment = self.receipt(invoice.client_id, amount, Completeness::NetOnly)?;
        self.allocate(invoice, amount, payment.id, amount)
    }

    fn receipt(
        &mut self,
        client_id: RecordId,
        amount: Money,
        completeness: Completeness,
    ) -> Result<Recorded, DomainError> {
        let rate = if amount.currency() == self.base {
            None
        } else {
            Some(quotation_of(amount.currency())?.payment)
        };
        let sequence = self.rows.payments.len() as u64 + 1;
        let movement = Movement {
            client_id,
            amount,
            completeness,
            rate,
        };
        let (row, recorded) = self.movement(HumanCode::new("PM", sequence)?, &movement)?;
        self.open_ledger(
            Owner::Payment(recorded.id),
            amount,
            base_gross(&row, self.base),
        )?;
        self.rows.payments.push(row);
        Ok(recorded)
    }

    fn movement(
        &mut self,
        code: HumanCode,
        movement: &Movement,
    ) -> Result<(FinCashRow, Recorded), DomainError> {
        let (id, at) = self.stamps.next()?;
        let amount = movement.amount;
        let complete = movement.completeness == Completeness::Complete;
        let snapshot = match movement.rate.filter(|_| complete) {
            Some(rate) => {
                let snapshot = RateSnapshot::new(
                    amount.currency(),
                    self.base,
                    Rate::parse(rate)?,
                    at.date(),
                    RateSource::Entered,
                );
                Some(self.keep(exact(snapshot)?, None, at)?)
            }
            None => None,
        };
        let base = if complete {
            let rate = snapshot.as_ref().map(|(_, rate)| rate);
            Some(exact(base_amount(amount, self.base, rate))?.minor())
        } else {
            None
        };
        let row = FinCashRow {
            id,
            code,
            client_id: movement.client_id,
            currency: amount.currency().code().as_str().to_owned(),
            scale: amount.currency().scale(),
            completeness: movement.completeness.code().to_owned(),
            gross_minor: complete.then_some(amount.minor()),
            observed_net_minor: (!complete).then_some(amount.minor()),
            base_currency: BASE_CURRENCY.to_owned(),
            base_scale: self.base.scale(),
            base_gross_minor: base,
            fx_snapshot_id: snapshot.as_ref().map(|(id, _)| *id),
            moved_on: at.date(),
            method: Some(PAYMENT_METHOD.to_owned()),
            reference: None,
            notes: None,
            ledger_seq: 0,
            created_at: at,
        };
        Ok((row, Recorded { id, at, snapshot }))
    }

    fn fee(&mut self, payment: &Recorded, paid: Money) -> Result<(), DomainError> {
        let (id, created_at) = self.stamps.next()?;
        let fee = Money::from_minor(paid.currency(), FEE_MINOR.min(paid.minor()));
        let rate = payment.snapshot.as_ref().map(|(_, rate)| rate);
        let base = exact(base_amount(fee, self.base, rate))?;
        self.rows.bank_fees.push(FinBankFeeRow {
            id,
            payment_id: Some(payment.id),
            refund_id: None,
            currency: fee.currency().code().as_str().to_owned(),
            scale: fee.currency().scale(),
            amount_minor: fee.minor(),
            base_currency: BASE_CURRENCY.to_owned(),
            base_minor: base.minor(),
            fx_snapshot_id: payment.snapshot.as_ref().map(|(id, _)| *id),
            fee_on: payment.at.date(),
            created_at,
        });
        Ok(())
    }

    fn allocate(
        &mut self,
        invoice: &Issued,
        settled: Money,
        payment_id: RecordId,
        cash: Money,
    ) -> Result<(), DomainError> {
        self.settle(
            SettlementKind::PaymentAllocation,
            invoice.client_id,
            (Owner::Invoice(invoice.id), settled),
            (Owner::Payment(payment_id), cash),
        )
    }

    /// The reduction of an unpaid balance by a credit note.
    pub fn reduce(
        &mut self,
        invoice: &Issued,
        credit_note: Owner,
        amount: Money,
    ) -> Result<(), DomainError> {
        self.settle(
            SettlementKind::CreditReduction,
            invoice.client_id,
            (Owner::Invoice(invoice.id), amount),
            (credit_note, amount),
        )
    }

    /// Records the refund of `amount` and allocates it to the credit note.
    pub fn refund(
        &mut self,
        client_id: RecordId,
        credit_note: Owner,
        amount: Money,
    ) -> Result<(), DomainError> {
        let rate = if amount.currency() == self.base {
            None
        } else {
            Some(quotation_of(amount.currency())?.refund)
        };
        let sequence = self.rows.refunds.len() as u64 + 1;
        let movement = Movement {
            client_id,
            amount,
            completeness: Completeness::Complete,
            rate,
        };
        let (row, recorded) = self.movement(HumanCode::new("RF", sequence)?, &movement)?;
        let refund = Owner::Refund(recorded.id);
        self.open_ledger(refund, amount, base_gross(&row, self.base))?;
        self.rows.refunds.push(row);
        self.settle(
            SettlementKind::RefundAllocation,
            client_id,
            (credit_note, amount),
            (refund, amount),
        )
    }

    /// One settlement with a leg on each of the two ledgers.
    fn settle(
        &mut self,
        kind: SettlementKind,
        client_id: RecordId,
        target: (Owner, Money),
        source: (Owner, Money),
    ) -> Result<(), DomainError> {
        let (id, created_at) = self.stamps.next()?;
        let target_share = self.post(id, LegRole::Target, target)?;
        let source_share = self.post(id, LegRole::Source, source)?;
        let difference = exact(settlement_difference(kind, target_share, source_share))?;
        let across = target.1.currency() != source.1.currency();
        let implied = across.then(|| exact(implied_rate(target.1, source.1)));
        self.rows.settlements.push(FinSettlementRow {
            id,
            kind: kind.code().to_owned(),
            client_id,
            effective_on: created_at.date(),
            base_currency: BASE_CURRENCY.to_owned(),
            difference_kind: difference.kind.code().to_owned(),
            difference_minor: difference
                .amount
                .ok()
                .flatten()
                .map(|amount| amount.minor()),
            implied_rate: implied.transpose()?,
            policy: SETTLEMENT_POLICY.to_owned(),
            reason: None,
            created_at,
        });
        Ok(())
    }

    /// Appends a leg to its ledger and returns its base share.
    fn post(
        &mut self,
        settlement_id: RecordId,
        role: LegRole,
        (owner, amount): (Owner, Money),
    ) -> Result<Option<Money>, DomainError> {
        let (id, _) = self.stamps.next()?;
        let (ledger, entries) = self
            .ledgers
            .get_mut(&owner.id())
            .ok_or(DomainError::InvalidValue)?;
        let share = exact(ledger.append(entries, amount))?;
        entries.push(LedgerEntry {
            amount,
            share,
            active: true,
        });
        self.rows.settlement_legs.push(FinSettlementLegRow {
            seq: entries.len() as u32,
            currency: amount.currency().code().as_str().to_owned(),
            amount_minor: amount.minor(),
            base_minor: share.map(|share| share.minor()),
            ..owner.leg(id, settlement_id, role)
        });
        Ok(share)
    }

    /// The rows, with the positions their ledgers and credit notes reached.
    pub fn close(mut self) -> FinanceRows {
        let ledgers = self.ledgers;
        let reached = |id| {
            ledgers
                .get(&id)
                .map_or(0, |(_, entries)| entries.len() as u32)
        };
        let mut credits = BTreeMap::<RecordId, u32>::new();
        for note in &mut self.rows.credit_notes {
            note.ledger_seq = reached(note.id);
            *credits.entry(note.invoice_id).or_default() += 1;
        }
        for invoice in &mut self.rows.invoices {
            invoice.ledger_seq = reached(invoice.id);
            invoice.credit_seq = credits.get(&invoice.id).copied().unwrap_or(0);
        }
        for movement in self.rows.payments.iter_mut().chain(&mut self.rows.refunds) {
            movement.ledger_seq = reached(movement.id);
        }
        self.rows
    }
}

fn base_gross(row: &FinCashRow, base: Currency) -> Option<Money> {
    row.base_gross_minor
        .map(|minor| Money::from_minor(base, minor))
}
