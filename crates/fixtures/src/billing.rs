//! Invoices with their lines, and the payments allocated to them. Payments are
//! in the currency of the invoices they settle.

use std::collections::BTreeMap;

use wl_domain::{
    AllocationRow, ClientRow, CurrencyTable, DomainError, HumanCode, InvoiceLineRow, InvoiceRow,
    JobRow, Money, PaymentRow, Rate, RecordId, convert, cumulative_share,
};

use crate::parties::UNKNOWN_CURRENCY;
use crate::rng::{SplitMix64, Stamps};
use crate::sizes::{LINES_PER_INVOICE, PAYMENTS_PER_SPLIT, Plan};

const BASE_CURRENCY: &str = "EUR";
/// Base units per unit of each foreign currency.
const RATES: [(&str, &str); 5] = [
    ("CHF", "1.06"),
    ("GBP", "1.17"),
    ("JPY", "0.0062"),
    ("KWD", "3.01"),
    ("USD", "0.92"),
];
const UNPAID_STATUS_WEIGHTS: [(&str, u64); 3] = [("draft", 300), ("issued", 600), ("void", 100)];
const FEE_WEIGHTS: [(Option<&str>, u64); 4] = [
    (None, 700),
    (Some("bank"), 150),
    (Some("card"), 100),
    (Some("other"), 50),
];
const UNKNOWN_FEE_KIND: &str = "wire_legacy";
const MAX_FEE_MINOR: u64 = 500;
/// A partial allocation is this fraction of its invoice.
const PARTIAL_DIVISOR: i64 = 3;

pub struct Invoicing {
    pub invoices: Vec<InvoiceRow>,
    pub lines: Vec<InvoiceLineRow>,
}

pub struct Settlement {
    pub payments: Vec<PaymentRow>,
    pub allocations: Vec<AllocationRow>,
}

/// The client of each invoice. The first invoices cover the first clients,
/// starting with a foreign one. Each invoice that two payments split belongs to
/// the client of the invoice the first of them also pays.
fn invoice_owners(plan: &Plan, clients: usize, rng: &mut SplitMix64) -> Vec<usize> {
    const COVERED: usize = 6;
    let mut owners: Vec<usize> = (0..plan.invoices)
        .map(|index| {
            if index < COVERED {
                (index + 1) % COVERED
            } else {
                rng.index(clients)
            }
        })
        .collect();
    for split in 0..plan.payments / PAYMENTS_PER_SPLIT {
        owners[plan.payments + split] = owners[split * PAYMENTS_PER_SPLIT];
    }
    owners
}

pub fn invoices(
    plan: &Plan,
    seed: u64,
    clients: &[ClientRow],
    jobs: &[JobRow],
    stamps: &mut Stamps,
) -> Result<Invoicing, DomainError> {
    let mut rng = SplitMix64::stream(seed, "invoice");
    let mut line_rng = SplitMix64::stream(seed, "invoice_line");
    let owners = invoice_owners(plan, clients.len(), &mut rng);
    let billable = billable_jobs(jobs);
    let mut invoices = Vec::with_capacity(plan.invoices);
    let mut lines = Vec::with_capacity(plan.invoices * LINES_PER_INVOICE);
    for (index, owner) in owners.into_iter().enumerate() {
        let client = &clients[owner];
        let candidates = billable.get(&client.id).ok_or(DomainError::InvalidValue)?;
        let (id, created_at) = stamps.next()?;
        let mut total_minor = 0_i64;
        for line_no in 1..=LINES_PER_INVOICE {
            let job = candidates[line_rng.index(candidates.len())];
            total_minor = total_minor
                .checked_add(job.amount_minor)
                .ok_or(DomainError::Overflow)?;
            lines.push(line(id, line_no as u32, job, stamps)?);
        }
        let (base_total, fx_rate) = in_base(&client.default_currency, total_minor)?;
        invoices.push(InvoiceRow {
            id,
            code: HumanCode::new("IV", index as u64 + 1)?,
            client_id: client.id,
            status: rng.weighted(&UNPAID_STATUS_WEIGHTS).to_owned(),
            currency: client.default_currency.clone(),
            issue_date: created_at.date(),
            total_minor,
            base_currency: BASE_CURRENCY.to_owned(),
            base_total_minor: base_total.minor(),
            fx_rate,
            created_at,
        });
    }
    Ok(Invoicing { invoices, lines })
}

/// The jobs of each client whose amount is in a known currency.
fn billable_jobs(jobs: &[JobRow]) -> BTreeMap<RecordId, Vec<&JobRow>> {
    let mut billable = BTreeMap::<RecordId, Vec<&JobRow>>::new();
    for job in jobs.iter().filter(|job| job.currency != UNKNOWN_CURRENCY) {
        billable.entry(job.client_id).or_default().push(job);
    }
    billable
}

fn line(
    invoice_id: RecordId,
    line_no: u32,
    job: &JobRow,
    stamps: &mut Stamps,
) -> Result<InvoiceLineRow, DomainError> {
    let (id, _) = stamps.next()?;
    Ok(InvoiceLineRow {
        id,
        invoice_id,
        line_no,
        job_id: Some(job.id),
        description: job.title.clone(),
        quantity: job.quantity,
        unit_price_minor: job.unit_price_minor,
        amount_minor: job.amount_minor,
    })
}

/// The amount in the base currency, and the rate used when it is foreign.
fn in_base(currency: &str, minor: i64) -> Result<(Money, Option<Rate>), DomainError> {
    let table = CurrencyTable::builtin();
    let amount = Money::from_minor(table.get(currency)?, minor);
    if currency == BASE_CURRENCY {
        return Ok((amount, None));
    }
    let (_, text) = RATES
        .iter()
        .find(|(code, _)| *code == currency)
        .ok_or(DomainError::UnknownCurrency)?;
    let rate = Rate::parse(text)?;
    let base = convert(amount, rate, table.get(BASE_CURRENCY)?)?;
    Ok((base, Some(rate)))
}

/// What has been allocated to one invoice so far.
#[derive(Clone, Copy)]
struct Paid {
    minor: i64,
    base: Money,
}

/// Payment `p` settles invoice `p` in full. In each group of
/// [`PAYMENTS_PER_SPLIT`], the first payment also pays a third of one further
/// invoice and the second pays another third of it instead of its own.
pub fn settle(
    plan: &Plan,
    seed: u64,
    invoices: &mut [InvoiceRow],
    stamps: &mut Stamps,
) -> Result<Settlement, DomainError> {
    let mut rng = SplitMix64::stream(seed, "payment");
    let base_currency = CurrencyTable::builtin().get(BASE_CURRENCY)?;
    let nothing = Paid {
        minor: 0,
        base: Money::from_minor(base_currency, 0),
    };
    let mut paid = vec![nothing; invoices.len()];
    let mut payments = Vec::with_capacity(plan.payments);
    let mut allocations = Vec::new();
    for index in 0..plan.payments {
        let (id, created_at) = stamps.next()?;
        let targets = targets(plan, index, invoices);
        let mut amount_minor = 0_i64;
        for &(target, minor) in &targets {
            let invoice = &invoices[target];
            let base_total = Money::from_minor(base_currency, invoice.base_total_minor);
            let state = &mut paid[target];
            state.minor += minor;
            let share = cumulative_share(base_total, state.minor, invoice.total_minor, state.base)?;
            state.base = state.base.checked_add(share)?;
            amount_minor += minor;
            let (allocation_id, allocated_at) = stamps.next()?;
            allocations.push(AllocationRow {
                id: allocation_id,
                payment_id: id,
                invoice_id: invoice.id,
                currency: invoice.currency.clone(),
                amount_minor: minor,
                base_amount_minor: share.minor(),
                created_at: allocated_at,
            });
        }
        let payer = &invoices[targets[0].0];
        let (fee_kind, fee_minor) = fee(plan, index, &mut rng);
        payments.push(PaymentRow {
            id,
            code: HumanCode::new("PM", index as u64 + 1)?,
            client_id: payer.client_id,
            currency: payer.currency.clone(),
            amount_minor,
            received_on: created_at.date(),
            fee_kind: fee_kind.map(str::to_owned),
            fee_minor,
            created_at,
        });
    }
    for (invoice, state) in invoices.iter_mut().zip(paid) {
        if state.minor == invoice.total_minor {
            invoice.status = "paid".to_owned();
        } else if state.minor > 0 {
            invoice.status = "issued".to_owned();
        }
    }
    Ok(Settlement {
        payments,
        allocations,
    })
}

/// The invoices payment `index` pays, each with its amount.
fn targets(plan: &Plan, index: usize, invoices: &[InvoiceRow]) -> Vec<(usize, i64)> {
    let own = (index, invoices[index].total_minor);
    let split = plan.payments + index / PAYMENTS_PER_SPLIT;
    let partial = (split, invoices[split].total_minor / PARTIAL_DIVISOR);
    match index % PAYMENTS_PER_SPLIT {
        0 => vec![own, partial],
        1 => vec![partial],
        _ => vec![own],
    }
}

fn fee(plan: &Plan, index: usize, rng: &mut SplitMix64) -> (Option<&'static str>, Option<i64>) {
    let kind = if index == 0 {
        Some("bank")
    } else if plan.planted_payment(index) {
        Some(UNKNOWN_FEE_KIND)
    } else {
        rng.weighted(&FEE_WEIGHTS)
    };
    (kind, kind.map(|_| rng.up_to(MAX_FEE_MINOR)))
}
