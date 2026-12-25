//! Payments and what they settle.

use std::collections::BTreeMap;

use wl_backend_api::ReviewReason;
use wl_domain::finance::codes::{Completeness, DifferenceKind, LegRole, SettlementKind};
use wl_domain::finance::{Ledger, LedgerEntry, LedgerSide, settlement_difference};
use wl_domain::{
    AllocationRow, CivilDate, CodeSet, FinCashRow, FinSettlementLegRow, FinSettlementRow, Money,
    PaymentRow, RecordId, cumulative_share,
};

use super::finance::{Evidence, Invoice, ORIGIN, Place};
use super::row::Row;
use super::{Converter, refused};
use crate::stage::{StageError, derive_id};

pub(super) const PAYMENT: &[&str] = &[
    "source_id",
    "client_source_id",
    "currency",
    "amount",
    "rate",
    "posted_base",
    "paid_on",
    "method",
    "reference",
    "notes",
];
pub(super) const LINK: &[&str] = &[
    "source_id",
    "payment_source_id",
    "invoice_source_id",
    "amount",
    "currency",
];

const ALLOCATION_POLICY: &str = "fin-alloc/1";

/// A payment while its links are read.
struct Cash {
    /// Its position in the payment rows.
    position: usize,
    id: RecordId,
    client: RecordId,
    amount: Money,
    base: Option<Money>,
    entries: Vec<LedgerEntry>,
}

/// A link whose payment is loaded, in the order it takes effect.
struct Due<'a> {
    paid_on: CivilDate,
    payment: &'a str,
    row: Row<'a>,
}

impl<'a> Converter<'a> {
    pub(super) fn payments(&mut self) -> Result<(), StageError> {
        let mut links: BTreeMap<&str, Vec<Row<'a>>> = BTreeMap::new();
        for row in self.rows("payment_link") {
            match row.reference("payment_source_id") {
                Some(payment) => links.entry(payment).or_default().push(row),
                None => self.review.leave_out(&row, ReviewReason::MissingReference),
            }
        }
        let mut cash: BTreeMap<&str, Cash> = BTreeMap::new();
        let mut due = Vec::new();
        for row in self.rows("payment") {
            let payment = row.staged.key.as_str();
            let mine = links.remove(payment).unwrap_or_default();
            let Some((client, amount, paid_on)) = self.payment_facts(&row, &mine) else {
                for link in &mine {
                    self.review.leave_out(link, ReviewReason::LinkNotLoaded);
                }
                continue;
            };
            if self.settles_only_read_only(&mine, client) {
                self.read_only_payment(&row, &mine, (client, amount, paid_on))?;
                continue;
            }
            let evidence = self.evidence(&row, amount);
            if evidence.base.is_none() {
                self.review.note(&row, ReviewReason::MissingRate);
            }
            cash.insert(
                payment,
                self.payment(&row, (client, amount, paid_on), evidence)?,
            );
            due.extend(mine.into_iter().map(|row| Due {
                paid_on,
                payment,
                row,
            }));
        }
        // What is left names a payment the source does not have.
        for row in links.into_values().flatten() {
            self.review.leave_out(&row, ReviewReason::MissingReference);
        }
        // Base shares follow the order in which the ledger was built; the sort
        // is stable, so links of one day keep the order of the source.
        due.sort_by_key(|link| link.paid_on);
        for link in &due {
            let Some(cash) = cash.get_mut(link.payment) else {
                continue;
            };
            if !self.settle(&link.row, cash, link.paid_on)? {
                self.review
                    .leave_out(&link.row, ReviewReason::LinkNotLoaded);
            }
        }
        self.phantom_settlements()?;
        for held in cash.values() {
            let seq = u32::try_from(held.entries.len()).map_err(refused)?;
            self.records.business.finance.payments[held.position].ledger_seq = seq;
        }
        self.close_invoices()
    }

    /// The client, amount and day of a payment that can be loaded. A source
    /// without a client column names it through the first invoice it settles.
    fn payment_facts(
        &mut self,
        row: &Row<'_>,
        links: &[Row<'_>],
    ) -> Option<(RecordId, Money, CivilDate)> {
        let named = self
            .client_of(row)
            .map(|client| (client.id, client.currency));
        let settled = links
            .iter()
            .find_map(|link| self.invoices.get(link.reference("invoice_source_id")?))
            .and_then(|invoice| Some((invoice.client, invoice.total?.currency())));
        let Some((client, fallback)) = named.or(settled) else {
            self.review.leave_out(row, ReviewReason::MissingReference);
            return None;
        };
        let currency = row.currency(&mut self.review).unwrap_or(fallback);
        let amount = row
            .money("amount", Some(currency), &mut self.review)
            .filter(|amount| amount.minor() > 0);
        let paid_on = row.date("paid_on", &mut self.review);
        let (Some(amount), Some(paid_on)) = (amount, paid_on) else {
            self.review.leave_out(row, ReviewReason::Incomplete);
            return None;
        };
        Some((client, amount, paid_on))
    }

    fn settles_only_read_only(&self, links: &[Row<'_>], client: RecordId) -> bool {
        !links.is_empty()
            && links.iter().all(|link| {
                link.reference("invoice_source_id")
                    .and_then(|key| self.invoices.get(key))
                    .is_some_and(|i| i.place == Place::ReadOnly && i.client == client)
            })
    }

    fn payment(
        &mut self,
        row: &Row<'_>,
        (client, amount, paid_on): (RecordId, Money, CivilDate),
        evidence: Evidence,
    ) -> Result<Cash, StageError> {
        let id = row.staged.id;
        let method = row.code("method").map(|method| {
            if !method.listed {
                self.review.keep(row, "method", ReviewReason::UnknownCode);
            }
            method.code
        });
        let currency = amount.currency();
        let payment = FinCashRow {
            id,
            code: self.codes.next("PM").map_err(refused)?,
            client_id: client,
            currency: currency.code().as_str().to_owned(),
            scale: currency.scale(),
            completeness: Completeness::Complete.code().to_owned(),
            gross_minor: Some(amount.minor()),
            observed_net_minor: None,
            base_currency: self.base.code().as_str().to_owned(),
            base_scale: self.base.scale(),
            base_gross_minor: evidence.base.map(Money::minor),
            fx_snapshot_id: self.rate_snapshot(id, currency, evidence.rate, paid_on),
            moved_on: paid_on,
            method,
            reference: row.owned("reference"),
            notes: row.owned("notes"),
            ledger_seq: 0,
            created_at: self.created(Some(paid_on)),
        };
        let payments = &mut self.records.business.finance.payments;
        payments.push(payment);
        Ok(Cash {
            position: payments.len() - 1,
            id,
            client,
            amount,
            base: evidence.base,
            entries: Vec::new(),
        })
    }

    /// A payment of read-only invoices is one itself. What that record cannot
    /// hold is kept.
    fn read_only_payment(
        &mut self,
        row: &Row<'_>,
        links: &[Row<'_>],
        (client_id, amount, paid_on): (RecordId, Money, CivilDate),
    ) -> Result<(), StageError> {
        let id = row.staged.id;
        for target in ["rate", "posted_base", "method", "reference", "notes"] {
            self.review.keep(row, target, ReviewReason::UnplacedColumn);
        }
        let created_at = self.created(Some(paid_on));
        self.records.legacy_payments.push(PaymentRow {
            id,
            code: self.codes.next("PM").map_err(refused)?,
            client_id,
            currency: amount.currency().code().as_str().to_owned(),
            amount_minor: amount.minor(),
            received_on: paid_on,
            fee_kind: None,
            fee_minor: None,
            created_at,
        });
        for link in links {
            let invoice = link
                .reference("invoice_source_id")
                .and_then(|key| self.invoices.get(key));
            let settled = link.money("amount", Some(amount.currency()), &mut self.review);
            let (Some(invoice), Some(settled)) = (invoice, settled) else {
                self.review.leave_out(link, ReviewReason::LinkNotLoaded);
                continue;
            };
            if settled.currency() != amount.currency() {
                self.review.leave_out(link, ReviewReason::LinkNotLoaded);
                continue;
            }
            self.records.legacy_allocations.push(AllocationRow {
                id: link.staged.id,
                payment_id: id,
                invoice_id: invoice.id,
                currency: settled.currency().code().as_str().to_owned(),
                amount_minor: settled.minor(),
                base_amount_minor: read_only_share(invoice, settled).map_or(0, Money::minor),
                created_at,
            });
        }
        Ok(())
    }

    /// Settles the invoice the link names with `cash`; false when it cannot.
    fn settle(
        &mut self,
        link: &Row<'_>,
        cash: &mut Cash,
        paid_on: CivilDate,
    ) -> Result<bool, StageError> {
        let amount = link.money("amount", Some(cash.amount.currency()), &mut self.review);
        let invoice = link
            .reference("invoice_source_id")
            .and_then(|key| self.invoices.get_mut(key))
            .filter(|invoice| invoice.client == cash.client);
        let (Some(amount), Some(invoice)) = (amount, invoice) else {
            return Ok(false);
        };
        let (Place::Posted(_), Some(total), Some(issue_on)) =
            (invoice.place, invoice.total, invoice.issue_on)
        else {
            return Ok(false);
        };
        // One amount cannot settle across two currencies.
        if amount.currency() != total.currency() || amount.currency() != cash.amount.currency() {
            return Ok(false);
        }
        let document = Ledger::new(LedgerSide::Document, total, invoice.base).map_err(refused)?;
        let paid = Ledger::new(LedgerSide::Cash, cash.amount, cash.base).map_err(refused)?;
        // Either refuses an amount beyond what is open.
        let (Ok(target), Ok(source)) = (
            document.append(&invoice.entries, amount),
            paid.append(&cash.entries, amount),
        ) else {
            return Ok(false);
        };
        for (entries, share) in [(&mut invoice.entries, target), (&mut cash.entries, source)] {
            entries.push(LedgerEntry {
                amount,
                share,
                active: true,
            });
        }
        let kind = SettlementKind::PaymentAllocation;
        let difference = settlement_difference(kind, target, source).map_err(refused)?;
        let settlement_id = link.staged.id;
        let effective_on = paid_on.max(issue_on);
        let leg = |role: LegRole, seq: usize, share: Option<Money>| {
            Ok::<_, StageError>(FinSettlementLegRow {
                id: derive_id(role.code(), &settlement_id.to_string()),
                settlement_id,
                role: role.code().to_owned(),
                invoice_id: (role == LegRole::Target).then_some(invoice.id),
                credit_note_id: None,
                payment_id: (role == LegRole::Source).then_some(cash.id),
                refund_id: None,
                seq: u32::try_from(seq).map_err(refused)?,
                currency: amount.currency().code().as_str().to_owned(),
                amount_minor: amount.minor(),
                base_minor: share.map(Money::minor),
            })
        };
        let legs = [
            leg(LegRole::Target, invoice.entries.len(), target)?,
            leg(LegRole::Source, cash.entries.len(), source)?,
        ];
        let finance = &mut self.records.business.finance;
        finance.settlement_legs.extend(legs);
        finance.settlements.push(FinSettlementRow {
            id: settlement_id,
            kind: kind.code().to_owned(),
            client_id: cash.client,
            effective_on,
            base_currency: self.base.code().as_str().to_owned(),
            difference_kind: difference.kind.code().to_owned(),
            difference_minor: difference.amount.ok().flatten().map(Money::minor),
            implied_rate: None,
            policy: ALLOCATION_POLICY.to_owned(),
            reason: None,
            created_at: self.at,
        });
        Ok(true)
    }

    /// The part of an invoice the source settled without a payment. It counts
    /// after the payments: only then is what it closes known.
    fn phantom_settlements(&mut self) -> Result<(), StageError> {
        for row in self.rows("invoice") {
            let Some(invoice) = self.invoices.get_mut(&row.staged.key) else {
                continue;
            };
            let (Place::Posted(_), Some(total), Some(issue_on)) =
                (invoice.place, invoice.total, invoice.issue_on)
            else {
                self.keep_adjustment(&row);
                continue;
            };
            let Some(posted) = row
                .money("adjust_total", Some(total.currency()), &mut self.review)
                .filter(|posted| posted.minor() != 0)
            else {
                continue;
            };
            let document =
                Ledger::new(LedgerSide::Document, total, invoice.base).map_err(refused)?;
            let share = document.append(&invoice.entries, posted);
            let (true, Ok(share)) = (posted.minor() > 0, share) else {
                self.review
                    .keep(&row, "adjust_total", ReviewReason::LinkNotLoaded);
                continue;
            };
            invoice.entries.push(LedgerEntry {
                amount: posted,
                share,
                active: true,
            });
            let kind = SettlementKind::LegacyPhantom;
            let id = derive_id("legacy_phantom", &invoice.id.to_string());
            let adjusted_on = row.date("adjusted_on", &mut self.review);
            let finance = &mut self.records.business.finance;
            finance.settlement_legs.push(FinSettlementLegRow {
                id: derive_id(LegRole::Target.code(), &id.to_string()),
                settlement_id: id,
                role: LegRole::Target.code().to_owned(),
                invoice_id: Some(invoice.id),
                credit_note_id: None,
                payment_id: None,
                refund_id: None,
                seq: u32::try_from(invoice.entries.len()).map_err(refused)?,
                currency: posted.currency().code().as_str().to_owned(),
                amount_minor: posted.minor(),
                base_minor: share.map(Money::minor),
            });
            finance.settlements.push(FinSettlementRow {
                id,
                kind: kind.code().to_owned(),
                client_id: invoice.client,
                effective_on: adjusted_on.map_or(issue_on, |on| on.max(issue_on)),
                base_currency: self.base.code().as_str().to_owned(),
                difference_kind: DifferenceKind::NoDifference.code().to_owned(),
                difference_minor: None,
                implied_rate: None,
                policy: ALLOCATION_POLICY.to_owned(),
                reason: Some(
                    row.owned("adjust_notes")
                        .unwrap_or_else(|| ORIGIN.to_owned()),
                ),
                created_at: self.at,
            });
        }
        Ok(())
    }

    /// An adjustment on an invoice that takes no settlement.
    fn keep_adjustment(&mut self, row: &Row<'_>) {
        let amount = row.decimal("adjust_total", &mut self.review);
        if amount.is_some_and(|amount| amount != "0") {
            self.review
                .keep(row, "adjust_total", ReviewReason::LinkNotLoaded);
        }
    }

    /// Writes the ledger positions, and notes an invoice marked paid that the
    /// payments of the source leave open.
    fn close_invoices(&mut self) -> Result<(), StageError> {
        for row in self.rows("invoice") {
            let Some(invoice) = self.invoices.get(&row.staged.key) else {
                continue;
            };
            let Place::Posted(position) = invoice.place else {
                continue;
            };
            let settled: i128 = (invoice.entries.iter())
                .map(|entry| i128::from(entry.amount.minor()))
                .sum();
            let open = invoice
                .total
                .is_some_and(|total| i128::from(total.minor()) > settled);
            let posted = row.money(
                "settled_total",
                invoice.total.map(Money::currency),
                &mut self.review,
            );
            let short = posted.is_some_and(|posted| i128::from(posted.minor()) > settled);
            if (invoice.marked_paid && open) || short {
                self.review.note(&row, ReviewReason::PaidWithoutPayment);
            }
            let seq = u32::try_from(invoice.entries.len()).map_err(refused)?;
            self.records.business.finance.invoices[position].ledger_seq = seq;
        }
        Ok(())
    }
}

/// The base value of a part of a read-only invoice, when it has one.
fn read_only_share(invoice: &Invoice, part: Money) -> Option<Money> {
    let (base, total) = (invoice.base?, invoice.total?);
    if part.currency() != total.currency() {
        return None;
    }
    let nothing = Money::zero(base.currency());
    cumulative_share(base, part.minor(), total.minor(), nothing).ok()
}
