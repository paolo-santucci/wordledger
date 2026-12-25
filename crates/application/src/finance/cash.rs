//! Payments, refunds and their fees, and the reversal of a movement recorded in
//! error.

use wl_backend_api::{
    AllocationInput, Availability, BackendError, CashAmounts, CashKind as KindView, CashPreview,
    CashQuery, CashReversalPreview, CashRow, CashView, ConsequenceCode, Execution, FeeInput,
    FeeView, FieldId, Fields, FinanceFlag, FinancialPreview, IdempotencyKey, LegacyPaymentId,
    NewCashMovement, OperationId, Outcome, Page, PageRequest, PaymentId, RecordKind, RecordRef,
    RefundId, Result, Reversal, ReversalView, RuleViolation, SettlementPreview, UnavailableReason,
};
use wl_domain::finance::codes::Completeness;
use wl_domain::{CodeSet, Currency, HumanCode, Money, RecordId};

use crate::query::Keyset;
use crate::revision::expose;
use crate::runner::{Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, BusinessStore, CashKind, CashRef, CashTx, CodeSeries, Fingerprinter, LedgerRef,
    ProfileLock, StoredCash, StoredCashReversal, StoredFee, StoredLedger, StoredLegacyPayment,
    StoredRateSnapshot, StoredSettlement,
};

use super::invoices::consequence;
use super::legacy;
use super::rates::{self, known_currency};
use super::settlement::{
    Account, Book, SettlementTx, account_of, allocations, bump, document_subject, documents,
    ledger_of, open_amount, planned_records, positive, post, preview, stored_view,
};
use super::views::{
    Changed, amount, base_currency, check_notes, check_reason, created_position, currency,
    filtered_page, minor, record_ref, snapshot_view, subject,
};

// Stored movements.

/// The stored row of a movement. A schema-3 payment is evidence only.
pub(crate) fn stored(tx: &mut impl SettlementTx, movement: CashRef) -> Result<StoredCash> {
    let row = match movement {
        CashRef::Payment(id) => match tx.payment(id)? {
            None if tx.legacy_payment(LegacyPaymentId(id.0))?.is_some() => {
                return Err(BackendError::Rule(RuleViolation::LegacyReadOnly));
            }
            row => row,
        },
        CashRef::Refund(id) => tx.refund(id)?,
    };
    row.ok_or(BackendError::NotFound)
}

fn record_of(movement: CashRef) -> (RecordKind, RecordId) {
    match movement {
        CashRef::Payment(id) => (RecordKind::Payment, id.0),
        CashRef::Refund(id) => (RecordKind::Refund, id.0),
    }
}

pub(crate) fn reference(row: &StoredCash) -> RecordRef {
    let (kind, id) = record_of(row.movement);
    RecordRef {
        code: Some(row.code.as_str().to_owned()),
        ..record_ref(kind, id)
    }
}

// Views.

/// What is left of a movement, and what its row is read with.
struct Facts<'a> {
    reference: RecordRef,
    fee: Option<&'a StoredFee>,
    unallocated: Money,
    reversed: bool,
}

fn net_amount(row: &StoredCash, fee: Option<&StoredFee>) -> Result<Money> {
    let native = currency(&row.currency)?;
    let Some(gross) = row.gross_minor else {
        let observed = row.observed_net_minor.ok_or(BackendError::DatasetDamaged)?;
        return Ok(Money::from_minor(native, observed));
    };
    let gross = Money::from_minor(native, gross);
    // A fee in another currency is reported apart, never mixed in.
    let Some(fee) = fee.filter(|fee| fee.currency == row.currency) else {
        return Ok(gross);
    };
    let fee = Money::from_minor(native, fee.amount_minor);
    Ok(match row.movement {
        CashRef::Payment(_) => gross.checked_sub(fee)?,
        CashRef::Refund(_) => gross.checked_add(fee)?,
    })
}

/// An amount that a net-only movement does not know.
fn known(currency: Currency, value: Option<i64>) -> Availability<wl_backend_api::Amount> {
    match value {
        Some(value) => Availability::Available(minor(currency, value)),
        None => Availability::Unavailable(UnavailableReason::NetOnlyMovement),
    }
}

fn row_view(tx: &mut impl SettlementTx, row: &StoredCash, facts: Facts<'_>) -> Result<CashRow> {
    let native = currency(&row.currency)?;
    let fee = facts
        .fee
        .map(|fee| Ok::<_, BackendError>(minor(currency(&fee.currency)?, fee.amount_minor)))
        .transpose()?;
    Ok(CashRow {
        id: facts.reference,
        kind: match row.movement {
            CashRef::Payment(_) => KindView::Payment,
            CashRef::Refund(_) => KindView::Refund,
        },
        client: row.client,
        currency: row.currency.clone(),
        date: row.date,
        gross: known(native, row.gross_minor),
        fee,
        net: Availability::Available(amount(net_amount(row, facts.fee)?)),
        unallocated: amount(facts.unallocated),
        reversed: facts.reversed,
        flags: match row.gross_minor {
            Some(_) if row.base_gross_minor.is_none() => vec![FinanceFlag::MissingRate],
            Some(_) => Vec::new(),
            None => vec![FinanceFlag::IncompleteMovement],
        },
        revision: expose(tx.epoch()?, row.revision)?,
    })
}

fn base_gross(row: &StoredCash) -> Result<Availability<wl_backend_api::Amount>> {
    // Only an imported gross amount has no base value: its source gave no rate.
    if row.gross_minor.is_some() && row.base_gross_minor.is_none() {
        return Ok(Availability::Unavailable(
            UnavailableReason::LegacyWithoutRate,
        ));
    }
    Ok(known(currency(&row.base_currency)?, row.base_gross_minor))
}

fn fee_view(fee: &StoredFee, rate: Option<&StoredRateSnapshot>) -> Result<FeeView> {
    Ok(FeeView {
        amount: minor(currency(&fee.currency)?, fee.amount_minor),
        base: minor(currency(&fee.base_currency)?, fee.base_minor),
        rate: rate.map(snapshot_view).transpose()?,
        fee_on: fee.fee_on,
    })
}

/// A recorded movement with the settlements proposed for it.
pub(crate) fn recorded_preview(
    tx: &mut impl SettlementTx,
    row: &StoredCash,
    settlements: SettlementPreview,
) -> Result<CashPreview> {
    let movement = stored_row(tx, row)?.0;
    Ok(CashPreview {
        movement,
        base_gross: base_gross(row)?,
        fee: stored_fee(tx, row.movement)?,
        settlements,
    })
}

fn stored_fee(tx: &mut impl SettlementTx, movement: CashRef) -> Result<Option<FeeView>> {
    tx.fee_of(movement)?
        .map(|fee| {
            let rate = fee
                .fx_snapshot
                .map(|id| tx.snapshot(id)?.ok_or(BackendError::DatasetDamaged))
                .transpose()?;
            fee_view(&fee, rate.as_ref())
        })
        .transpose()
}

/// The row of a stored movement, with its ledger.
fn stored_row(tx: &mut impl SettlementTx, row: &StoredCash) -> Result<(CashRow, Account)> {
    let account = account_of(tx, ledger_of(row.movement))?;
    let fee = tx.fee_of(row.movement)?;
    let facts = Facts {
        reference: reference(row),
        fee: fee.as_ref(),
        unallocated: open_amount(&account.ledger)?,
        reversed: tx.cash_reversal_of(row.movement)?.is_some(),
    };
    Ok((row_view(tx, row, facts)?, account))
}

fn view(tx: &mut impl SettlementTx, row: &StoredCash) -> Result<CashView> {
    let (summary, account) = stored_row(tx, row)?;
    let fee = stored_fee(tx, row.movement)?;
    let settlements = account
        .ledger
        .legs
        .iter()
        .map(|leg| stored_view(tx, leg.settlement))
        .collect::<Result<_>>()?;
    let reversal = tx
        .cash_reversal_of(row.movement)?
        .map(|reversal| ReversalView {
            effective_on: reversal.effective_on,
            reason: reversal.reason,
            at: reversal.created_at,
        });
    let observed = row
        .observed_net_minor
        .map(|value| Ok::<_, BackendError>(minor(currency(&row.currency)?, value)))
        .transpose()?;
    Ok(CashView {
        row: summary,
        code: row.code.as_str().to_owned(),
        base_gross: base_gross(row)?,
        rate: account.rate,
        fee,
        observed_net: observed,
        method: row.method.clone(),
        reference: row.reference.clone(),
        notes: row.notes.clone(),
        settlements,
        reversal,
    })
}

// Lists.

fn list<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    kind: CashKind,
    query: &CashQuery,
    page: &PageRequest,
) -> Result<Page<CashRow>> {
    run.read(op, |tx, _| {
        filtered_page(
            tx,
            op,
            page,
            |tx, after, limit| listed(tx, kind, query, after, limit),
            Listed::position,
            |tx, listed| {
                Ok(Some(match listed {
                    Listed::New(row) => stored_row(tx, &row)?.0,
                    Listed::Legacy(row) => legacy::payment_row(tx, &row)?,
                }))
            },
        )
    })
}

/// A movement of either schema, in the order of one list.
enum Listed {
    New(Box<StoredCash>),
    Legacy(Box<StoredLegacyPayment>),
}

impl Listed {
    fn position(&self) -> Keyset {
        match self {
            Self::New(row) => created_position(row.created_at, record_of(row.movement).1),
            Self::Legacy(row) => created_position(row.created_at, row.id.0),
        }
    }
}

/// The next `limit` movements after `after`; schema 3 holds payments only.
fn listed(
    tx: &mut impl SettlementTx,
    kind: CashKind,
    query: &CashQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<Listed>> {
    let new = tx.list_cash(kind, query, after, limit)?;
    let legacy = match kind {
        CashKind::Payment => tx.list_legacy_payments(query.client, after, limit)?,
        CashKind::Refund => Vec::new(),
    };
    let mut rows: Vec<_> = new
        .into_iter()
        .map(|row| Listed::New(Box::new(row)))
        .chain(legacy.into_iter().map(|row| Listed::Legacy(Box::new(row))))
        .collect();
    rows.sort_by_cached_key(|row| {
        let at = row.position();
        (at.key, at.id)
    });
    rows.truncate(limit.into());
    Ok(rows)
}

pub fn list_payments<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &CashQuery,
    page: &PageRequest,
) -> Result<Page<CashRow>> {
    list(
        run,
        OperationId::PaymentList,
        CashKind::Payment,
        query,
        page,
    )
}

pub fn list_refunds<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &CashQuery,
    page: &PageRequest,
) -> Result<Page<CashRow>> {
    list(run, OperationId::RefundList, CashKind::Refund, query, page)
}

pub fn payment<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: PaymentId,
) -> Result<CashView> {
    run.read(OperationId::PaymentGet, |tx, _| {
        let row = tx.payment(id)?.ok_or(BackendError::NotFound)?;
        view(tx, &row)
    })
}

pub fn refund<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: RefundId,
) -> Result<CashView> {
    run.read(OperationId::RefundGet, |tx, _| {
        let row = tx.refund(id)?.ok_or(BackendError::NotFound)?;
        view(tx, &row)
    })
}

// Recording.

struct Fee {
    row: StoredFee,
    rate: Option<StoredRateSnapshot>,
}

/// A movement as it would be recorded now, with its allocations.
pub(crate) struct Movement {
    /// Its code is a placeholder until it is recorded.
    cash: StoredCash,
    rate: Option<StoredRateSnapshot>,
    fee: Option<Fee>,
    book: Book,
    drafts: Vec<StoredSettlement>,
}

impl Movement {
    /// `more` are allocations proposed on top of those of the request.
    pub(crate) fn of(
        tx: &mut impl SettlementTx,
        ctx: &Ctx,
        kind: CashKind,
        request: &NewCashMovement,
        more: &[AllocationInput],
    ) -> Result<Self> {
        let id = ctx.ids.next_id();
        let movement = match kind {
            CashKind::Payment => CashRef::Payment(PaymentId(id)),
            CashKind::Refund => CashRef::Refund(RefundId(id)),
        };
        let (cash, rate) = priced(tx, ctx, movement, request)?;
        let fee = request
            .fee
            .as_ref()
            .map(|fee| priced_fee(tx, ctx, &cash, fee))
            .transpose()?;
        let mut book = Book::default();
        book.open(proposed_account(&cash, rate.as_ref())?);
        let inputs: Vec<_> = request.allocations.iter().chain(more).collect();
        let drafts = allocations(tx, ctx, &mut book, &cash, inputs.into_iter())?;
        Ok(Self {
            cash,
            rate,
            fee,
            book,
            drafts,
        })
    }

    pub(crate) fn settlements(
        &self,
        tx: &mut impl SettlementTx,
        ctx: &Ctx,
    ) -> Result<SettlementPreview> {
        let owner = ledger_of(self.cash.movement);
        let total = self.book.get(owner)?.ledger.total_minor;
        let before = Money::from_minor(currency(&self.cash.currency)?, total);
        preview(tx, ctx, &self.book, &self.drafts, Some((owner, before)))
    }

    /// The documents this movement would change.
    pub(crate) fn documents(&self) -> Vec<LedgerRef> {
        documents(&self.drafts)
    }

    /// The movement as it would be recorded.
    pub(crate) fn preview(&self, tx: &mut impl SettlementTx, ctx: &Ctx) -> Result<CashPreview> {
        let owner = ledger_of(self.cash.movement);
        let fee = self.fee.as_ref();
        let facts = Facts {
            reference: self.book.get(owner)?.reference.clone(),
            fee: fee.map(|fee| &fee.row),
            unallocated: self.book.open_amount(owner)?,
            reversed: false,
        };
        Ok(CashPreview {
            movement: row_view(tx, &self.cash, facts)?,
            base_gross: base_gross(&self.cash)?,
            fee: fee
                .map(|fee| fee_view(&fee.row, fee.rate.as_ref()))
                .transpose()?,
            settlements: self.settlements(tx, ctx)?,
        })
    }

    fn plan(&self, tx: &mut impl SettlementTx, ctx: &Ctx) -> Result<PlanBody> {
        let preview = self.preview(tx, ctx)?;
        let changed = self.documents();
        let mut consequences = vec![consequence(ConsequenceCode::MovementRecorded, 1)?];
        if !changed.is_empty() {
            consequences.push(consequence(ConsequenceCode::BalanceChanged, changed.len())?);
        }
        Ok(PlanBody {
            affected: planned_records(tx, &changed)?,
            consequences,
            financial: Some(FinancialPreview::Cash(Box::new(preview))),
            provisional: Vec::new(),
        })
    }

    pub(crate) fn commit(
        mut self,
        tx: &mut impl SettlementTx,
        ctx: &Ctx,
    ) -> Result<Changed<CashView>> {
        let (kind, id) = record_of(self.cash.movement);
        let series = match self.cash.movement {
            CashRef::Payment(_) => CodeSeries::Payment,
            CashRef::Refund(_) => CodeSeries::Refund,
        };
        self.cash.code = tx.allocate_code(series, ctx.now, ctx.actor)?;
        let audit_seq = ctx.audit_operation(tx, subject(kind, id))?;
        if let Some(rate) = &self.rate {
            tx.insert_snapshot(rate)?;
        }
        match self.cash.movement {
            CashRef::Payment(_) => tx.insert_payment(&self.cash)?,
            CashRef::Refund(_) => tx.insert_refund(&self.cash)?,
        }
        if let Some(fee) = &self.fee {
            if let Some(rate) = &fee.rate {
                tx.insert_snapshot(rate)?;
            }
            tx.insert_fee(&fee.row)?;
        }
        let changed = documents(&self.drafts);
        let mut affected = Vec::new();
        for row in self.drafts {
            let settlement = post(tx, ctx, audit_seq, row)?;
            affected.push(subject(RecordKind::Settlement, settlement.0));
        }
        for document in changed {
            bump(tx, document)?;
            affected.push(document_subject(document));
        }
        let row = stored(tx, self.cash.movement)?;
        let mut done = Changed::new(view(tx, &row)?, kind, id);
        done.affected = affected;
        Ok(done)
    }
}

fn proposed_account(cash: &StoredCash, rate: Option<&StoredRateSnapshot>) -> Result<Account> {
    let (kind, _) = record_of(cash.movement);
    let total = cash.gross_minor.or(cash.observed_net_minor);
    Ok(Account {
        reference: record_ref(kind, RecordId::from_bytes([0; 16])),
        rate: rate.map(snapshot_view).transpose()?,
        ledger: StoredLedger {
            owner: ledger_of(cash.movement),
            currency: cash.currency.clone(),
            base_currency: cash.base_currency.clone(),
            total_minor: total.ok_or(BackendError::DatasetDamaged)?,
            base_total_minor: cash.base_gross_minor,
            legs: Vec::new(),
        },
    })
}

/// The row of a requested movement and the snapshot of its rate.
fn priced(
    tx: &mut impl SettlementTx,
    ctx: &Ctx,
    movement: CashRef,
    request: &NewCashMovement,
) -> Result<(StoredCash, Option<StoredRateSnapshot>)> {
    if tx.client(request.client)?.is_none() {
        return Err(BackendError::NotFound);
    }
    let native = known_currency(&request.currency)?;
    let base = base_currency(tx)?;
    let (completeness, text) = match &request.amounts {
        CashAmounts::Gross(text) => (Completeness::Complete, text),
        CashAmounts::NetOnly(text) => (Completeness::NetOnly, text),
    };
    let value = positive(FieldId::CashAmounts, native, text)?;
    let complete = completeness == Completeness::Complete;
    let entered = rates::entered(tx, FieldId::CashRate, native, base, request.rate.as_ref())?;
    // Only a gross amount has a base value, and a foreign one needs a rate.
    let base_value = match (complete, &entered) {
        (false, _) => None,
        (true, _) if native == base => Some(value),
        (true, Some((rate, _))) => Some(wl_domain::finance::to_base(value, rate)?),
        (true, None) => return Err(BackendError::Rule(RuleViolation::RateRequired)),
    };
    check_notes(FieldId::CashMethod, request.method.as_deref())?;
    check_notes(FieldId::CashReference, request.reference.as_deref())?;
    check_notes(FieldId::CashNotes, request.notes.as_deref())?;
    let rate = entered.map(|entered| rates::snapshot_row(ctx.ids.next_id(), entered, ctx.now));
    let row = StoredCash {
        movement,
        code: HumanCode::new("PM", 1)?,
        client: request.client,
        currency: native.code().as_str().to_owned(),
        scale: native.scale(),
        completeness: completeness.code().to_owned(),
        gross_minor: complete.then(|| value.minor()),
        observed_net_minor: (!complete).then(|| value.minor()),
        base_currency: base.code().as_str().to_owned(),
        base_scale: base.scale(),
        base_gross_minor: base_value.map(Money::minor),
        fx_snapshot: rate.as_ref().map(|rate| rate.id),
        date: request.date,
        method: request.method.clone(),
        reference: request.reference.clone(),
        notes: request.notes.clone(),
        ledger_seq: 0,
        created_at: ctx.now,
        revision: 0,
    };
    Ok((row, rate))
}

fn priced_fee(
    tx: &mut impl SettlementTx,
    ctx: &Ctx,
    cash: &StoredCash,
    input: &FeeInput,
) -> Result<Fee> {
    if cash.gross_minor.is_none() {
        return Err(BackendError::Rule(RuleViolation::NetOnlyNotAllowed));
    }
    let native = known_currency(&input.currency)?;
    let base = currency(&cash.base_currency)?;
    let value = positive(FieldId::CashFee, native, &input.amount)?;
    let entered = rates::entered(tx, FieldId::CashFee, native, base, input.rate.as_ref())?;
    let base_value = wl_domain::finance::base_amount(value, base, entered.as_ref().map(|e| &e.0))?;
    let rate = entered.map(|entered| rates::snapshot_row(ctx.ids.next_id(), entered, ctx.now));
    Ok(Fee {
        row: StoredFee {
            id: ctx.ids.next_id(),
            movement: cash.movement,
            currency: native.code().as_str().to_owned(),
            scale: native.scale(),
            amount_minor: value.minor(),
            base_currency: cash.base_currency.clone(),
            base_minor: base_value.minor(),
            fx_snapshot: rate.as_ref().map(|rate| rate.id),
            fee_on: input.fee_on,
            created_at: ctx.now,
        },
        rate,
    })
}

fn record<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    kind: CashKind,
    request: &NewCashMovement,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<CashView>> {
    let outcome = run.sensitive_keyed(
        op,
        &request.fields(),
        key,
        execution,
        request,
        |tx, ctx| Movement::of(tx, ctx, kind, request, &[])?.plan(tx, ctx),
        |tx, ctx| Movement::of(tx, ctx, kind, request, &[])?.commit(tx, ctx),
        |tx, ids| {
            let id = *ids.first().ok_or(BackendError::DatasetDamaged)?;
            let movement = match kind {
                CashKind::Payment => CashRef::Payment(PaymentId(id)),
                CashKind::Refund => CashRef::Refund(RefundId(id)),
            };
            let row = stored(tx, movement)?;
            Ok(Changed::new(view(tx, &row)?, record_of(movement).0, id))
        },
    )?;
    Ok(applied(outcome))
}

fn applied(outcome: Outcome<Changed<CashView>>) -> Outcome<CashView> {
    match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(changed.view),
    }
}

pub fn record_payment<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewCashMovement,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<CashView>> {
    let op = OperationId::PaymentRecord;
    record(run, op, CashKind::Payment, request, key, execution)
}

pub fn record_refund<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewCashMovement,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<CashView>> {
    let op = OperationId::RefundRecord;
    record(run, op, CashKind::Refund, request, key, execution)
}

// Reversal.

/// The stored movement a reversal may take out of the cash totals.
fn reversible(
    tx: &mut impl SettlementTx,
    movement: CashRef,
    rev: i64,
    request: &Reversal,
) -> Result<StoredCash> {
    let row = stored(tx, movement)?;
    if expose(tx.epoch()?, row.revision)? != rev {
        return Err(BackendError::Conflict);
    }
    if tx.cash_reversal_of(movement)?.is_some() {
        return Err(BackendError::Rule(RuleViolation::AlreadyReversed));
    }
    check_reason(FieldId::ReversalReason, &request.reason)?;
    if request.effective_on < row.date {
        return Err(BackendError::Rule(RuleViolation::ReversalBeforePosting));
    }
    let ledger = tx
        .ledger(ledger_of(movement))?
        .ok_or(BackendError::DatasetDamaged)?;
    if ledger.legs.iter().any(|leg| leg.reversal.is_none()) {
        return Err(BackendError::Rule(RuleViolation::ActiveAllocations));
    }
    Ok(row)
}

fn reverse<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    movement: CashRef,
    rev: i64,
    request: &Reversal,
    execution: Execution,
) -> Result<Outcome<CashView>> {
    let (kind, id) = record_of(movement);
    let outcome = run.sensitive(
        op,
        &request.fields(),
        execution,
        &(id, rev, request),
        |tx, _| {
            let row = reversible(tx, movement, rev, request)?;
            let (summary, _) = stored_row(tx, &row)?;
            Ok(PlanBody {
                affected: planned_records(tx, &[ledger_of(movement)])?,
                consequences: vec![consequence(ConsequenceCode::MovementReversed, 1)?],
                financial: Some(FinancialPreview::CashReversal(CashReversalPreview {
                    movement: summary,
                    excluded_from: request.effective_on,
                })),
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            reversible(tx, movement, rev, request)?;
            let audit_seq = ctx.audit_operation(tx, subject(kind, id))?;
            tx.insert_cash_reversal(&StoredCashReversal {
                id: ctx.ids.next_id(),
                movement,
                reason: request.reason.clone(),
                effective_on: request.effective_on,
                created_at: ctx.now,
                audit_seq,
            })?;
            bump(tx, ledger_of(movement))?;
            let row = stored(tx, movement)?;
            Ok(Changed::new(view(tx, &row)?, kind, id))
        },
    )?;
    Ok(applied(outcome))
}

pub fn reverse_payment<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: PaymentId,
    rev: i64,
    request: &Reversal,
    execution: Execution,
) -> Result<Outcome<CashView>> {
    let op = OperationId::PaymentReverse;
    reverse(run, op, CashRef::Payment(id), rev, request, execution)
}

pub fn reverse_refund<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: RefundId,
    rev: i64,
    request: &Reversal,
    execution: Execution,
) -> Result<Outcome<CashView>> {
    let op = OperationId::RefundReverse;
    reverse(run, op, CashRef::Refund(id), rev, request, execution)
}
