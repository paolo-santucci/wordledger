//! Allocations, adjustments and reversals (ALG-5, ALG-6, ALG-7). A plan, a
//! simulation and a posting build the same rows with the same code; only a
//! posting writes them.

use wl_backend_api::{
    AdjustmentKind, AllocationInput, Amount, Availability, BackendError, BalanceChange, CashSource,
    ClientId, ConsequenceCode, DifferenceKind, DocumentStatus, DocumentTarget, Execution, FieldId,
    FieldReason, Fields, FinancialPreview, IdempotencyKey, LegRole, LegView, NewAdjustment,
    OperationId, Outcome, PaymentId, PlannedRecord, RateSnapshotView, RecordKind, RecordRef,
    RefundId, Result, Reversal, ReversalView, RuleViolation, SettlementId, SettlementKindView,
    SettlementPreview, SettlementProposal, SettlementView, ShareAdjustmentView, UnavailableReason,
};
use wl_domain::finance::codes::ReversalCause;
use wl_domain::finance::{Ledger, LedgerSide, cash_amount, implied_rate, settlement_difference};
use wl_domain::{CivilDate, CodeSet, Currency, Money, RecordId};

use crate::revision::expose;
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, AuditSeq, AuditSubject, BusinessStore, BusinessTx, CashKind, CashRef, CashTx,
    CreditTx, CrmTx, Fingerprinter, InvoiceTx, LedgerRef, LedgerTx, LegacyFinanceTx, ProfileLock,
    RateTx, SettingsTx, StoredCash, StoredLedger, StoredLedgerLeg, StoredLeg, StoredReversal,
    StoredSettlement, StoredShareAdjustment,
};

use super::cash::{self, Movement};
use super::credits::{self, reverse_rows, settlement_subjects};
use super::invoices::{consequence, missing};
use super::rates::refused_number;
use super::views::{
    ALLOCATION_POLICY, InvoiceAccount, amount, balance_view, check_reason, currency,
    current_entries, invalid, invoice_ref, leg_role, minor, number_text, posted_rate, record_ref,
    refundability, share, snapshot_view, status, subject,
};

/// The most allocations one request may carry.
const MAX_ALLOCATIONS: usize = 50;
/// The identifier of a row that is planned and not stored.
fn unstored() -> RecordId {
    RecordId::from_bytes([0; 16])
}

/// Every port a settlement use case reaches.
pub(crate) trait SettlementTx:
    BusinessTx
    + CrmTx
    + InvoiceTx
    + CreditTx
    + CashTx
    + LedgerTx
    + RateTx
    + LegacyFinanceTx
    + SettingsTx
{
}

impl<T> SettlementTx for T where
    T: BusinessTx
        + CrmTx
        + InvoiceTx
        + CreditTx
        + CashTx
        + LedgerTx
        + RateTx
        + LegacyFinanceTx
        + SettingsTx
{
}

// Ledgers in memory.

/// The ledger of one record with how views name it.
pub(crate) struct Account {
    pub reference: RecordRef,
    pub rate: Option<RateSnapshotView>,
    pub ledger: StoredLedger,
}

/// The ledgers a request touches, extended as its rows are planned.
#[derive(Default)]
pub(crate) struct Book(Vec<Account>);

impl Book {
    pub(crate) fn open(&mut self, account: Account) {
        self.0.push(account);
    }

    fn find(&self, owner: LedgerRef) -> Option<&Account> {
        self.0.iter().find(|account| account.ledger.owner == owner)
    }

    pub(crate) fn get(&self, owner: LedgerRef) -> Result<&Account> {
        self.find(owner).ok_or(BackendError::DatasetDamaged)
    }

    pub(crate) fn load(&mut self, tx: &mut impl SettlementTx, owner: LedgerRef) -> Result<()> {
        if self.find(owner).is_none() {
            let account = account_of(tx, owner)?;
            self.open(account);
        }
        Ok(())
    }

    fn append(&mut self, row: &StoredSettlement) {
        for leg in &row.legs {
            let owned = self.0.iter_mut().find(|a| a.ledger.owner == leg.record);
            if let Some(account) = owned {
                account.ledger.legs.push(StoredLedgerLeg {
                    leg: leg.clone(),
                    settlement: row.id,
                    kind: row.kind.clone(),
                    effective_on: row.effective_on,
                    reversal: None,
                    adjustments: Vec::new(),
                });
            }
        }
    }

    /// Marks what a reversal would do to the loaded ledgers.
    fn reverse(&mut self, reversal: &StoredReversal, adjustments: &[StoredShareAdjustment]) {
        let legs = self.0.iter_mut().flat_map(|a| &mut a.ledger.legs);
        for leg in legs {
            if leg.settlement == reversal.settlement {
                leg.reversal = Some(reversal.clone());
            }
            let own = adjustments.iter().filter(|row| row.leg == leg.leg.id);
            leg.adjustments.extend(own.cloned());
        }
    }

    /// What no active leg of `owner` consumes.
    pub(crate) fn open_amount(&self, owner: LedgerRef) -> Result<Money> {
        let ledger = &self.get(owner)?.ledger;
        open_amount(ledger)
    }
}

/// What no active leg of `ledger` consumes.
pub(crate) fn open_amount(ledger: &StoredLedger) -> Result<Money> {
    let native = currency(&ledger.currency)?;
    let active = ledger.legs.iter().filter(|leg| leg.reversal.is_none());
    let consumed = Money::checked_sum(
        native,
        active.map(|leg| Money::from_minor(native, leg.leg.amount_minor)),
    )?;
    Ok(Money::from_minor(native, ledger.total_minor).checked_sub(consumed)?)
}

pub(crate) fn account_of(tx: &mut impl SettlementTx, owner: LedgerRef) -> Result<Account> {
    let (reference, rate) = match owner {
        LedgerRef::Invoice(id) => {
            let invoice = tx.invoice(id)?.ok_or(BackendError::DatasetDamaged)?;
            let rate = match &invoice.posting {
                Some(posting) => posted_rate(tx, posting)?,
                None => None,
            };
            (invoice_ref(&invoice), rate)
        }
        LedgerRef::CreditNote(id) => {
            let note = tx.credit_note(id)?.ok_or(BackendError::DatasetDamaged)?;
            let rate = match &note.posting {
                Some(posting) => posted_rate(tx, posting)?,
                None => None,
            };
            let reference = RecordRef {
                code: Some(note.code.as_str().to_owned()),
                number: number_text(note.posting.as_ref()),
                ..record_ref(RecordKind::CreditNote, id.0)
            };
            (reference, rate)
        }
        LedgerRef::Payment(id) => movement_facts(tx, CashRef::Payment(id))?,
        LedgerRef::Refund(id) => movement_facts(tx, CashRef::Refund(id))?,
    };
    Ok(Account {
        reference,
        rate,
        ledger: tx.ledger(owner)?.ok_or(BackendError::DatasetDamaged)?,
    })
}

fn movement_facts(
    tx: &mut impl SettlementTx,
    movement: CashRef,
) -> Result<(RecordRef, Option<RateSnapshotView>)> {
    let row = cash::stored(tx, movement)?;
    let rate = row
        .fx_snapshot
        .map(|id| {
            let snapshot = tx.snapshot(id)?.ok_or(BackendError::DatasetDamaged)?;
            snapshot_view(&snapshot)
        })
        .transpose()?;
    Ok((cash::reference(&row), rate))
}

pub(crate) fn ledger_of(movement: CashRef) -> LedgerRef {
    match movement {
        CashRef::Payment(id) => LedgerRef::Payment(id),
        CashRef::Refund(id) => LedgerRef::Refund(id),
    }
}

// Records a settlement changes.

/// A record as a plan lists it and a write bumps it.
struct RecordState {
    kind: RecordKind,
    id: RecordId,
    code: String,
    revision: i64,
}

fn state_of(tx: &mut impl SettlementTx, owner: LedgerRef) -> Result<RecordState> {
    let (kind, id, code, revision) = match owner {
        LedgerRef::Invoice(id) => {
            let row = tx.invoice(id)?.ok_or(BackendError::DatasetDamaged)?;
            (RecordKind::Invoice, id.0, row.code, row.revision)
        }
        LedgerRef::CreditNote(id) => {
            let row = tx.credit_note(id)?.ok_or(BackendError::DatasetDamaged)?;
            (RecordKind::CreditNote, id.0, row.code, row.revision)
        }
        LedgerRef::Payment(id) => {
            let row = cash::stored(tx, CashRef::Payment(id))?;
            (RecordKind::Payment, id.0, row.code, row.revision)
        }
        LedgerRef::Refund(id) => {
            let row = cash::stored(tx, CashRef::Refund(id))?;
            (RecordKind::Refund, id.0, row.code, row.revision)
        }
    };
    Ok(RecordState {
        kind,
        id,
        code: code.as_str().to_owned(),
        revision,
    })
}

pub(crate) fn planned_records(
    tx: &mut impl SettlementTx,
    owners: &[LedgerRef],
) -> Result<Vec<PlannedRecord>> {
    let epoch = tx.epoch()?;
    owners
        .iter()
        .map(|owner| {
            let state = state_of(tx, *owner)?;
            Ok(PlannedRecord {
                kind: state.kind,
                id: state.id,
                code: Some(state.code),
                revision: expose(epoch, state.revision)?,
            })
        })
        .collect()
}

pub(crate) fn bump(tx: &mut impl SettlementTx, owner: LedgerRef) -> Result<()> {
    let revision = state_of(tx, owner)?.revision;
    let bumped = match owner {
        LedgerRef::Invoice(id) => tx.bump_invoice(id, revision)?,
        LedgerRef::CreditNote(id) => tx.bump_credit(id, revision)?,
        LedgerRef::Payment(id) => tx.bump_cash(CashRef::Payment(id), revision)?,
        LedgerRef::Refund(id) => tx.bump_cash(CashRef::Refund(id), revision)?,
    };
    if bumped {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

/// The documents the planned rows settle, each once.
pub(crate) fn documents(drafts: &[StoredSettlement]) -> Vec<LedgerRef> {
    let mut owners = Vec::new();
    for leg in drafts.iter().flat_map(|row| &row.legs) {
        let document = matches!(leg.record, LedgerRef::Invoice(_) | LedgerRef::CreditNote(_));
        if document && !owners.contains(&leg.record) {
            owners.push(leg.record);
        }
    }
    owners
}

pub(crate) fn document_subject(owner: LedgerRef) -> AuditSubject {
    match owner {
        LedgerRef::Invoice(id) => subject(RecordKind::Invoice, id.0),
        LedgerRef::CreditNote(id) => subject(RecordKind::CreditNote, id.0),
        LedgerRef::Payment(id) => subject(RecordKind::Payment, id.0),
        LedgerRef::Refund(id) => subject(RecordKind::Refund, id.0),
    }
}

// Planning rows.

/// An issued document as an allocation reads it.
struct Document {
    owner: LedgerRef,
    client: ClientId,
    currency: Currency,
    issue_on: CivilDate,
    /// The refundable part of a credit note.
    refundable_minor: Option<i64>,
}

fn require_issued(stored: &str) -> Result<()> {
    let rule = match status(stored)? {
        DocumentStatus::Issued => return Ok(()),
        DocumentStatus::Draft => RuleViolation::DocumentNotIssued,
        DocumentStatus::Void => RuleViolation::DocumentVoid,
    };
    Err(BackendError::Rule(rule))
}

fn document(tx: &mut impl SettlementTx, target: DocumentTarget) -> Result<Document> {
    let (owner, client, code, status, posting, refundable_minor) = match target {
        DocumentTarget::Invoice(id) => {
            let Some(row) = tx.invoice(id)? else {
                return Err(missing(tx, id)?);
            };
            let owner = LedgerRef::Invoice(id);
            (
                owner,
                row.client,
                row.currency,
                row.status,
                row.posting,
                None,
            )
        }
        DocumentTarget::CreditNote(id) => {
            let row = tx.credit_note(id)?.ok_or(BackendError::NotFound)?;
            let owner = LedgerRef::CreditNote(id);
            let refundable = row.split.map(|split| split.refundable_minor);
            (
                owner,
                row.client,
                row.currency,
                row.status,
                row.posting,
                refundable,
            )
        }
    };
    require_issued(&status)?;
    Ok(Document {
        owner,
        client,
        currency: currency(&code)?,
        issue_on: posting.ok_or(BackendError::DatasetDamaged)?.issue_on,
        refundable_minor,
    })
}

pub(crate) fn positive(field: FieldId, currency: Currency, text: &str) -> Result<Money> {
    let value = Money::parse(currency, text).map_err(|error| refused_number(field, error))?;
    if value.minor() <= 0 {
        return Err(invalid(field, FieldReason::NotPositive));
    }
    Ok(value)
}

/// The amounts and date of one allocation.
struct Terms {
    document_amount: Money,
    cash_amount: Money,
    effective_on: CivilDate,
}

fn terms(input: &AllocationInput, document: &Document, cash: &StoredCash) -> Result<Terms> {
    if cash.client != document.client {
        return Err(BackendError::Rule(RuleViolation::ClientMismatch));
    }
    let cash_currency = currency(&cash.currency)?;
    let refund = matches!(cash.movement, CashRef::Refund(_));
    // A net-only refund settles only what its owner confirms.
    if refund && cash.gross_minor.is_none() && input.cash_amount.is_none() {
        return Err(BackendError::Rule(RuleViolation::NetOnlyNotAllowed));
    }
    let document_amount = positive(
        FieldId::AllocationDocumentAmount,
        document.currency,
        &input.document_amount,
    )?;
    let entered = input
        .cash_amount
        .as_deref()
        .map(|text| positive(FieldId::AllocationCashAmount, cash_currency, text))
        .transpose()?;
    let earliest = cash.date.max(document.issue_on);
    let effective_on = input.effective_on.unwrap_or(earliest);
    if effective_on < earliest {
        return Err(BackendError::Rule(RuleViolation::AllocationBeforePosting));
    }
    Ok(Terms {
        document_amount,
        cash_amount: cash_amount(document_amount, cash_currency, entered)?,
        effective_on,
    })
}

/// The share a new leg of `value` takes on a loaded ledger, and the leg.
fn leg(book: &Book, owner: LedgerRef, role: LegRole, value: Money) -> Result<StoredLeg> {
    let ledger = &book.get(owner)?.ledger;
    let native = currency(&ledger.currency)?;
    let base = currency(&ledger.base_currency)?;
    let side = match owner {
        LedgerRef::Invoice(_) | LedgerRef::CreditNote(_) => LedgerSide::Document,
        LedgerRef::Payment(_) | LedgerRef::Refund(_) => LedgerSide::Cash,
    };
    let taken = Ledger::new(
        side,
        Money::from_minor(native, ledger.total_minor),
        ledger
            .base_total_minor
            .map(|total| Money::from_minor(base, total)),
    )?
    .append(&current_entries(&ledger.legs, native, base)?, value)?;
    let last = ledger.legs.iter().map(|leg| leg.leg.seq).max();
    Ok(StoredLeg {
        id: unstored(),
        role: role.code().to_owned(),
        record: owner,
        seq: last.unwrap_or(0) + 1,
        currency: ledger.currency.clone(),
        amount_minor: value.minor(),
        base_minor: taken.map(Money::minor),
    })
}

struct Proposal<'a> {
    kind: SettlementKindView,
    client: ClientId,
    effective_on: CivilDate,
    reason: Option<&'a str>,
    implied_rate: Option<String>,
    legs: Vec<StoredLeg>,
}

/// The settlement row of planned legs, added to the loaded ledgers.
fn draft(book: &mut Book, ctx: &Ctx, proposal: Proposal<'_>) -> Result<StoredSettlement> {
    let first = proposal.legs.first().ok_or(BackendError::DatasetDamaged)?;
    let base = book.get(first.record)?.ledger.base_currency.clone();
    let base_currency = currency(&base)?;
    let share_of = |role: LegRole| {
        let leg = proposal.legs.iter().find(|leg| leg.role == role.code());
        leg.and_then(|leg| leg.base_minor)
            .map(|value| Money::from_minor(base_currency, value))
    };
    let difference = settlement_difference(
        proposal.kind,
        share_of(LegRole::Target),
        share_of(LegRole::Source),
    )?;
    let row = StoredSettlement {
        id: SettlementId(unstored()),
        kind: proposal.kind.code().to_owned(),
        client: proposal.client,
        effective_on: proposal.effective_on,
        base_currency: base,
        difference_kind: difference.kind.code().to_owned(),
        difference_minor: difference.amount.ok().flatten().map(Money::minor),
        implied_rate: proposal.implied_rate,
        policy: ALLOCATION_POLICY.to_owned(),
        reason: proposal.reason.map(str::to_owned),
        created_at: ctx.now,
        audit_seq: AuditSeq(0),
        legs: proposal.legs,
    };
    book.append(&row);
    Ok(row)
}

/// Plans the allocation of a movement to one document. The ledger of the
/// movement is already in `book`.
fn allocation(
    tx: &mut impl SettlementTx,
    ctx: &Ctx,
    book: &mut Book,
    movement: &StoredCash,
    input: &AllocationInput,
) -> Result<StoredSettlement> {
    let (kind, fits) = match movement.movement {
        CashRef::Payment(_) => (
            SettlementKindView::PaymentAllocation,
            matches!(input.document, DocumentTarget::Invoice(_)),
        ),
        CashRef::Refund(_) => (
            SettlementKindView::RefundAllocation,
            matches!(input.document, DocumentTarget::CreditNote(_)),
        ),
    };
    if !fits {
        return Err(invalid(FieldId::AllocationDocument, FieldReason::Malformed));
    }
    let document = document(tx, input.document)?;
    let terms = terms(input, &document, movement)?;
    book.load(tx, document.owner)?;
    require_refundable(book, &document, terms.document_amount)?;
    let cross = terms.document_amount.currency() != terms.cash_amount.currency();
    let implied = cross
        .then(|| implied_rate(terms.document_amount, terms.cash_amount))
        .transpose()?;
    let legs = vec![
        leg(book, document.owner, LegRole::Target, terms.document_amount)?,
        leg(
            book,
            ledger_of(movement.movement),
            LegRole::Source,
            terms.cash_amount,
        )?,
    ];
    let proposal = Proposal {
        kind,
        client: movement.client,
        effective_on: terms.effective_on,
        reason: None,
        implied_rate: implied.map(|rate| rate.to_canonical_string()),
        legs,
    };
    draft(book, ctx, proposal)
}

/// A refund takes no more than what its credit note still owes. The ledger
/// alone would not tell, as it also holds the reduction.
fn require_refundable(book: &Book, document: &Document, value: Money) -> Result<()> {
    let Some(refundable) = document.refundable_minor else {
        return Ok(());
    };
    let legs = &book.get(document.owner)?.ledger.legs;
    let refunds = legs.iter().filter(|leg| {
        leg.kind == SettlementKindView::RefundAllocation.code() && leg.reversal.is_none()
    });
    let refunded = Money::checked_sum(
        document.currency,
        refunds.map(|leg| Money::from_minor(document.currency, leg.leg.amount_minor)),
    )?;
    let unrefunded = Money::from_minor(document.currency, refundable).checked_sub(refunded)?;
    if value.minor() > unrefunded.minor() {
        return Err(BackendError::Rule(RuleViolation::RefundExceedsCredit));
    }
    Ok(())
}

/// Plans every allocation of a request, in order.
pub(crate) fn allocations<'a>(
    tx: &mut impl SettlementTx,
    ctx: &Ctx,
    book: &mut Book,
    movement: &StoredCash,
    inputs: impl ExactSizeIterator<Item = &'a AllocationInput>,
) -> Result<Vec<StoredSettlement>> {
    if inputs.len() > MAX_ALLOCATIONS {
        return Err(invalid(FieldId::CashAllocations, FieldReason::OutOfRange));
    }
    inputs
        .map(|input| allocation(tx, ctx, book, movement, input))
        .collect()
}

/// Writes a planned row, giving it and its legs their identifiers and places.
pub(crate) fn post(
    tx: &mut impl LedgerTx,
    ctx: &Ctx,
    audit_seq: AuditSeq,
    mut row: StoredSettlement,
) -> Result<SettlementId> {
    row.id = SettlementId(ctx.ids.next_id());
    post_as(tx, ctx, audit_seq, row)
}

/// As [`post`], for a row whose identifier is already chosen.
fn post_as(
    tx: &mut impl LedgerTx,
    ctx: &Ctx,
    audit_seq: AuditSeq,
    mut row: StoredSettlement,
) -> Result<SettlementId> {
    row.audit_seq = audit_seq;
    for leg in &mut row.legs {
        leg.id = ctx.ids.next_id();
        leg.seq = tx.next_seq(leg.record)?;
    }
    tx.insert_settlement(&row)?;
    Ok(row.id)
}

// Views.

fn difference_reason(kind: SettlementKindView) -> UnavailableReason {
    use SettlementKindView as K;
    match kind {
        K::PaymentAllocation | K::RefundAllocation | K::CreditReduction => {
            UnavailableReason::NetOnlyMovement
        }
        K::WriteOff | K::Rounding | K::LegacyPhantom => UnavailableReason::NotApplicable,
    }
}

fn difference(
    base: Currency,
    kind: SettlementKindView,
    value: Option<i64>,
) -> Availability<Amount> {
    match value {
        Some(value) => Availability::Available(minor(base, value)),
        None => Availability::Unavailable(difference_reason(kind)),
    }
}

fn kind_of(stored: &str) -> Result<SettlementKindView> {
    SettlementKindView::parse_code(stored).ok_or(BackendError::NeedsReview)
}

/// The leg of a settlement as its loaded ledger holds it.
fn entry<'a>(book: &'a Book, leg: &StoredLeg) -> Result<&'a StoredLedgerLeg> {
    let legs = &book.get(leg.record)?.ledger.legs;
    legs.iter()
        .find(|entry| entry.leg.seq == leg.seq)
        .ok_or(BackendError::DatasetDamaged)
}

fn leg_view(book: &Book, base: Currency, leg: &StoredLeg) -> Result<LegView> {
    let native = currency(&leg.currency)?;
    let entry = entry(book, leg)?;
    let effective = leg.base_minor.map(|posted| {
        let deltas = entry.adjustments.iter().map(|row| row.base_delta_minor);
        posted + deltas.sum::<i64>()
    });
    Ok(LegView {
        role: leg_role(&leg.role)?,
        record: book.get(leg.record)?.reference.clone(),
        seq: u32::try_from(leg.seq).map_err(|_| BackendError::DatasetDamaged)?,
        amount: minor(native, leg.amount_minor),
        posted_share: share(base, leg.base_minor),
        effective_share: share(base, effective),
    })
}

/// The share adjustments that `row` received and those its reversal caused.
fn adjustments(
    book: &Book,
    base: Currency,
    row: &StoredSettlement,
) -> Result<Vec<ShareAdjustmentView>> {
    let mut views = Vec::new();
    for leg in &row.legs {
        let entries = &book.get(leg.record)?.ledger.legs;
        for entry in entries {
            for adjustment in &entry.adjustments {
                let cause = entries
                    .iter()
                    .find(|other| {
                        let reversal = other.reversal.as_ref();
                        reversal.is_some_and(|reversal| reversal.id == adjustment.reversal)
                    })
                    .ok_or(BackendError::DatasetDamaged)?
                    .settlement;
                if entry.settlement != row.id && cause != row.id {
                    continue;
                }
                views.push(ShareAdjustmentView {
                    leg: leg_role(&entry.leg.role)?,
                    settlement: entry.settlement,
                    base_delta: minor(base, adjustment.base_delta_minor),
                    difference_delta: difference(
                        base,
                        kind_of(&entry.kind)?,
                        adjustment.difference_delta_minor,
                    ),
                    effective_on: adjustment.effective_on,
                    cause,
                });
            }
        }
    }
    Ok(views)
}

/// A settlement over loaded ledgers; `id` is `None` for a planned one.
fn view(book: &Book, row: &StoredSettlement, id: Option<SettlementId>) -> Result<SettlementView> {
    let base = currency(&row.base_currency)?;
    let kind = kind_of(&row.kind)?;
    let mut ordered: Vec<&StoredLeg> = row.legs.iter().collect();
    ordered.sort_by_key(|leg| leg.role != LegRole::Target.code());
    let mut legs = Vec::with_capacity(ordered.len());
    let mut rates = Vec::new();
    let mut reversal = None;
    let mut deltas = 0;
    for leg in ordered {
        legs.push(leg_view(book, base, leg)?);
        rates.extend(book.get(leg.record)?.rate.clone());
        let entry = entry(book, leg)?;
        reversal = entry.reversal.as_ref().map(|reversal| ReversalView {
            effective_on: reversal.effective_on,
            reason: reversal.reason.clone(),
            at: reversal.created_at,
        });
        let own = entry.adjustments.iter();
        deltas += own
            .filter_map(|row| row.difference_delta_minor)
            .sum::<i64>();
    }
    let difference_kind =
        DifferenceKind::parse_code(&row.difference_kind).ok_or(BackendError::NeedsReview)?;
    let effective = row.difference_minor.map(|posted| posted + deltas);
    Ok(SettlementView {
        id,
        kind,
        client: row.client,
        effective_on: row.effective_on,
        legs,
        difference_kind,
        posted_difference: difference(base, kind, row.difference_minor),
        effective_difference: difference(base, kind, effective),
        implied_rate: row.implied_rate.clone(),
        rates,
        policy: row.policy.clone(),
        reason: row.reason.clone(),
        reversal,
        adjustments: adjustments(book, base, row)?,
    })
}

pub(crate) fn stored_view(tx: &mut impl SettlementTx, id: SettlementId) -> Result<SettlementView> {
    let row = tx.settlement(id)?.ok_or(BackendError::NotFound)?;
    let mut book = Book::default();
    for leg in &row.legs {
        book.load(tx, leg.record)?;
    }
    view(&book, &row, Some(id))
}

// Previews.

/// Reads the staged ledgers instead of the stored ones, and keeps what a
/// reversal would write instead of writing it.
struct Staged<'a, T> {
    tx: &'a mut T,
    book: Option<&'a Book>,
    adjustments: Vec<StoredShareAdjustment>,
}

impl<T: LedgerTx> LedgerTx for Staged<'_, T> {
    fn ledger(&mut self, owner: LedgerRef) -> Result<Option<StoredLedger>> {
        match self.book.and_then(|book| book.find(owner)) {
            Some(account) => Ok(Some(account.ledger.clone())),
            None => self.tx.ledger(owner),
        }
    }
    fn settlement(&mut self, id: SettlementId) -> Result<Option<StoredSettlement>> {
        self.tx.settlement(id)
    }
    fn next_seq(&mut self, _: LedgerRef) -> Result<i64> {
        Err(BackendError::Storage)
    }
    fn insert_settlement(&mut self, _: &StoredSettlement) -> Result<()> {
        Err(BackendError::Storage)
    }
    fn insert_reversal(&mut self, _: &StoredReversal) -> Result<()> {
        Ok(())
    }
    fn insert_share_adjustments(&mut self, rows: &[StoredShareAdjustment]) -> Result<()> {
        self.adjustments.extend_from_slice(rows);
        Ok(())
    }
}

/// The balance of each invoice the loaded ledgers change, before and after.
fn balance_changes(
    tx: &mut impl SettlementTx,
    book: &Book,
    as_of: CivilDate,
) -> Result<Vec<BalanceChange>> {
    let mut invoices = Vec::new();
    for account in &book.0 {
        let invoice = match account.ledger.owner {
            LedgerRef::Invoice(id) => id,
            LedgerRef::CreditNote(id) => {
                let note = tx.credit_note(id)?.ok_or(BackendError::DatasetDamaged)?;
                note.invoice
            }
            LedgerRef::Payment(_) | LedgerRef::Refund(_) => continue,
        };
        if !invoices.contains(&invoice) {
            invoices.push(invoice);
        }
    }
    invoices
        .into_iter()
        .map(|id| {
            let invoice = tx.invoice(id)?.ok_or(BackendError::DatasetDamaged)?;
            let before = InvoiceAccount::read(tx, &invoice, as_of)?.balance(as_of)?;
            let mut after = InvoiceAccount::read(tx, &invoice, as_of)?;
            if let Some(account) = book.find(LedgerRef::Invoice(id)) {
                after.legs = account.ledger.legs.clone();
            }
            after.credits.clear();
            for note in tx.credits_of_invoice(id)? {
                let active = status(&note.status)? == DocumentStatus::Issued
                    && note
                        .posting
                        .as_ref()
                        .is_some_and(|posting| posting.issue_on <= as_of);
                if active {
                    let mut staged = Staged {
                        tx: &mut *tx,
                        book: Some(book),
                        adjustments: Vec::new(),
                    };
                    after
                        .credits
                        .extend(refundability(&mut staged, &note, as_of)?);
                }
            }
            Ok(BalanceChange {
                record: invoice_ref(&invoice),
                before: balance_view(&before, as_of)?,
                after: balance_view(&after.balance(as_of)?, as_of)?,
            })
        })
        .collect()
}

/// What planned allocations and adjustments would post. `movement` is the
/// cash ledger they draw on, with its unallocated amount before them.
pub(crate) fn preview(
    tx: &mut impl SettlementTx,
    ctx: &Ctx,
    book: &Book,
    drafts: &[StoredSettlement],
    movement: Option<(LedgerRef, Money)>,
) -> Result<SettlementPreview> {
    let latest = drafts.iter().map(|row| row.effective_on).max();
    let as_of = latest.map_or(ctx.today, |date| date.max(ctx.today));
    Ok(SettlementPreview {
        settlements: drafts
            .iter()
            .map(|row| view(book, row, None))
            .collect::<Result<_>>()?,
        adjustments: Vec::new(),
        balances: balance_changes(tx, book, as_of)?,
        unallocated_before: movement.map(|(_, before)| amount(before)),
        unallocated_after: movement
            .map(|(owner, _)| book.open_amount(owner).map(amount))
            .transpose()?,
    })
}

fn balance_count(rows: usize) -> Result<Vec<wl_backend_api::Consequence>> {
    if rows == 0 {
        return Ok(Vec::new());
    }
    Ok(vec![consequence(ConsequenceCode::BalanceChanged, rows)?])
}

// Allocation of a recorded movement.

/// The allocation of a stored movement as it would happen now.
pub(crate) struct Allocation {
    movement: StoredCash,
    book: Book,
    drafts: Vec<StoredSettlement>,
    before: Money,
}

impl Allocation {
    pub(crate) fn prepare<'a>(
        tx: &mut impl SettlementTx,
        ctx: &Ctx,
        movement: CashRef,
        inputs: impl ExactSizeIterator<Item = &'a AllocationInput>,
    ) -> Result<Self> {
        let movement = cash::stored(tx, movement)?;
        if tx.cash_reversal_of(movement.movement)?.is_some() {
            return Err(BackendError::Rule(RuleViolation::AlreadyReversed));
        }
        if inputs.len() == 0 {
            return Err(invalid(FieldId::CashAllocations, FieldReason::Required));
        }
        let owner = ledger_of(movement.movement);
        let mut book = Book::default();
        book.load(tx, owner)?;
        let before = book.open_amount(owner)?;
        let drafts = allocations(tx, ctx, &mut book, &movement, inputs)?;
        Ok(Self {
            movement,
            book,
            drafts,
            before,
        })
    }

    pub(crate) fn preview(
        &self,
        tx: &mut impl SettlementTx,
        ctx: &Ctx,
    ) -> Result<SettlementPreview> {
        let movement = (ledger_of(self.movement.movement), self.before);
        preview(tx, ctx, &self.book, &self.drafts, Some(movement))
    }

    /// The movement and the documents the posting would change.
    pub(crate) fn records(&self) -> Vec<LedgerRef> {
        let mut records = vec![ledger_of(self.movement.movement)];
        records.extend(documents(&self.drafts));
        records
    }

    /// Posts the planned settlements and bumps every record they change.
    pub(crate) fn post(self, tx: &mut impl SettlementTx, ctx: &Ctx) -> Result<Posted> {
        let owner = ledger_of(self.movement.movement);
        let movement_subject = document_subject(owner);
        let audit_seq = ctx.audit_operation(tx, movement_subject)?;
        let changed = documents(&self.drafts);
        let mut ids = Vec::with_capacity(self.drafts.len());
        for row in self.drafts {
            ids.push(post(tx, ctx, audit_seq, row)?);
        }
        for record in changed.iter().copied().chain([owner]) {
            bump(tx, record)?;
        }
        Ok(Posted {
            views: views_of(tx, &ids)?,
            movement: movement_subject,
            documents: changed.into_iter().map(document_subject).collect(),
        })
    }
}

fn require_revision(tx: &mut impl SettlementTx, owner: LedgerRef, rev: i64) -> Result<()> {
    let stored = state_of(tx, owner)?.revision;
    if expose(tx.epoch()?, stored)? != rev {
        return Err(BackendError::Conflict);
    }
    Ok(())
}

/// The settlements one request posted.
pub(crate) struct Posted {
    views: Vec<SettlementView>,
    movement: AuditSubject,
    documents: Vec<AuditSubject>,
}

impl Audited for Posted {
    fn subject(&self) -> AuditSubject {
        self.movement
    }

    fn result_ids(&self) -> Vec<RecordId> {
        let ids = self.views.iter().filter_map(|view| view.id);
        ids.map(|id| id.0).collect()
    }

    fn also_affected(&self) -> Vec<AuditSubject> {
        let settlements = self.result_ids().into_iter();
        settlements
            .map(|id| subject(RecordKind::Settlement, id))
            .chain(self.documents.iter().copied())
            .collect()
    }
}

fn allocate<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    movement: CashRef,
    rev: i64,
    request: &[AllocationInput],
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<Vec<SettlementView>>> {
    let owner = ledger_of(movement);
    let movement_subject = document_subject(owner);
    let outcome = run.sensitive_keyed(
        op,
        &request.fields(),
        key,
        execution,
        &(movement_subject.id, rev, request),
        |tx, ctx| {
            require_revision(tx, owner, rev)?;
            let allocation = Allocation::prepare(tx, ctx, movement, request.iter())?;
            let affected = allocation.records();
            Ok(PlanBody {
                affected: planned_records(tx, &affected)?,
                consequences: balance_count(affected.len() - 1)?,
                financial: Some(FinancialPreview::Settlement(allocation.preview(tx, ctx)?)),
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            require_revision(tx, owner, rev)?;
            Allocation::prepare(tx, ctx, movement, request.iter())?.post(tx, ctx)
        },
        |tx, ids| {
            let ids: Vec<_> = ids.iter().copied().map(SettlementId).collect();
            Ok(Posted {
                views: views_of(tx, &ids)?,
                movement: movement_subject,
                documents: Vec::new(),
            })
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(posted) => Outcome::Applied(posted.views),
    })
}

fn views_of(tx: &mut impl SettlementTx, ids: &[SettlementId]) -> Result<Vec<SettlementView>> {
    ids.iter().map(|id| stored_view(tx, *id)).collect()
}

pub fn allocate_payment<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: PaymentId,
    rev: i64,
    request: &[AllocationInput],
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<Vec<SettlementView>>> {
    let op = OperationId::PaymentAllocate;
    allocate(run, op, CashRef::Payment(id), rev, request, key, execution)
}

pub fn allocate_refund<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: RefundId,
    rev: i64,
    request: &[AllocationInput],
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<Vec<SettlementView>>> {
    let op = OperationId::RefundAllocate;
    allocate(run, op, CashRef::Refund(id), rev, request, key, execution)
}

pub fn get<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: SettlementId,
) -> Result<SettlementView> {
    run.read(OperationId::SettlementGet, |tx, _| stored_view(tx, id))
}

// Adjustments.

/// A non-cash reduction of an invoice as it would happen now.
struct Adjustment {
    book: Book,
    drafts: Vec<StoredSettlement>,
}

impl Adjustment {
    fn prepare(tx: &mut impl SettlementTx, ctx: &Ctx, request: &NewAdjustment) -> Result<Self> {
        let document = document(tx, DocumentTarget::Invoice(request.invoice))?;
        check_reason(FieldId::AdjustmentReason, &request.reason)?;
        let value = positive(
            FieldId::AdjustmentAmount,
            document.currency,
            &request.amount,
        )?;
        if request.effective_on < document.issue_on {
            return Err(BackendError::Rule(RuleViolation::AllocationBeforePosting));
        }
        let mut book = Book::default();
        book.load(tx, document.owner)?;
        let legs = vec![leg(&book, document.owner, LegRole::Target, value)?];
        let proposal = Proposal {
            kind: match request.kind {
                AdjustmentKind::WriteOff => SettlementKindView::WriteOff,
                AdjustmentKind::Rounding => SettlementKindView::Rounding,
                AdjustmentKind::LegacyPhantom => SettlementKindView::LegacyPhantom,
            },
            client: document.client,
            effective_on: request.effective_on,
            reason: Some(&request.reason),
            implied_rate: None,
            legs,
        };
        let drafts = vec![draft(&mut book, ctx, proposal)?];
        Ok(Self { book, drafts })
    }
}

pub fn adjust<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewAdjustment,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<SettlementView>> {
    let outcome = run.sensitive_keyed(
        OperationId::AdjustmentRecord,
        &request.fields(),
        key,
        execution,
        request,
        |tx, ctx| {
            let planned = Adjustment::prepare(tx, ctx, request)?;
            Ok(PlanBody {
                affected: planned_records(tx, &documents(&planned.drafts))?,
                consequences: balance_count(1)?,
                financial: Some(FinancialPreview::Settlement(preview(
                    tx,
                    ctx,
                    &planned.book,
                    &planned.drafts,
                    None,
                )?)),
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let planned = Adjustment::prepare(tx, ctx, request)?;
            let mut row = planned
                .drafts
                .into_iter()
                .next()
                .ok_or(BackendError::DatasetDamaged)?;
            // Named before it is stored: the audit row comes first.
            row.id = SettlementId(ctx.ids.next_id());
            let audit_seq = ctx.audit_operation(tx, subject(RecordKind::Settlement, row.id.0))?;
            let id = post_as(tx, ctx, audit_seq, row)?;
            let owner = LedgerRef::Invoice(request.invoice);
            bump(tx, owner)?;
            Ok(Changed {
                view: stored_view(tx, id)?,
                affected: vec![document_subject(owner)],
            })
        },
        |tx, ids| {
            let id = *ids.first().ok_or(BackendError::DatasetDamaged)?;
            Ok(Changed {
                view: stored_view(tx, SettlementId(id))?,
                affected: Vec::new(),
            })
        },
    )?;
    Ok(one(outcome))
}

/// A change named by one settlement.
struct Changed {
    view: SettlementView,
    affected: Vec<AuditSubject>,
}

impl Audited for Changed {
    fn subject(&self) -> AuditSubject {
        let id = self.view.id.map_or_else(unstored, |id| id.0);
        subject(RecordKind::Settlement, id)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.subject().id]
    }

    fn also_affected(&self) -> Vec<AuditSubject> {
        self.affected.clone()
    }
}

fn one(outcome: Outcome<Changed>) -> Outcome<SettlementView> {
    match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(changed.view),
    }
}

// Reversals.

/// The reversal of a settlement as it would happen now.
struct Undo {
    book: Book,
    row: StoredSettlement,
    adjustments: usize,
    as_of: CivilDate,
}

impl Undo {
    fn prepare(
        tx: &mut impl SettlementTx,
        ctx: &Ctx,
        id: SettlementId,
        effective_on: CivilDate,
    ) -> Result<Self> {
        let row = tx.settlement(id)?.ok_or(BackendError::NotFound)?;
        let mut book = Book::default();
        for leg in &row.legs {
            book.load(tx, leg.record)?;
        }
        let kind = kind_of(&row.kind)?;
        let mut undone = kind == SettlementKindView::CreditReduction;
        for leg in &row.legs {
            undone |= entry(&book, leg)?.reversal.is_some();
        }
        // A reduction is undone only by voiding its credit note.
        if undone {
            return Err(BackendError::Rule(RuleViolation::AlreadyReversed));
        }
        if effective_on < row.effective_on {
            return Err(BackendError::Rule(RuleViolation::ReversalBeforePosting));
        }
        let reversal = StoredReversal {
            id: unstored(),
            settlement: id,
            cause: ReversalCause::Reversal.code().to_owned(),
            reason: String::new(),
            effective_on,
            created_at: ctx.now,
            audit_seq: AuditSeq(0),
        };
        let mut staged = Staged {
            tx: &mut *tx,
            book: None,
            adjustments: Vec::new(),
        };
        reverse_rows(&mut staged, ctx, &reversal)?;
        let adjustments = staged.adjustments;
        book.reverse(&reversal, &adjustments);
        if kind == SettlementKindView::PaymentAllocation {
            require_credit_covered(tx, &book, target_of(&row)?)?;
        }
        Ok(Self {
            book,
            row,
            adjustments: adjustments.len(),
            as_of: effective_on.max(ctx.today),
        })
    }

    fn preview(&self, tx: &mut impl SettlementTx) -> Result<SettlementPreview> {
        let base = currency(&self.row.base_currency)?;
        let cash = self.row.legs.iter().map(|leg| leg.record);
        let movement = cash
            .filter(|record| matches!(record, LedgerRef::Payment(_) | LedgerRef::Refund(_)))
            .map(|owner| {
                let stored = tx.ledger(owner)?.ok_or(BackendError::DatasetDamaged)?;
                Ok::<_, BackendError>((open_amount(&stored)?, self.book.open_amount(owner)?))
            })
            .next()
            .transpose()?;
        Ok(SettlementPreview {
            settlements: Vec::new(),
            adjustments: adjustments(&self.book, base, &self.row)?,
            balances: balance_changes(tx, &self.book, self.as_of)?,
            unallocated_before: movement.map(|(before, _)| amount(before)),
            unallocated_after: movement.map(|(_, after)| amount(after)),
        })
    }
}

fn target_of(row: &StoredSettlement) -> Result<LedgerRef> {
    let target = row
        .legs
        .iter()
        .find(|leg| leg.role == LegRole::Target.code());
    target
        .map(|leg| leg.record)
        .ok_or(BackendError::DatasetDamaged)
}

/// The refundable credit granted on an invoice stays within the cash received.
fn require_credit_covered(
    tx: &mut impl SettlementTx,
    book: &Book,
    target: LedgerRef,
) -> Result<()> {
    let LedgerRef::Invoice(invoice) = target else {
        return Err(BackendError::DatasetDamaged);
    };
    let ledger = &book.get(target)?.ledger;
    let native = currency(&ledger.currency)?;
    let paid = ledger.legs.iter().filter(|leg| {
        leg.kind == SettlementKindView::PaymentAllocation.code() && leg.reversal.is_none()
    });
    let cash = Money::checked_sum(
        native,
        paid.map(|leg| Money::from_minor(native, leg.leg.amount_minor)),
    )?;
    let mut refundable = Vec::new();
    for note in tx.credits_of_invoice(invoice)? {
        if status(&note.status)? == DocumentStatus::Issued {
            let split = note.split.ok_or(BackendError::DatasetDamaged)?;
            refundable.push(Money::from_minor(native, split.refundable_minor));
        }
    }
    if Money::checked_sum(native, refundable)?.minor() > cash.minor() {
        return Err(BackendError::Rule(RuleViolation::CreditDependsOnPayment));
    }
    Ok(())
}

/// Undoes an allocation or an adjustment. `target_rev` is the revision of the
/// document it settled.
pub fn reverse<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: SettlementId,
    target_rev: i64,
    request: &Reversal,
    execution: Execution,
) -> Result<Outcome<SettlementView>> {
    let prepare = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
        let row = tx.settlement(id)?.ok_or(BackendError::NotFound)?;
        require_revision(tx, target_of(&row)?, target_rev)?;
        check_reason(FieldId::ReversalReason, &request.reason)?;
        Undo::prepare(tx, ctx, id, request.effective_on)
    };
    let outcome = run.sensitive(
        OperationId::SettlementReverse,
        &request.fields(),
        execution,
        &(id, target_rev, request),
        |tx, ctx| {
            let undo = prepare(tx, ctx)?;
            let owners: Vec<_> = undo.row.legs.iter().map(|leg| leg.record).collect();
            Ok(PlanBody {
                affected: planned_records(tx, &owners)?,
                consequences: vec![
                    consequence(ConsequenceCode::BalanceChanged, 1)?,
                    consequence(ConsequenceCode::SharesAdjusted, undo.adjustments)?,
                ],
                financial: Some(FinancialPreview::Settlement(undo.preview(tx)?)),
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let undo = prepare(tx, ctx)?;
            let audit_seq = ctx.audit_operation(tx, subject(RecordKind::Settlement, id.0))?;
            let reversal = StoredReversal {
                id: ctx.ids.next_id(),
                settlement: id,
                cause: ReversalCause::Reversal.code().to_owned(),
                reason: request.reason.clone(),
                effective_on: request.effective_on,
                created_at: ctx.now,
                audit_seq,
            };
            let adjusted = reverse_rows(tx, ctx, &reversal)?;
            let mut affected: Vec<_> = settlement_subjects(&adjusted).collect();
            for leg in &undo.row.legs {
                bump(tx, leg.record)?;
                affected.push(document_subject(leg.record));
            }
            Ok(Changed {
                view: stored_view(tx, id)?,
                affected,
            })
        },
    )?;
    Ok(one(outcome))
}

// Simulation.

/// What a proposal would post, with nothing stored and no number taken.
pub fn simulate<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    proposal: &SettlementProposal,
) -> Result<SettlementPreview> {
    run.read(OperationId::SettlementSimulate, |tx, ctx| match proposal {
        SettlementProposal::Allocate { cash, allocations } => {
            let stored = match cash {
                CashSource::Payment(id) => CashRef::Payment(*id),
                CashSource::Refund(id) => CashRef::Refund(*id),
                CashSource::ProposedPayment(request) => {
                    let kind = CashKind::Payment;
                    return Movement::of(tx, ctx, kind, request, allocations)?.settlements(tx, ctx);
                }
                CashSource::ProposedRefund(request) => {
                    let kind = CashKind::Refund;
                    return Movement::of(tx, ctx, kind, request, allocations)?.settlements(tx, ctx);
                }
            };
            Allocation::prepare(tx, ctx, stored, allocations.iter())?.preview(tx, ctx)
        }
        SettlementProposal::Adjust(request) => {
            let planned = Adjustment::prepare(tx, ctx, request)?;
            preview(tx, ctx, &planned.book, &planned.drafts, None)
        }
        SettlementProposal::Reverse {
            settlement,
            effective_on,
        } => Undo::prepare(tx, ctx, *settlement, *effective_on)?.preview(tx),
        SettlementProposal::Credit { draft, issue_on } => {
            credits::preview(tx, ctx, *draft, *issue_on)
        }
    })
}
