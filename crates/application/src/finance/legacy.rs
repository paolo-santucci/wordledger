//! The read-only views of schema-3 finance records. A stored value is shown as it
//! is: what cannot be known from it is unavailable, never zero, and a flag says
//! why a row needs attention (FR-50).

use wl_backend_api::BackendError;
use wl_backend_api::{
    Amount, Availability, CashKind, CashRow, Coded, DocumentStatus, FinanceFlag, InvoiceRow,
    LegacyAllocationView, LegacyInvoiceId, LegacyInvoiceLineView, LegacyInvoiceView,
    LegacyPaymentId, LegacyPaymentView, OperationId, RecordKind, RecordRef, Result,
    SettlementState, UnavailableReason,
};
use wl_domain::{CodeSet, Currency, FeeKind, InvoiceStatus, JobStatus};

use crate::revision::expose;
use crate::runner::UseCase;
use crate::{
    AccessGate, BusinessStore, BusinessTx, CrmTx, Fingerprinter, InvoiceTx, LegacyFinanceTx,
    LegacyOwner, ProfileLock, StoredLegacyInvoice, StoredLegacyPayment, WorkTx,
};

use super::views::{currency, minor, record_ref};

/// Every port a legacy view reads.
pub(crate) trait LegacyTx:
    BusinessTx + CrmTx + InvoiceTx + LegacyFinanceTx + WorkTx
{
}

impl<T: BusinessTx + CrmTx + InvoiceTx + LegacyFinanceTx + WorkTx> LegacyTx for T {}

pub fn invoice<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: LegacyInvoiceId,
) -> Result<LegacyInvoiceView> {
    run.read(OperationId::InvoiceGet, |tx, _| {
        let row = tx.legacy_invoice(id)?.ok_or(BackendError::NotFound)?;
        invoice_view(tx, &row)
    })
}

pub fn payment<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: LegacyPaymentId,
) -> Result<LegacyPaymentView> {
    run.read(OperationId::PaymentGet, |tx, _| {
        let row = tx.legacy_payment(id)?.ok_or(BackendError::NotFound)?;
        payment_view(tx, &row)
    })
}

fn coded<T: CodeSet>(stored: &str) -> Coded<T> {
    let value = T::parse_code(stored);
    Coded {
        needs_review: value.is_none(),
        code: stored.to_owned(),
        value,
    }
}

/// A stored amount, unavailable in a currency that is not known.
fn stored(code: &str, value: i64) -> Availability<Amount> {
    match currency(code) {
        Ok(currency) => Availability::Available(minor(currency, value)),
        Err(_) => Availability::Unavailable(UnavailableReason::UnknownCurrency),
    }
}

/// Whether a foreign amount has no rate that gives it a base value.
fn lacks_rate(row: &StoredLegacyInvoice) -> bool {
    row.currency != row.base_currency && row.fx_rate.is_none()
}

/// The base value of an amount of `row`, as far as the record gives one.
fn base_value(row: &StoredLegacyInvoice, value: i64) -> Availability<Amount> {
    if lacks_rate(row) {
        return Availability::Unavailable(UnavailableReason::LegacyWithoutRate);
    }
    stored(&row.base_currency, value)
}

fn reference(kind: RecordKind, id: wl_domain::RecordId, code: &str) -> RecordRef {
    RecordRef {
        code: Some(code.to_owned()),
        ..record_ref(kind, id)
    }
}

pub(crate) fn invoice_ref(row: &StoredLegacyInvoice) -> RecordRef {
    reference(RecordKind::LegacyInvoice, row.id.0, row.code.as_str())
}

pub(crate) fn payment_ref(row: &StoredLegacyPayment) -> RecordRef {
    reference(RecordKind::LegacyPayment, row.id.0, row.code.as_str())
}

pub(crate) fn invoice_flags(
    tx: &mut impl LegacyTx,
    row: &StoredLegacyInvoice,
) -> Result<Vec<FinanceFlag>> {
    let status = InvoiceStatus::parse_code(&row.status);
    let (mut duplicated, mut cancelled) = (false, false);
    for job in tx.legacy_lines(row.id)?.iter().filter_map(|line| line.job) {
        duplicated |= tx.legacy_billing(job)?.len() > 1 || tx.job_billing(job)?.is_some();
        cancelled |= tx.job(job)?.is_some_and(|job| {
            job.cancelled_at.is_some()
                || JobStatus::parse_code(&job.status) == Some(JobStatus::Cancelled)
        });
    }
    let unknown = status.is_none() || currency(&row.currency).is_err();
    let flags = [
        (true, FinanceFlag::LegacyRecord),
        (
            status == Some(InvoiceStatus::Paid),
            FinanceFlag::LegacyPaidStatus,
        ),
        (lacks_rate(row), FinanceFlag::MissingRate),
        (duplicated, FinanceFlag::DuplicateBilling),
        (cancelled, FinanceFlag::BilledWhileCancelled),
        (unknown, FinanceFlag::UnknownCode),
    ];
    Ok(flags
        .into_iter()
        .filter_map(|(held, flag)| held.then_some(flag))
        .collect())
}

/// The amounts of a legacy invoice as an account lists them.
pub(crate) struct EntryAmounts {
    pub native: Availability<Amount>,
    pub base: Availability<Amount>,
    pub flags: Vec<FinanceFlag>,
}

pub(crate) fn entry_amounts(
    tx: &mut impl LegacyTx,
    row: &StoredLegacyInvoice,
) -> Result<EntryAmounts> {
    Ok(EntryAmounts {
        native: stored(&row.currency, row.total_minor),
        base: base_value(row, row.base_total_minor),
        flags: invoice_flags(tx, row)?,
    })
}

fn invoice_view(tx: &mut impl LegacyTx, row: &StoredLegacyInvoice) -> Result<LegacyInvoiceView> {
    let lines = tx
        .legacy_lines(row.id)?
        .into_iter()
        .map(|line| LegacyInvoiceLineView {
            position: line.position,
            job: line.job,
            description: line.description,
            quantity: line.quantity,
            unit_price: stored(&row.currency, line.unit_price_minor),
        })
        .collect();
    let allocations = tx
        .legacy_allocations(LegacyOwner::Invoice(row.id))?
        .into_iter()
        .map(|allocation| LegacyAllocationView {
            invoice: allocation.invoice,
            payment: allocation.payment,
            amount: stored(&allocation.currency, allocation.amount_minor),
            base_amount: base_value(row, allocation.base_amount_minor),
        })
        .collect();
    Ok(LegacyInvoiceView {
        id: row.id,
        code: row.code.as_str().to_owned(),
        client: row.client,
        status: coded(&row.status),
        currency: row.currency.clone(),
        issue_on: row.issue_on,
        total: stored(&row.currency, row.total_minor),
        base_total: base_value(row, row.base_total_minor),
        fx_rate: row.fx_rate.clone(),
        lines,
        allocations,
        flags: invoice_flags(tx, row)?,
        revision: expose(tx.epoch()?, row.revision)?,
    })
}

pub(crate) fn payment_view(
    tx: &mut impl LegacyTx,
    row: &StoredLegacyPayment,
) -> Result<LegacyPaymentView> {
    let mut allocations = Vec::new();
    let mut unrated = false;
    for allocation in tx.legacy_allocations(LegacyOwner::Payment(row.id))? {
        let invoice = tx
            .legacy_invoice(allocation.invoice)?
            .ok_or(BackendError::DatasetDamaged)?;
        unrated |= lacks_rate(&invoice);
        allocations.push(LegacyAllocationView {
            invoice: allocation.invoice,
            payment: allocation.payment,
            amount: stored(&allocation.currency, allocation.amount_minor),
            base_amount: base_value(&invoice, allocation.base_amount_minor),
        });
    }
    let fee_kind = row.fee_kind.as_deref().map(coded::<FeeKind>);
    let unknown =
        currency(&row.currency).is_err() || fee_kind.as_ref().is_some_and(|kind| kind.needs_review);
    let mut flags = vec![FinanceFlag::LegacyRecord];
    flags.extend(unrated.then_some(FinanceFlag::MissingRate));
    flags.extend(unknown.then_some(FinanceFlag::UnknownCode));
    Ok(LegacyPaymentView {
        id: row.id,
        code: row.code.as_str().to_owned(),
        client: row.client,
        currency: row.currency.clone(),
        amount: stored(&row.currency, row.amount_minor),
        received_on: row.received_on,
        fee_kind,
        fee: row.fee_minor.map(|fee| stored(&row.currency, fee)),
        allocations,
        flags,
        revision: expose(tx.epoch()?, row.revision)?,
    })
}

/// The row of a legacy payment in the payment list. Nothing of it can be
/// allocated, so its unallocated amount is zero; no net receipt is stored.
pub(crate) fn payment_row(tx: &mut impl LegacyTx, row: &StoredLegacyPayment) -> Result<CashRow> {
    let view = payment_view(tx, row)?;
    let (net, unallocated) = match currency(&row.currency) {
        Ok(currency) => (UnavailableReason::NotApplicable, minor(currency, 0)),
        Err(_) => (
            UnavailableReason::UnknownCurrency,
            Amount {
                currency: row.currency.clone(),
                amount: "0".into(),
            },
        ),
    };
    let fee = view.fee.and_then(|fee| match fee {
        Availability::Available(fee) => Some(fee),
        Availability::Unavailable(_) => None,
    });
    Ok(CashRow {
        id: payment_ref(row),
        kind: CashKind::Payment,
        client: row.client,
        currency: view.currency,
        date: row.received_on,
        gross: view.amount,
        fee,
        net: Availability::Unavailable(net),
        unallocated,
        reversed: false,
        flags: view.flags,
        revision: view.revision,
    })
}

/// The row of a legacy invoice in the invoice list. A stored `paid` reads as
/// settled; no other balance is derived from legacy evidence.
pub(crate) fn invoice_row(tx: &mut impl LegacyTx, row: StoredLegacyInvoice) -> Result<InvoiceRow> {
    let status = InvoiceStatus::parse_code(&row.status);
    let paid = status == Some(InvoiceStatus::Paid);
    let known: Option<Currency> = currency(&row.currency).ok();
    let client = tx.client(row.client)?.ok_or(BackendError::DatasetDamaged)?;
    Ok(InvoiceRow {
        id: invoice_ref(&row),
        client: row.client,
        client_name: client.name,
        status: match status {
            Some(InvoiceStatus::Draft) => DocumentStatus::Draft,
            Some(InvoiceStatus::Void) => DocumentStatus::Void,
            _ => DocumentStatus::Issued,
        },
        settlement: paid.then_some(SettlementState::Settled),
        overdue: false,
        currency: row.currency.clone(),
        issue_on: Some(row.issue_on),
        due_on: None,
        total: known.map(|currency| minor(currency, row.total_minor)),
        outstanding: known.filter(|_| paid).map(|currency| minor(currency, 0)),
        flags: invoice_flags(tx, &row)?,
        revision: expose(tx.epoch()?, row.revision)?,
    })
}
