//! Invoices with posted totals, payments and the links between them, with the
//! historical FX evidence of each side: complete, missing or conflicting.

use super::Error;
use super::csv::{Cell, Sheet, text};
use super::money::{Cur, base_minor, country, invoice_client};
use super::numbers::{Locale, dated, decimal, month_after, rate};
use super::parties::{ITALIAN, client_id};
use super::work::{INVOICES, ISO, invoice_id};

/// The euro total the oracle states for the 36 euro invoices.
pub const EUR_POSTED_TOTAL: i64 = 123_456;

/// How a missing rate is written.
#[derive(Debug, Clone, Copy)]
enum Missing {
    EmptyRate,
    QuestionMark,
    NullRate,
}

/// What a document says about its own conversion to euro.
#[derive(Debug, Clone, Copy)]
enum Evidence {
    /// Rate (ten-thousandths) and posted euro cents agree.
    Complete {
        rate: i64,
        base: i64,
    },
    /// Both are present and disagree.
    Conflicting {
        rate: i64,
        base: i64,
    },
    Missing(Missing),
}

impl Evidence {
    fn complete(cur: Cur, total: i64, rate: i64) -> Self {
        Self::Complete {
            rate,
            base: base_minor(total, cur, rate),
        }
    }

    /// The posted base is one euro off what the rate gives.
    fn conflicting(cur: Cur, total: i64, rate: i64) -> Self {
        Self::Conflicting {
            rate,
            base: base_minor(total, cur, rate) + 100,
        }
    }

    fn cells(self) -> (Cell, Cell) {
        match self {
            Self::Complete { rate: r, base } | Self::Conflicting { rate: r, base } => (
                text(rate(r, Locale::It)),
                text(decimal(base, 2, Locale::It)),
            ),
            Self::Missing(Missing::EmptyRate) => (Cell::Empty, Cell::Null),
            Self::Missing(Missing::QuestionMark) => (text("?"), Cell::Null),
            Self::Missing(Missing::NullRate) => (Cell::Null, Cell::Null),
        }
    }
}

struct Invoice {
    number: usize,
    cur: Cur,
    total: i64,
    evidence: Evidence,
    status: &'static str,
}

struct Payment {
    id: usize,
    client: usize,
    cur: Cur,
    gross: i64,
    evidence: Evidence,
    /// Invoice number and allocated minor units.
    links: Vec<(usize, i64)>,
}

/// Invoices 7 to 10 and 17 are hand-chosen anchors of FIN-FX-T06.
fn anchor(number: usize) -> Option<(i64, Evidence, &'static str)> {
    let (usd, gbp, jpy) = (Cur::Usd, Cur::Gbp, Cur::Jpy);
    match number {
        7 => Some((100_000, Evidence::complete(usd, 100_000, 9_200), "P")),
        8 => Some((50_000, Evidence::complete(gbp, 50_000, 11_700), "R")),
        9 => Some((60_000, Evidence::Missing(Missing::EmptyRate), "P")),
        10 => Some((100_000, Evidence::complete(jpy, 100_000, 61), "P")),
        17 => Some((40_000, Evidence::conflicting(usd, 40_000, 9_600), "P")),
        _ => None,
    }
}

fn is_paid(number: usize) -> bool {
    number % 4 == 1 || [7, 8, 10].contains(&number)
}

fn invoice_rate(number: usize, cur: Cur) -> i64 {
    let n = number as i64;
    match cur {
        Cur::Eur => 10_000,
        Cur::Usd => 9_000 + 100 * (n % 7),
        Cur::Gbp => 11_500 + 100 * (n % 5),
        Cur::Jpy => 58 + n % 5,
    }
}

fn invoice_total(number: usize, cur: Cur) -> i64 {
    let n = number as i64;
    match cur {
        Cur::Eur => 1_000 + n * 7_919 % 4_000,
        Cur::Usd => 20_000 + n * 977 % 30_000,
        Cur::Gbp => 15_000 + n * 811 % 25_000,
        Cur::Jpy => 5_000 + n * 1_237 % 90_000,
    }
}

fn plain_invoice(number: usize, cur: Cur) -> Invoice {
    let total = invoice_total(number, cur);
    let rate = invoice_rate(number, cur);
    let evidence = match (cur, number) {
        (Cur::Eur, _) => Evidence::complete(cur, total, rate),
        (_, n) if n % 9 == 0 => Evidence::Missing(
            [Missing::EmptyRate, Missing::QuestionMark, Missing::NullRate][n / 9 % 3],
        ),
        (_, n) if n % 13 == 0 => Evidence::conflicting(cur, total, rate),
        _ => Evidence::complete(cur, total, rate),
    };
    Invoice {
        number,
        cur,
        total,
        evidence,
        status: if is_paid(number) { "P" } else { "I" },
    }
}

fn invoices() -> Result<Vec<Invoice>, Error> {
    let mut all: Vec<Invoice> = (1..=INVOICES)
        .map(|number| {
            let cur = country(invoice_client(number)).1;
            match anchor(number) {
                Some((total, evidence, status)) => Invoice {
                    number,
                    cur,
                    total,
                    evidence,
                    status,
                },
                None => plain_invoice(number, cur),
            }
        })
        .collect();
    all[32].status = "Q7";
    balance_euro_total(&mut all)?;
    Ok(all)
}

/// The last euro invoice absorbs the difference, so the oracle's euro total
/// holds by construction.
fn balance_euro_total(all: &mut [Invoice]) -> Result<(), Error> {
    let euro: Vec<usize> = (0..all.len()).filter(|&i| all[i].cur == Cur::Eur).collect();
    let last = *euro.last().ok_or(Error::Balance)?;
    let others: i64 = euro
        .iter()
        .filter(|&&i| i != last)
        .map(|&i| all[i].total)
        .sum();
    let remainder = EUR_POSTED_TOTAL - others;
    if !(1_000..=9_000).contains(&remainder) {
        return Err(Error::Balance);
    }
    all[last].total = remainder;
    all[last].evidence = Evidence::complete(Cur::Eur, remainder, 10_000);
    Ok(())
}

fn payment_evidence(invoice: &Invoice) -> Evidence {
    let (cur, total, n) = (invoice.cur, invoice.total, invoice.number);
    let allocated = if n == 8 { 30_000 } else { total };
    match n {
        7 | 9 | 17 => Evidence::complete(cur, allocated, 9_500),
        8 => Evidence::complete(cur, allocated, 12_000),
        10 => Evidence::complete(cur, allocated, 59),
        29 => Evidence::Missing(Missing::QuestionMark),
        37 => Evidence::conflicting(cur, allocated, invoice_rate(n, cur) + 100),
        _ => {
            let shift = if cur == Cur::Eur {
                0
            } else {
                100 * (n as i64 % 5 - 2)
            };
            Evidence::complete(cur, allocated, invoice_rate(n, cur) + shift)
        }
    }
}

/// One payment per paid invoice, three payments that each settle two euro
/// invoices of one client, and one payment with no link at all.
fn payments(all: &[Invoice]) -> Vec<Payment> {
    let mut out = Vec::new();
    for invoice in all.iter().filter(|i| is_paid(i.number)) {
        let allocated = if invoice.number == 8 {
            30_000
        } else {
            invoice.total
        };
        out.push(Payment {
            id: invoice.number,
            client: invoice_client(invoice.number),
            cur: invoice.cur,
            gross: allocated,
            evidence: payment_evidence(invoice),
            links: vec![(invoice.number, allocated)],
        });
    }
    for k in 0..3 {
        let pair = [2 + k, 42 + k];
        let links: Vec<(usize, i64)> = pair.iter().map(|&n| (n, all[n - 1].total)).collect();
        let gross = links.iter().map(|(_, amount)| amount).sum();
        out.push(Payment {
            id: 102 + k,
            client: invoice_client(2 + k),
            cur: Cur::Eur,
            gross,
            evidence: Evidence::complete(Cur::Eur, gross, 10_000),
            links,
        });
    }
    out.push(Payment {
        id: 201,
        client: 4,
        cur: Cur::Eur,
        gross: 5_000,
        evidence: Evidence::complete(Cur::Eur, 5_000, 10_000),
        links: Vec::new(),
    });
    out
}

pub struct Finance {
    pub invoices: Sheet,
    pub payments: Sheet,
    pub links: Sheet,
}

pub fn finance() -> Result<Finance, Error> {
    let all = invoices()?;
    let paid = payments(&all);
    Ok(Finance {
        invoices: invoice_sheet(&all),
        payments: payment_sheet(&paid),
        links: link_sheet(&paid),
    })
}

fn invoice_sheet(all: &[Invoice]) -> Sheet {
    let header = [
        "ID",
        "NUMBER",
        "CLIENT_ID",
        "STATUS",
        "CURRENCY",
        "TOTAL",
        "RATE",
        "TOTAL_B",
        "ISSUED",
        "DUE",
    ];
    let mut sheet = Sheet::new(ITALIAN, &header);
    for invoice in all {
        let n = invoice.number;
        let (rate_cell, base_cell) = invoice.evidence.cells();
        sheet.push(vec![
            text(invoice_id(n)),
            text(format!("A-{n}")),
            text(client_id(invoice_client(n))),
            text(invoice.status),
            text(invoice.cur.code()),
            text(decimal(invoice.total, invoice.cur.scale(), Locale::It)),
            rate_cell,
            base_cell,
            text(dated(n, Locale::It)),
            if n % 8 == 0 {
                Cell::Empty
            } else if n % 15 == 0 {
                Cell::Null
            } else {
                text(month_after(n, Locale::It))
            },
        ]);
    }
    sheet
}

fn payment_sheet(all: &[Payment]) -> Sheet {
    let header = [
        "ID",
        "CLIENT_ID",
        "CURRENCY",
        "GROSS",
        "RATE",
        "TOTAL_B",
        "PAID_ON",
        "METHOD",
    ];
    let mut sheet = Sheet::new(ITALIAN, &header);
    for payment in all {
        let (rate_cell, base_cell) = payment.evidence.cells();
        sheet.push(vec![
            text(payment_id(payment.id)),
            text(client_id(payment.client)),
            text(payment.cur.code()),
            text(decimal(payment.gross, payment.cur.scale(), Locale::It)),
            rate_cell,
            base_cell,
            text(paid_on(payment)),
            text(if payment.id == 13 {
                "Z9"
            } else {
                ["B", "C"][payment.id % 2]
            }),
        ]);
    }
    sheet
}

fn link_sheet(all: &[Payment]) -> Sheet {
    let mut sheet = Sheet::new(
        ISO,
        &["ID", "PAYMENT_ID", "INVOICE_ID", "AMOUNT", "CURRENCY"],
    );
    let mut counter = 0;
    for payment in all {
        for &(number, amount) in &payment.links {
            counter += 1;
            sheet.push(vec![
                text(format!("LNK-{counter:04}")),
                text(payment_id(payment.id)),
                text(invoice_id(number)),
                text(decimal(amount, payment.cur.scale(), Locale::Iso)),
                text(payment.cur.code()),
            ]);
        }
    }
    sheet
}

/// The day the first settled invoice falls due; the unlinked payment has its own.
fn paid_on(payment: &Payment) -> String {
    match payment.links.first() {
        Some(&(number, _)) => month_after(number, Locale::It),
        None => dated(payment.id, Locale::It),
    }
}

fn payment_id(id: usize) -> String {
    format!("PAY-{id:04}")
}
