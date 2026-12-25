//! Client accounts: what a client's documents and movements add up to on a
//! date (FR-43). Every figure is derived from posted rows and nothing is
//! stored.

use std::collections::BTreeMap;

use wl_backend_api::{
    AccountCounts, AccountEntry, AccountQuery, Amount, Availability, BackendError,
    ClientAccountView, CreditNoteQuery, CurrencyBalance, DocumentStatus, FinanceFlag, InvoiceQuery,
    OperationId, Page, PageRequest, RecordKind, RecordRef, Result, SettlementKindView,
    UnavailableReason,
};
use wl_domain::{CivilDate, CodeSet, Currency, InvoiceStatus, Money, UtcTimestamp};

use crate::query::Keyset;
use crate::runner::{Ctx, UseCase};
use crate::{
    AccessGate, BusinessStore, CashKind, CashRef, Fingerprinter, LedgerRef, ProfileLock,
    StoredCash, StoredClient, StoredCreditNote, StoredInvoice, WorkTx,
};

use super::cash;
use super::legacy;
use super::settlement::SettlementTx;
use super::views::{
    InvoiceAccount, amount, base_currency, created_position, currency, every, filtered_page,
    invoice_ref, ledger_at, legs, minor, number_text, posted_base, record_ref, status,
};

pub fn client_account<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &AccountQuery,
) -> Result<ClientAccountView> {
    run.read(OperationId::AccountGet, |tx, ctx| {
        Ok(statement(tx, ctx, query)?.view)
    })
}

pub fn account_activity<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &AccountQuery,
    page: &PageRequest,
) -> Result<Page<AccountEntry>> {
    let op = OperationId::AccountActivity;
    run.read(op, |tx, ctx| {
        let rows = statement(tx, ctx, query)?.entries;
        sorted_page(tx, op, page, &rows)
    })
}

/// One page of rows that are already in the order of their keys.
pub(crate) fn sorted_page<Tx, T: Clone>(
    tx: &mut Tx,
    op: OperationId,
    page: &PageRequest,
    rows: &[(Keyset, T)],
) -> Result<Page<T>> {
    filtered_page(
        tx,
        op,
        page,
        |_, after, limit| {
            Ok(rows
                .iter()
                .filter(|(at, _)| after.is_none_or(|last| (&at.key, at.id) > (&last.key, last.id)))
                .take(limit.into())
                .cloned()
                .collect())
        },
        |(at, _)| at.clone(),
        |_, (_, row)| Ok(Some(row)),
    )
}

/// A client's account on a date, with every entry in date order.
pub(crate) struct Statement {
    pub view: ClientAccountView,
    pub client: StoredClient,
    pub entries: Vec<(Keyset, AccountEntry)>,
}

/// What one currency of an account adds up to.
struct Sums {
    open: Money,
    overdue: Money,
    cash: Money,
    credit: Money,
    base_open: Money,
    base_credit: Money,
    complete: bool,
}

struct Account {
    as_of: CivilDate,
    base: Currency,
    sums: BTreeMap<String, Sums>,
    counts: AccountCounts,
    entries: Vec<(Keyset, AccountEntry)>,
    complete: bool,
}

/// The kinds of entry, in the order entries of one date are listed.
#[derive(Clone, Copy)]
enum Rank {
    Invoice,
    CreditNote,
    Payment,
    Refund,
    Adjustment,
}

impl Account {
    fn sums(&mut self, currency: Currency) -> &mut Sums {
        let base = self.base;
        self.sums
            .entry(currency.code().as_str().to_owned())
            .or_insert_with(|| Sums {
                open: Money::zero(currency),
                overdue: Money::zero(currency),
                cash: Money::zero(currency),
                credit: Money::zero(currency),
                base_open: Money::zero(base),
                base_credit: Money::zero(base),
                complete: true,
            })
    }

    fn list(&mut self, rank: Rank, at: UtcTimestamp, entry: AccountEntry) {
        let created = created_position(at, entry.record.id);
        let key = format!("{}|{}|{}", entry.date, rank as u8, created.key);
        self.entries.push((Keyset { key, ..created }, entry));
    }
}

pub(crate) fn statement(
    tx: &mut (impl SettlementTx + WorkTx),
    ctx: &Ctx,
    query: &AccountQuery,
) -> Result<Statement> {
    let client = tx.client(query.client)?.ok_or(BackendError::NotFound)?;
    let mut account = Account {
        as_of: query.as_of.unwrap_or(ctx.today),
        base: base_currency(tx)?,
        sums: BTreeMap::new(),
        counts: AccountCounts {
            invoices: 0,
            credit_notes: 0,
            payments: 0,
            refunds: 0,
            adjustments: 0,
        },
        entries: Vec::new(),
        complete: true,
    };
    add_invoices(tx, &mut account, query)?;
    add_credit_notes(tx, &mut account, query)?;
    add_cash(tx, &mut account, query)?;
    add_legacy(tx, &mut account, query)?;
    account
        .entries
        .sort_by(|(a, _), (b, _)| (&a.key, a.id).cmp(&(&b.key, b.id)));
    let complete = account.complete && account.sums.values().all(|sums| sums.complete);
    let balances = account
        .sums
        .into_iter()
        .map(|(currency, sums)| CurrencyBalance {
            currency,
            open_receivable: amount(sums.open),
            overdue: amount(sums.overdue),
            unallocated_cash: amount(sums.cash),
            unrefunded_credit: amount(sums.credit),
            base_open_receivable: amount(sums.base_open),
            base_unrefunded_credit: amount(sums.base_credit),
            complete: sums.complete,
        })
        .collect();
    Ok(Statement {
        view: ClientAccountView {
            client: query.client,
            base_currency: account.base.code().as_str().to_owned(),
            as_of: account.as_of,
            balances,
            counts: account.counts,
            complete,
        },
        client,
        entries: account.entries,
    })
}

fn available(money: Money) -> Availability<Amount> {
    Availability::Available(amount(money))
}

fn add_invoices(
    tx: &mut (impl SettlementTx + WorkTx),
    account: &mut Account,
    query: &AccountQuery,
) -> Result<()> {
    let filter = InvoiceQuery {
        client: Some(query.client),
        ..InvoiceQuery::default()
    };
    let invoices = every(
        tx,
        |tx, after, limit| tx.list_invoices(&filter, after, limit),
        |row: &StoredInvoice| created_position(row.created_at, row.id.0),
    )?;
    let as_of = account.as_of;
    for invoice in invoices {
        let Some(posting) = invoice.posting.as_ref() else {
            continue;
        };
        if posting.issue_on > as_of {
            continue;
        }
        let currency = currency(&invoice.currency)?;
        let voided = invoice.void.as_ref().is_some_and(|v| v.voided_on <= as_of);
        let mut open = None;
        if !voided {
            let balance = InvoiceAccount::read(tx, &invoice, as_of)?.balance(as_of)?;
            let ledger = balance.ledger;
            let base_open = ledger.base_remaining.ok_or(BackendError::DatasetDamaged)?;
            let sums = account.sums(currency);
            sums.open = sums.open.checked_add(ledger.open)?;
            sums.base_open = sums.base_open.checked_add(base_open)?;
            if balance.overdue {
                sums.overdue = sums.overdue.checked_add(ledger.open)?;
            }
            open = Some(amount(ledger.open));
        }
        account.counts.invoices += 1;
        let entry = AccountEntry {
            record: invoice_ref(&invoice),
            date: posting.issue_on,
            native: Availability::Available(minor(currency, posting.total_minor)),
            base: available(posted_base(posting)?),
            open,
            flags: Vec::new(),
        };
        account.list(Rank::Invoice, invoice.created_at, entry);
    }
    Ok(())
}

fn add_credit_notes(
    tx: &mut (impl SettlementTx + WorkTx),
    account: &mut Account,
    query: &AccountQuery,
) -> Result<()> {
    let filter = CreditNoteQuery {
        client: Some(query.client),
        status: None,
    };
    let notes = every(
        tx,
        |tx, after, limit| tx.list_credit_notes(&filter, after, limit),
        |row: &StoredCreditNote| created_position(row.created_at, row.id.0),
    )?;
    let as_of = account.as_of;
    for note in notes {
        let Some(posting) = note.posting.as_ref() else {
            continue;
        };
        if posting.issue_on > as_of || status(&note.status)? == DocumentStatus::Draft {
            continue;
        }
        let currency = currency(&note.currency)?;
        let total = Money::from_minor(currency, posting.total_minor);
        let voided = note.void.as_ref().is_some_and(|v| v.voided_on <= as_of);
        let mut open = None;
        if !voided {
            let legs = legs(tx, LedgerRef::CreditNote(note.id))?;
            let base_total = posted_base(posting)?;
            let ledger = ledger_at(total, account.base, Some(base_total), &legs, as_of)?;
            let base_open = ledger.base_remaining.ok_or(BackendError::DatasetDamaged)?;
            let sums = account.sums(currency);
            sums.credit = sums.credit.checked_add(ledger.open)?;
            sums.base_credit = sums.base_credit.checked_add(base_open)?;
            open = Some(amount(ledger.open));
        }
        account.counts.credit_notes += 1;
        let entry = AccountEntry {
            record: RecordRef {
                code: Some(note.code.as_str().to_owned()),
                number: number_text(Some(posting)),
                ..record_ref(RecordKind::CreditNote, note.id.0)
            },
            date: posting.issue_on,
            native: available(total),
            base: available(posted_base(posting)?),
            open,
            flags: Vec::new(),
        };
        account.list(Rank::CreditNote, note.created_at, entry);
    }
    Ok(())
}

fn add_cash(
    tx: &mut (impl SettlementTx + WorkTx),
    account: &mut Account,
    query: &AccountQuery,
) -> Result<()> {
    let filter = wl_backend_api::CashQuery {
        client: Some(query.client),
    };
    let as_of = account.as_of;
    for (kind, rank) in [
        (CashKind::Payment, Rank::Payment),
        (CashKind::Refund, Rank::Refund),
    ] {
        let movements = every(
            tx,
            |tx, after, limit| tx.list_cash(kind, &filter, after, limit),
            |row: &StoredCash| {
                let (CashRef::Payment(wl_backend_api::PaymentId(id))
                | CashRef::Refund(wl_backend_api::RefundId(id))) = row.movement;
                created_position(row.created_at, id)
            },
        )?;
        for row in movements {
            if row.date > as_of {
                continue;
            }
            match row.movement {
                CashRef::Payment(_) => account.counts.payments += 1,
                CashRef::Refund(_) => account.counts.refunds += 1,
            }
            let currency = currency(&row.currency)?;
            let gone = tx.cash_reversal_of(row.movement)?;
            let reversed = gone.is_some_and(|gone| gone.effective_on <= as_of);
            let value = row.gross_minor.or(row.observed_net_minor);
            let total = Money::from_minor(currency, value.ok_or(BackendError::DatasetDamaged)?);
            let base_total = row
                .base_gross_minor
                .map(|value| Money::from_minor(account.base, value));
            let owner = match row.movement {
                CashRef::Payment(id) => LedgerRef::Payment(id),
                CashRef::Refund(id) => LedgerRef::Refund(id),
            };
            let mut open = None;
            if !reversed {
                let legs = legs(tx, owner)?;
                let ledger = ledger_at(total, account.base, base_total, &legs, as_of)?;
                let sums = account.sums(currency);
                // A net-only movement has an unknown gross, so its currency
                // cannot be complete.
                sums.complete &= row.gross_minor.is_some();
                if kind == CashKind::Payment {
                    sums.cash = sums.cash.checked_add(ledger.open)?;
                }
                open = Some(amount(ledger.open));
            }
            let entry = AccountEntry {
                record: cash::reference(&row),
                date: row.date,
                native: available(total),
                base: base_total.map_or(
                    Availability::Unavailable(match row.gross_minor {
                        Some(_) => UnavailableReason::LegacyWithoutRate,
                        None => UnavailableReason::NetOnlyMovement,
                    }),
                    available,
                ),
                open,
                flags: match row.gross_minor {
                    Some(_) if row.base_gross_minor.is_none() => vec![FinanceFlag::MissingRate],
                    Some(_) => Vec::new(),
                    None => vec![FinanceFlag::IncompleteMovement],
                },
            };
            account.list(rank, row.created_at, entry);
        }
    }
    add_adjustments(tx, account, query)
}

/// The non-cash adjustments that the client's invoices carry.
fn add_adjustments(
    tx: &mut (impl SettlementTx + WorkTx),
    account: &mut Account,
    query: &AccountQuery,
) -> Result<()> {
    let adjustments = [
        SettlementKindView::WriteOff,
        SettlementKindView::Rounding,
        SettlementKindView::LegacyPhantom,
    ];
    let invoices: Vec<_> = account
        .entries
        .iter()
        .map(|(_, entry)| entry.record.clone())
        .filter(|record| record.kind == RecordKind::Invoice)
        .collect();
    for record in invoices {
        let owner = LedgerRef::Invoice(wl_backend_api::InvoiceId(record.id));
        for leg in legs(tx, owner)? {
            let kind = SettlementKindView::parse_code(&leg.kind);
            let kind = kind.ok_or(BackendError::NeedsReview)?;
            if !adjustments.contains(&kind) || leg.effective_on > account.as_of {
                continue;
            }
            let settlement = tx
                .settlement(leg.settlement)?
                .ok_or(BackendError::DatasetDamaged)?;
            if settlement.client != query.client {
                return Err(BackendError::DatasetDamaged);
            }
            let currency = currency(&leg.leg.currency)?;
            account.counts.adjustments += 1;
            let entry = AccountEntry {
                record: record_ref(RecordKind::Settlement, leg.settlement.0),
                date: leg.effective_on,
                native: Availability::Available(minor(currency, leg.leg.amount_minor)),
                base: leg.leg.base_minor.map_or(
                    Availability::Unavailable(UnavailableReason::NotApplicable),
                    |base| Availability::Available(minor(account.base, base)),
                ),
                open: None,
                flags: Vec::new(),
            };
            account.list(Rank::Adjustment, settlement.created_at, entry);
        }
    }
    Ok(())
}

/// Legacy records are listed and counted, never added to a balance: the account
/// is incomplete while one of them is still open or lacks a rate.
fn add_legacy(
    tx: &mut (impl SettlementTx + WorkTx),
    account: &mut Account,
    query: &AccountQuery,
) -> Result<()> {
    let client = Some(query.client);
    let invoices = every(
        tx,
        |tx, after, limit| tx.list_legacy_invoices(client, after, limit),
        |row| created_position(row.created_at, row.id.0),
    )?;
    for row in invoices {
        let status = InvoiceStatus::parse_code(&row.status);
        if row.issue_on > account.as_of || status == Some(InvoiceStatus::Draft) {
            continue;
        }
        account.counts.invoices += 1;
        let view = legacy::entry_amounts(tx, &row)?;
        account.complete &=
            status == Some(InvoiceStatus::Paid) || status == Some(InvoiceStatus::Void);
        account.complete &= !view.flags.contains(&FinanceFlag::MissingRate);
        let entry = AccountEntry {
            record: legacy::invoice_ref(&row),
            date: row.issue_on,
            native: view.native,
            base: view.base,
            open: None,
            flags: view.flags,
        };
        account.list(Rank::Invoice, row.created_at, entry);
    }
    let payments = every(
        tx,
        |tx, after, limit| tx.list_legacy_payments(client, after, limit),
        |row| created_position(row.created_at, row.id.0),
    )?;
    for row in payments {
        if row.received_on > account.as_of {
            continue;
        }
        account.counts.payments += 1;
        let view = legacy::payment_view(tx, &row)?;
        // A legacy payment stores no rate, so only one in the base currency has
        // a base value.
        let local = row.currency == account.base.code().as_str();
        account.complete &= local;
        let base = if local {
            view.amount.clone()
        } else {
            Availability::Unavailable(UnavailableReason::LegacyWithoutRate)
        };
        let entry = AccountEntry {
            record: legacy::payment_ref(&row),
            date: row.received_on,
            native: view.amount,
            base,
            open: None,
            flags: view.flags,
        };
        account.list(Rank::Payment, row.created_at, entry);
    }
    Ok(())
}
