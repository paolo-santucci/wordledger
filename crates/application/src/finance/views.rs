//! What the document use cases share: money and dates as stored, the totals of a
//! document, the balance of its ledger and the views built from them. Every
//! figure comes from `wl_domain::finance`.

use wl_backend_api::{
    Amount, Availability, BackendError, BalanceView, ClientSnapshot, ComponentView, DocumentStatus,
    DocumentTarget, FieldError, FieldId, FieldReason, InvoiceDetail, InvoiceLineView, InvoiceRow,
    InvoiceTotalsView, LegRole, PageRequest, RateDirection, RateSnapshotView, RateSource,
    RecordKind, RecordRef, Result, SettlementKindView, SettlementState, UnavailableReason,
    VoidView,
};
use wl_backend_api::{Cursor, OperationId, Page};
use wl_domain::finance::codes::ComponentKind;
use wl_domain::finance::{
    Calculation, ComponentInput, ComponentValue, CreditRefundability, FinanceError, InvoiceBalance,
    InvoiceLedger, LedgerBalance, LedgerEntry, Percent, Position, PositionKind, Posting,
    ShareAdjustment, ValuedDocument, ledger_balance, open_position,
};
use wl_domain::{
    CivilDate, CodeSet, Currency, CurrencyTable, MinimumFeeScope, Money, PriceSource, PricingMode,
    RecordId,
};

use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::revision::expose;
use crate::runner::{Audited, Ctx};
use crate::{
    AuditSubject, BusinessTx, CreditTx, CrmTx, InvoiceTx, LedgerRef, LedgerTx, LegacyFinanceTx,
    RateTx, SettingsTx, StoredClient, StoredComponent, StoredCreditNote, StoredInvoice,
    StoredInvoiceLine, StoredLedgerLeg, StoredNumberRef, StoredPosting, StoredRateSnapshot,
    StoredVoid, WorkTx,
};

use super::eligibility::left_out_of;

/// The version of the calculation that posted a document.
pub(crate) const CALC_POLICY: &str = "fin-calc/1";
/// The version of the allocation that posted a settlement.
pub(crate) const ALLOCATION_POLICY: &str = "fin-alloc/1";
const NOTES_CHARS: usize = 65_536;
const REASON_CHARS: usize = 512;
/// How many rows one scan of a whole list reads at a time.
const SCAN: u16 = 500;

/// A change to one document: what the audit row names and what the caller reads.
#[derive(Debug)]
pub(crate) struct Changed<V> {
    pub view: V,
    pub subject: AuditSubject,
    pub affected: Vec<AuditSubject>,
}

impl<V> Changed<V> {
    pub(crate) fn new(view: V, kind: RecordKind, id: RecordId) -> Self {
        Self {
            view,
            subject: subject(kind, id),
            affected: Vec::new(),
        }
    }
}

impl<V> Audited for Changed<V> {
    fn subject(&self) -> AuditSubject {
        self.subject
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.subject.id]
    }

    fn also_affected(&self) -> Vec<AuditSubject> {
        self.affected.clone()
    }
}

pub(crate) fn subject(kind: RecordKind, id: RecordId) -> AuditSubject {
    AuditSubject {
        kind: kind.code(),
        id,
    }
}

pub(crate) fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}

/// The reason text of a void or a reversal.
pub(crate) fn check_reason(field: FieldId, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        Err(invalid(field, FieldReason::Required))
    } else if text.chars().count() > REASON_CHARS {
        Err(invalid(field, FieldReason::TooLong))
    } else {
        Ok(())
    }
}

pub(crate) fn check_notes(field: FieldId, text: Option<&str>) -> Result<()> {
    if text.is_some_and(|text| text.chars().count() > NOTES_CHARS) {
        return Err(invalid(field, FieldReason::TooLong));
    }
    Ok(())
}

/// A currency this version does not know has no scale to compute in.
pub(crate) fn currency(code: &str) -> Result<Currency> {
    CurrencyTable::builtin()
        .get(code)
        .map_err(|_| BackendError::NeedsReview)
}

pub(crate) fn base_currency(tx: &mut impl SettingsTx) -> Result<Currency> {
    currency(&tx.business_settings()?.default_currency)
}

pub(crate) fn status(stored: &str) -> Result<DocumentStatus> {
    DocumentStatus::parse_code(stored).ok_or(BackendError::NeedsReview)
}

pub(crate) fn amount(money: Money) -> Amount {
    Amount {
        currency: money.currency().code().as_str().to_owned(),
        amount: money.to_canonical_string(),
    }
}

pub(crate) fn minor(currency: Currency, minor: i64) -> Amount {
    amount(Money::from_minor(currency, minor))
}

pub(crate) fn record_ref(kind: RecordKind, id: RecordId) -> RecordRef {
    RecordRef {
        kind,
        id,
        code: None,
        number: None,
    }
}

pub(crate) fn number_text(posting: Option<&StoredPosting>) -> Option<String> {
    posting.map(|posting| posting.number.text.clone())
}

pub(crate) fn invoice_ref(invoice: &StoredInvoice) -> RecordRef {
    RecordRef {
        code: Some(invoice.code.as_str().to_owned()),
        number: number_text(invoice.posting.as_ref()),
        ..record_ref(RecordKind::Invoice, invoice.id.0)
    }
}

pub(crate) fn void_view(void: &StoredVoid) -> VoidView {
    VoidView {
        voided_on: void.voided_on,
        voided_at: void.voided_at,
        reason: void.reason.clone(),
    }
}

pub(crate) fn posted_number(number: &str, id: RecordId) -> StoredNumberRef {
    StoredNumberRef {
        id,
        text: number.to_owned(),
    }
}

/// The change a repeated request made, whose view is still to be read.
pub(crate) fn replayed<V>(kind: RecordKind, ids: &[RecordId]) -> Result<Changed<Option<V>>> {
    let id = ids.first().ok_or(BackendError::DatasetDamaged)?;
    Ok(Changed::new(None, kind, *id))
}

// Paging.

/// One page of the rows `keep` accepts, read in chunks until the page is full
/// or the list ends.
pub(crate) fn filtered_page<Tx, T, R>(
    tx: &mut Tx,
    op: OperationId,
    page: &PageRequest,
    fetch: impl Fn(&mut Tx, Option<&Keyset>, u16) -> Result<Vec<T>>,
    position: impl Fn(&T) -> Keyset,
    keep: impl Fn(&mut Tx, T) -> Result<Option<R>>,
) -> Result<Page<R>> {
    let limit = usize::from(page.limit()?);
    let chunk = page.limit()? + 1;
    let mut after = page
        .cursor
        .as_ref()
        .map(|cursor| decode_cursor(op, cursor))
        .transpose()?;
    let mut rows = Vec::new();
    let mut last_kept = None;
    loop {
        let found = fetch(tx, after.as_ref(), chunk)?;
        let exhausted = found.len() < usize::from(chunk);
        for item in found {
            let at = position(&item);
            if let Some(row) = keep(tx, item)? {
                // One row more than the page tells whether another follows.
                if rows.len() == limit {
                    let next: Option<Cursor> = last_kept
                        .as_ref()
                        .map(|last| encode_cursor(op, last))
                        .transpose()?;
                    return Ok(Page {
                        rows,
                        next,
                        total: None,
                    });
                }
                rows.push(row);
                last_kept = Some(at.clone());
            }
            after = Some(at);
        }
        if exhausted {
            return Ok(Page {
                rows,
                next: None,
                total: None,
            });
        }
    }
}

/// Every row of a paged port.
pub(crate) fn every<Tx, T>(
    tx: &mut Tx,
    fetch: impl Fn(&mut Tx, Option<&Keyset>, u16) -> Result<Vec<T>>,
    position: impl Fn(&T) -> Keyset,
) -> Result<Vec<T>> {
    let mut all: Vec<T> = Vec::new();
    loop {
        let after = all.last().map(&position);
        let found = fetch(tx, after.as_ref(), SCAN)?;
        let exhausted = found.len() < usize::from(SCAN);
        all.extend(found);
        if exhausted {
            return Ok(all);
        }
    }
}

// Totals.

/// A calculated document: its figures and its components as they would be
/// stored, in the order they were applied.
pub(crate) struct Priced {
    pub figures: Calculation,
    pub components: Vec<StoredComponent>,
}

/// The entered form of a stored component.
pub(crate) fn component_value(
    currency: Currency,
    component: &StoredComponent,
) -> Result<ComponentValue> {
    match (&component.percent, component.fixed_minor) {
        (Some(percent), None) => Ok(ComponentValue::Percent(
            Percent::parse(percent).map_err(|_| BackendError::DatasetDamaged)?,
        )),
        (None, Some(fixed)) => Ok(ComponentValue::Fixed(Money::from_minor(currency, fixed))),
        _ => Err(BackendError::DatasetDamaged),
    }
}

pub(crate) fn component_kind(component: &StoredComponent) -> Result<ComponentKind> {
    ComponentKind::parse_code(&component.kind).ok_or(BackendError::NeedsReview)
}

pub(crate) fn domain_inputs(
    currency: Currency,
    entered: &[StoredComponent],
) -> Result<Vec<ComponentInput>> {
    entered
        .iter()
        .map(|component| {
            Ok(ComponentInput {
                kind: component_kind(component)?,
                value: component_value(currency, component)?,
                taxable: component.taxable,
            })
        })
        .collect()
}

/// Gives each calculated component the row of `entered` it came from, or a new
/// row for the derived minimum fee.
pub(crate) fn priced_components(
    figures: &Calculation,
    owner: DocumentTarget,
    entered: &[StoredComponent],
) -> Result<Vec<StoredComponent>> {
    (1..)
        .zip(&figures.components)
        .map(|(position, calculated)| {
            let row = match calculated.source {
                Some(index) => entered
                    .get(index)
                    .cloned()
                    .ok_or(BackendError::DatasetDamaged)?,
                None => minimum_fee_row(owner, calculated.amount),
            };
            Ok(StoredComponent {
                owner,
                position,
                basis_minor: Some(calculated.basis.minor()),
                amount_minor: Some(calculated.amount.minor()),
                ..row
            })
        })
        .collect()
}

/// The label is the kind code: interfaces name the minimum fee themselves.
fn minimum_fee_row(owner: DocumentTarget, fee: Money) -> StoredComponent {
    StoredComponent {
        id: RecordId::from_bytes([0; 16]),
        owner,
        position: 0,
        kind: ComponentKind::MinimumFee.code().to_owned(),
        label: ComponentKind::MinimumFee.code().to_owned(),
        percent: None,
        fixed_minor: Some(fee.minor()),
        taxable: false,
        basis_minor: None,
        amount_minor: None,
        source: None,
    }
}

/// The client minimum of an invoice in `currency`, if it has one.
pub(crate) fn invoice_minimum(client: &StoredClient, currency: Currency) -> Option<Money> {
    let applies = client.minimum_fee_scope.as_deref() == Some(MinimumFeeScope::Invoice.code())
        && client.currency == currency.code().as_str();
    client
        .minimum_fee_minor
        .filter(|_| applies)
        .map(|minimum| Money::from_minor(currency, minimum))
}

pub(crate) fn line_amounts(currency: Currency, lines: &[StoredInvoiceLine]) -> Vec<Money> {
    lines
        .iter()
        .map(|line| Money::from_minor(currency, line.amount_minor))
        .collect()
}

/// A domain calculation over the lines of an invoice.
type Calculate = fn(
    Currency,
    &[Money],
    Option<Money>,
    &[ComponentInput],
) -> std::result::Result<Calculation, FinanceError>;

/// The calculation of a draft invoice from its lines and entered components,
/// as saving and issuing accept it.
pub(crate) fn price_draft(
    tx: &mut impl CrmTx,
    invoice: &StoredInvoice,
    lines: &[StoredInvoiceLine],
    entered: &[StoredComponent],
) -> Result<Priced> {
    priced_by(wl_domain::finance::calculate, tx, invoice, lines, entered)
}

fn priced_by(
    calculate: Calculate,
    tx: &mut impl CrmTx,
    invoice: &StoredInvoice,
    lines: &[StoredInvoiceLine],
    entered: &[StoredComponent],
) -> Result<Priced> {
    let currency = currency(&invoice.currency)?;
    let client = tx
        .client(invoice.client)?
        .ok_or(BackendError::DatasetDamaged)?;
    let figures = calculate(
        currency,
        &line_amounts(currency, lines),
        invoice_minimum(&client, currency),
        &domain_inputs(currency, entered)?,
    )?;
    let owner = DocumentTarget::Invoice(invoice.id);
    let components = priced_components(&figures, owner, entered)?;
    Ok(Priced {
        figures,
        components,
    })
}

pub(crate) fn component_view(
    currency: Currency,
    component: &StoredComponent,
) -> Result<ComponentView> {
    Ok(ComponentView {
        position: u32::from(component.position),
        kind: component_kind(component)?,
        label: component.label.clone(),
        percent: component.percent.clone(),
        fixed: component.fixed_minor.map(|fixed| minor(currency, fixed)),
        taxable: component.taxable,
        basis: minor(currency, component.basis_minor.unwrap_or_default()),
        amount: minor(currency, component.amount_minor.unwrap_or_default()),
    })
}

fn component_views(
    currency: Currency,
    components: &[StoredComponent],
) -> Result<Vec<ComponentView>> {
    components
        .iter()
        .map(|component| component_view(currency, component))
        .collect()
}

pub(crate) fn calculated_totals(currency: Currency, priced: &Priced) -> Result<InvoiceTotalsView> {
    let figures = &priced.figures;
    Ok(InvoiceTotalsView {
        lines_total: amount(figures.lines_total),
        components: component_views(currency, &priced.components)?,
        net: amount(figures.net),
        tax_basis: amount(figures.tax_basis),
        tax_total: amount(figures.tax_total),
        total: amount(figures.total),
        calc_policy: CALC_POLICY.to_owned(),
    })
}

pub(crate) fn posted_totals(
    currency: Currency,
    posting: &StoredPosting,
    components: &[StoredComponent],
) -> Result<InvoiceTotalsView> {
    Ok(InvoiceTotalsView {
        lines_total: minor(currency, posting.lines_total_minor),
        components: component_views(currency, components)?,
        net: minor(currency, posting.net_minor),
        tax_basis: minor(currency, posting.tax_basis_minor),
        tax_total: minor(currency, posting.tax_total_minor),
        total: minor(currency, posting.total_minor),
        calc_policy: posting.calc_policy.clone(),
    })
}

/// The base value of a posted document.
pub(crate) fn posted_base(posting: &StoredPosting) -> Result<Money> {
    Ok(Money::from_minor(
        currency(&posting.base_currency)?,
        posting.base_total_minor,
    ))
}

pub(crate) fn snapshot_view(snapshot: &StoredRateSnapshot) -> Result<RateSnapshotView> {
    Ok(RateSnapshotView {
        currency: snapshot.currency.clone(),
        base_currency: snapshot.base_currency.clone(),
        rate: snapshot.rate.clone(),
        direction: RateDirection::parse_code(&snapshot.direction)
            .ok_or(BackendError::NeedsReview)?,
        rate_on: snapshot.rate_on,
        source: RateSource::parse_code(&snapshot.source).ok_or(BackendError::NeedsReview)?,
        catalogue_rate: snapshot.catalogue_rate,
    })
}

pub(crate) fn posted_rate(
    tx: &mut impl RateTx,
    posting: &StoredPosting,
) -> Result<Option<RateSnapshotView>> {
    let Some(id) = posting.fx_snapshot else {
        return Ok(None);
    };
    let snapshot = tx.snapshot(id)?.ok_or(BackendError::DatasetDamaged)?;
    snapshot_view(&snapshot).map(Some)
}

// Ledgers and balances.

/// The legs of a record in registration order; none for a record without one.
pub(crate) fn legs(tx: &mut impl LedgerTx, owner: LedgerRef) -> Result<Vec<StoredLedgerLeg>> {
    Ok(tx
        .ledger(owner)?
        .map(|ledger| ledger.legs)
        .unwrap_or_default())
}

/// A stored leg as the balance functions read it.
struct OwnedPosting {
    kind: SettlementKindView,
    amount: Money,
    share: Option<Money>,
    effective_on: CivilDate,
    reversed_on: Option<CivilDate>,
    adjustments: Vec<ShareAdjustment>,
}

impl OwnedPosting {
    fn new(leg: &StoredLedgerLeg, currency: Currency, base: Currency) -> Result<Self> {
        Ok(Self {
            kind: SettlementKindView::parse_code(&leg.kind).ok_or(BackendError::NeedsReview)?,
            amount: Money::from_minor(currency, leg.leg.amount_minor),
            share: leg
                .leg
                .base_minor
                .map(|share| Money::from_minor(base, share)),
            effective_on: leg.effective_on,
            reversed_on: leg.reversal.as_ref().map(|reversal| reversal.effective_on),
            adjustments: leg
                .adjustments
                .iter()
                .map(|adjustment| ShareAdjustment {
                    effective_on: adjustment.effective_on,
                    base_delta: Money::from_minor(base, adjustment.base_delta_minor),
                })
                .collect(),
        })
    }

    fn posting(&self) -> Posting<'_> {
        Posting {
            kind: self.kind,
            amount: self.amount,
            share: self.share,
            effective_on: self.effective_on,
            reversed_on: self.reversed_on,
            adjustments: &self.adjustments,
        }
    }
}

/// Every leg with everything registered so far, which a new posting or a
/// reversal works on.
pub(crate) fn current_entries(
    legs: &[StoredLedgerLeg],
    currency: Currency,
    base: Currency,
) -> Result<Vec<LedgerEntry>> {
    legs.iter()
        .map(|leg| {
            Ok(OwnedPosting::new(leg, currency, base)?
                .posting()
                .current()?)
        })
        .collect()
}

fn owned_postings(
    legs: &[StoredLedgerLeg],
    currency: Currency,
    base: Currency,
) -> Result<Vec<OwnedPosting>> {
    legs.iter()
        .map(|leg| OwnedPosting::new(leg, currency, base))
        .collect()
}

/// What of a document or a movement is open on `as_of`. A net-only movement has
/// no base total.
pub(crate) fn ledger_at(
    total: Money,
    base: Currency,
    base_total: Option<Money>,
    legs: &[StoredLedgerLeg],
    as_of: CivilDate,
) -> Result<LedgerBalance> {
    let owned = owned_postings(legs, total.currency(), base)?;
    let postings: Vec<_> = owned.iter().map(OwnedPosting::posting).collect();
    Ok(ledger_balance(total, base_total, &postings, as_of)?)
}

/// The position of an issued document that potential FX values (ALG-9).
pub(crate) fn position_at(
    kind: PositionKind,
    (issue_on, voided_on): (CivilDate, Option<CivilDate>),
    (total, base_total): (Money, Money),
    legs: &[StoredLedgerLeg],
    as_of: CivilDate,
) -> Result<Option<Position>> {
    let owned = owned_postings(legs, total.currency(), base_total.currency())?;
    let postings: Vec<_> = owned.iter().map(OwnedPosting::posting).collect();
    let document = ValuedDocument {
        kind,
        issue_on,
        voided_on,
        total,
        base_total,
        postings: &postings,
    };
    Ok(open_position(&document, as_of)?)
}

/// The active refund legs of a credit note, as of a date or all of them.
fn refunded(legs: &[StoredLedgerLeg], currency: Currency, as_of: CivilDate) -> Result<Money> {
    let counted = legs.iter().filter(|leg| {
        leg.kind == SettlementKindView::RefundAllocation.code()
            && leg.effective_on <= as_of
            && !leg
                .reversal
                .as_ref()
                .is_some_and(|reversal| reversal.effective_on <= as_of)
    });
    Ok(Money::checked_sum(
        currency,
        counted.map(|leg| Money::from_minor(currency, leg.leg.amount_minor)),
    )?)
}

/// What is left to refund of an issued credit note on `as_of`.
pub(crate) fn refundability(
    tx: &mut impl LedgerTx,
    note: &StoredCreditNote,
    as_of: CivilDate,
) -> Result<Option<CreditRefundability>> {
    let Some(split) = note.split else {
        return Ok(None);
    };
    let currency = currency(&note.currency)?;
    let refundable = Money::from_minor(currency, split.refundable_minor);
    let used = refunded(&legs(tx, LedgerRef::CreditNote(note.id))?, currency, as_of)?;
    Ok(Some(CreditRefundability {
        refundable,
        unrefunded: refundable.checked_sub(used)?,
    }))
}

/// An issued invoice with everything its balance depends on.
pub(crate) struct InvoiceAccount {
    pub total: Money,
    pub base_total: Money,
    pub due_on: CivilDate,
    pub legs: Vec<StoredLedgerLeg>,
    pub credits: Vec<CreditRefundability>,
}

impl InvoiceAccount {
    pub(crate) fn read(
        tx: &mut (impl CreditTx + LedgerTx),
        invoice: &StoredInvoice,
        as_of: CivilDate,
    ) -> Result<Self> {
        let posting = invoice
            .posting
            .as_ref()
            .ok_or(BackendError::DatasetDamaged)?;
        let currency = currency(&invoice.currency)?;
        let mut credits = Vec::new();
        for note in tx.credits_of_invoice(invoice.id)? {
            let active = status(&note.status)? == DocumentStatus::Issued
                && note
                    .posting
                    .as_ref()
                    .is_some_and(|posting| posting.issue_on <= as_of);
            if active {
                credits.extend(refundability(tx, &note, as_of)?);
            }
        }
        Ok(Self {
            total: Money::from_minor(currency, posting.total_minor),
            base_total: posted_base(posting)?,
            due_on: invoice.due_on.ok_or(BackendError::DatasetDamaged)?,
            legs: legs(tx, LedgerRef::Invoice(invoice.id))?,
            credits,
        })
    }

    pub(crate) fn balance(&self, as_of: CivilDate) -> Result<InvoiceBalance> {
        let (currency, base) = (self.total.currency(), self.base_total.currency());
        let owned: Vec<_> = self
            .legs
            .iter()
            .map(|leg| OwnedPosting::new(leg, currency, base))
            .collect::<Result<_>>()?;
        let postings: Vec<_> = owned.iter().map(OwnedPosting::posting).collect();
        let ledger = InvoiceLedger {
            total: self.total,
            base_total: self.base_total,
            due_on: self.due_on,
            postings: &postings,
            credits: &self.credits,
        };
        Ok(wl_domain::finance::invoice_balance(&ledger, as_of)?)
    }
}

pub(crate) fn balance_view(balance: &InvoiceBalance, as_of: CivilDate) -> Result<BalanceView> {
    Ok(BalanceView {
        as_of,
        outstanding: amount(balance.ledger.open),
        paid: amount(balance.paid),
        credited_reduction: amount(balance.credited_reduction),
        adjusted: amount(balance.adjusted),
        refundable_credit: amount(balance.refundable_credit),
        historical_base_remaining: amount(
            balance
                .ledger
                .base_remaining
                .ok_or(BackendError::DatasetDamaged)?,
        ),
        cash_received: amount(balance.paid),
        refundable_capacity: amount(balance.refundable_capacity),
    })
}

fn settlement_state(state: wl_domain::finance::SettlementState) -> SettlementState {
    use wl_domain::finance::SettlementState as Derived;
    match state {
        Derived::Open => SettlementState::Open,
        Derived::PartiallySettled => SettlementState::PartiallySettled,
        Derived::Settled => SettlementState::Settled,
    }
}

/// The base share of a leg, unavailable for a net-only movement.
pub(crate) fn share(base: Currency, minor_units: Option<i64>) -> Availability<Amount> {
    match minor_units {
        Some(value) => Availability::Available(minor(base, value)),
        None => Availability::Unavailable(UnavailableReason::NetOnlyMovement),
    }
}

pub(crate) fn leg_role(stored: &str) -> Result<LegRole> {
    LegRole::parse_code(stored).ok_or(BackendError::NeedsReview)
}

// Invoices.

/// The balance of an issued invoice today; `None` for a draft or a void one.
fn open_balance(
    tx: &mut (impl CreditTx + LedgerTx),
    invoice: &StoredInvoice,
    today: CivilDate,
) -> Result<Option<InvoiceBalance>> {
    if status(&invoice.status)? != DocumentStatus::Issued {
        return Ok(None);
    }
    InvoiceAccount::read(tx, invoice, today)?
        .balance(today)
        .map(Some)
}

fn client_name(tx: &mut impl CrmTx, invoice: &StoredInvoice) -> Result<String> {
    if let Some(facts) = &invoice.client_facts {
        return Ok(facts.name.clone());
    }
    let client = tx
        .client(invoice.client)?
        .ok_or(BackendError::DatasetDamaged)?;
    Ok(client.name)
}

pub(crate) fn invoice_row(
    tx: &mut (impl BusinessTx + CrmTx + InvoiceTx + CreditTx + LedgerTx),
    ctx: &Ctx,
    invoice: StoredInvoice,
) -> Result<InvoiceRow> {
    let currency = currency(&invoice.currency)?;
    let balance = open_balance(tx, &invoice, ctx.today)?;
    let total = match &invoice.posting {
        Some(posting) => Some(minor(currency, posting.total_minor)),
        None => {
            let lines = tx.invoice_lines(invoice.id)?;
            let entered = tx.components(DocumentTarget::Invoice(invoice.id))?;
            // A draft that no longer calculates is listed without a total.
            price_draft(tx, &invoice, &lines, &entered)
                .ok()
                .map(|priced| amount(priced.figures.total))
        }
    };
    Ok(InvoiceRow {
        id: invoice_ref(&invoice),
        client: invoice.client,
        client_name: client_name(tx, &invoice)?,
        status: status(&invoice.status)?,
        settlement: balance.map(|balance| settlement_state(balance.state)),
        overdue: balance.is_some_and(|balance| balance.overdue),
        currency: invoice.currency,
        issue_on: invoice.posting.as_ref().map(|posting| posting.issue_on),
        due_on: invoice.due_on,
        total,
        outstanding: balance.map(|balance| amount(balance.ledger.open)),
        flags: Vec::new(),
        revision: expose(tx.epoch()?, invoice.revision)?,
    })
}

/// The lines with what active credit notes took from each.
fn line_views(
    tx: &mut impl CreditTx,
    invoice: &StoredInvoice,
    lines: Vec<StoredInvoiceLine>,
) -> Result<Vec<InvoiceLineView>> {
    let currency = currency(&invoice.currency)?;
    let mut credited_lines = Vec::new();
    for note in tx.credits_of_invoice(invoice.id)? {
        if status(&note.status)? == DocumentStatus::Issued {
            credited_lines.extend(tx.credit_lines(note.id)?);
        }
    }
    lines
        .into_iter()
        .map(|line| {
            let credited = Money::checked_sum(
                currency,
                credited_lines
                    .iter()
                    .filter(|credit| credit.invoice_line == line.id)
                    .map(|credit| Money::from_minor(currency, credit.amount_minor)),
            )?;
            let pricing_mode = line
                .pricing_mode
                .as_deref()
                .map(|code| PricingMode::parse_code(code).ok_or(BackendError::NeedsReview))
                .transpose()?;
            Ok(InvoiceLineView {
                id: line.id,
                position: u32::from(line.position),
                job: line.job,
                job_code: line.job_code,
                description: line.description,
                pricing_mode,
                rate: line.rate,
                quantity: line.quantity,
                unit: line.unit_name,
                price_source: PriceSource::parse_code(&line.price_source)
                    .ok_or(BackendError::NeedsReview)?,
                amount: minor(currency, line.amount_minor),
                credited: amount(credited),
            })
        })
        .collect()
}

/// The records that refer to an invoice.
struct Links {
    credit_notes: Vec<RecordRef>,
    settlements: Vec<RecordRef>,
    void_blockers: Vec<RecordRef>,
}

fn links(tx: &mut (impl CreditTx + LedgerTx), invoice: &StoredInvoice) -> Result<Links> {
    let mut links = Links {
        credit_notes: Vec::new(),
        settlements: Vec::new(),
        void_blockers: Vec::new(),
    };
    for note in tx.credits_of_invoice(invoice.id)? {
        let reference = RecordRef {
            code: Some(note.code.as_str().to_owned()),
            number: number_text(note.posting.as_ref()),
            ..record_ref(RecordKind::CreditNote, note.id.0)
        };
        if status(&note.status)? == DocumentStatus::Issued {
            links.void_blockers.push(reference.clone());
        }
        links.credit_notes.push(reference);
    }
    for leg in legs(tx, LedgerRef::Invoice(invoice.id))? {
        let reference = record_ref(RecordKind::Settlement, leg.settlement.0);
        // A credit reduction is undone with its credit note, listed above.
        if leg.reversal.is_none() && leg.kind != SettlementKindView::CreditReduction.code() {
            links.void_blockers.push(reference.clone());
        }
        links.settlements.push(reference);
    }
    Ok(links)
}

/// The invoices that correct `original`, among those of its client.
fn corrections_of(tx: &mut impl InvoiceTx, original: &StoredInvoice) -> Result<Vec<RecordRef>> {
    let filter = wl_backend_api::InvoiceQuery {
        client: Some(original.client),
        ..Default::default()
    };
    let invoices = every(
        tx,
        |tx, after, limit| tx.list_invoices(&filter, after, limit),
        |invoice| created_position(invoice.created_at, invoice.id.0),
    )?;
    Ok(invoices
        .iter()
        .filter(|invoice| invoice.corrects == Some(original.id))
        .map(invoice_ref)
        .collect())
}

pub(crate) fn created_position(at: wl_domain::UtcTimestamp, id: RecordId) -> Keyset {
    Keyset {
        key: at.to_rfc3339(),
        id,
    }
}

fn client_snapshot(invoice: &StoredInvoice) -> Result<Option<ClientSnapshot>> {
    invoice
        .client_facts
        .as_ref()
        .map(|facts| {
            let terms = facts
                .payment_terms_days
                .map(u32::try_from)
                .transpose()
                .map_err(|_| BackendError::DatasetDamaged)?;
            Ok(ClientSnapshot {
                name: facts.name.clone(),
                company: facts.company.clone(),
                address: facts.address.clone(),
                country: facts.country.clone(),
                vat_id: facts.vat_id.clone(),
                tax_code: facts.tax_code.clone(),
                payment_terms_days: terms,
            })
        })
        .transpose()
}

pub(crate) fn invoice_detail<Tx>(
    tx: &mut Tx,
    ctx: &Ctx,
    invoice: StoredInvoice,
) -> Result<InvoiceDetail>
where
    Tx: BusinessTx + CrmTx + InvoiceTx + CreditTx + LedgerTx + RateTx + LegacyFinanceTx + WorkTx,
{
    let currency = currency(&invoice.currency)?;
    let lines = tx.invoice_lines(invoice.id)?;
    let stored = tx.components(DocumentTarget::Invoice(invoice.id))?;
    let totals = match &invoice.posting {
        Some(posting) => posted_totals(currency, posting, &stored)?,
        // A client minimum changed after the draft was saved can leave it a
        // negative stage: it still reads, and saving or issuing refuses it.
        None => {
            let review = wl_domain::finance::calculate_for_review;
            calculated_totals(currency, &priced_by(review, tx, &invoice, &lines, &stored)?)?
        }
    };
    let balance = open_balance(tx, &invoice, ctx.today)?;
    let posting = invoice.posting.as_ref();
    let links = links(tx, &invoice)?;
    let corrects = invoice
        .corrects
        .map(|original| {
            let original = tx.invoice(original)?.ok_or(BackendError::DatasetDamaged)?;
            Ok::<_, BackendError>(invoice_ref(&original))
        })
        .transpose()?;
    let excluded_jobs = left_out_of(tx, &invoice, &lines)?;
    Ok(InvoiceDetail {
        original: None,
        id: invoice.id,
        code: invoice.code.as_str().to_owned(),
        number: number_text(posting),
        client: invoice.client,
        client_snapshot: client_snapshot(&invoice)?,
        status: status(&invoice.status)?,
        settlement: balance.map(|balance| settlement_state(balance.state)),
        overdue: balance.is_some_and(|balance| balance.overdue),
        currency: invoice.currency.clone(),
        issue_on: posting.map(|posting| posting.issue_on),
        due_on: invoice.due_on,
        totals,
        base_total: posting.map(posted_base).transpose()?.map(amount),
        rate: match posting {
            Some(posting) => posted_rate(tx, posting)?,
            None => None,
        },
        balance: balance
            .map(|balance| balance_view(&balance, ctx.today))
            .transpose()?,
        credit_notes: links.credit_notes,
        settlements: links.settlements,
        void_blockers: links.void_blockers,
        void: invoice.void.as_ref().map(void_view),
        corrects,
        corrected_by: corrections_of(tx, &invoice)?,
        excluded_jobs,
        flags: Vec::new(),
        revision: expose(tx.epoch()?, invoice.revision)?,
        lines: line_views(tx, &invoice, lines)?,
    })
}
