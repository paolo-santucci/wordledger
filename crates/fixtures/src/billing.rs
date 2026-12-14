//! Which jobs are billed together, and the invoices and credit notes made of
//! them. Every amount comes from `wl_domain::finance`; the cases to plant are
//! chosen by the position of the invoice.

use std::collections::BTreeMap;

use wl_domain::finance::codes::{ComponentKind, DocumentKind, ResetPeriod};
use wl_domain::finance::{
    Calculation, ComponentInput, ComponentValue, CreditLine, CreditPosition, CreditScope,
    CreditableComponent, CreditableInvoice, CreditableLine, FinanceError, NumberFormat, Percent,
    calculate, calculate_credit, split_credit,
};
use wl_domain::{
    BusinessRows, ClientDetailRow, ClientRow, CodeSet, Currency, DomainError, FinComponentRow,
    FinCreditNoteIssueRow, FinCreditNoteLineRow, FinCreditNoteRow, FinDocumentNumberRow,
    FinInvoiceIssueRow, FinInvoiceLineRow, FinInvoiceRow, FinJobBillingRow, FinNumberingCounterRow,
    FinNumberingSequenceRow, FinPostingRow, FinVoidRow, FinanceRows, HumanCode, JobDetailRow,
    JobRow, Money, RecordId, UtcTimestamp,
};

use crate::parties::UNKNOWN_CURRENCY;
use crate::rng::Stamps;
use crate::settlement::{Books, Owner, currency_of};
use crate::sizes::{LINES_PER_INVOICE, Plan};

const PAYMENT_TERMS_DAYS: u32 = 30;
const CALCULATION_POLICY: &str = "fin-calc/1";
const COMPLETED_STATUS: &str = "delivered";
const TAX_PERCENT: &str = "22";
const DISCOUNT_PERCENT: &str = "5";
/// In the minor units of the invoice currency.
const EXPENSE_MINOR: i64 = 200;
const INVOICES_PER_DISCOUNT: usize = 5;
const INVOICES_PER_EXPENSE: usize = 7;
/// A partial payment is this fraction of its invoice.
const PARTIAL_DIVISOR: i64 = 3;

/// What happens to an invoice after it is drafted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Draft,
    Unpaid,
    Paid {
        with_fee: bool,
    },
    PartiallyPaid,
    PaidInAnotherCurrency,
    /// Voided, then billed again on a correction.
    Rebilled,
    /// Paid, credited and refunded.
    Refunded,
    /// Credited before any payment.
    Reduced,
    /// Partly settled by the one receipt known only net of its fee.
    NetOnly,
}

/// One case per position in each run of ten invoices.
fn case(index: usize) -> Case {
    const FIRST_NET_ONLY: usize = 9;
    match index % 10 {
        0 => Case::Paid { with_fee: true },
        1 | 6 => Case::Paid { with_fee: false },
        2 => Case::PartiallyPaid,
        3 => Case::Rebilled,
        4 => Case::PaidInAnotherCurrency,
        5 => Case::Refunded,
        7 => Case::Draft,
        8 => Case::Reduced,
        _ if index == FIRST_NET_ONLY => Case::NetOnly,
        _ => Case::Unpaid,
    }
}

/// The finance arithmetic on generated values only fails out of range.
pub fn exact<T>(result: Result<T, FinanceError>) -> Result<T, DomainError> {
    result.map_err(|error| match error {
        FinanceError::Domain(domain) => domain,
        _ => DomainError::InvalidValue,
    })
}

/// The jobs of one invoice: completed, priced, of one client and billed nowhere
/// else.
struct Group<'a> {
    client: &'a ClientRow,
    jobs: Vec<&'a JobRow>,
}

/// The first group of every client, then every second one, and so on.
fn groups<'a>(plan: &Plan, clients: &'a [ClientRow], jobs: &'a [JobRow]) -> Vec<Group<'a>> {
    let mut billable = BTreeMap::<RecordId, Vec<&JobRow>>::new();
    let completed = jobs.iter().filter(|job| {
        job.status == COMPLETED_STATUS && job.currency != UNKNOWN_CURRENCY && job.amount_minor > 0
    });
    for job in completed {
        billable.entry(job.client_id).or_default().push(job);
    }
    let rounds = billable.values().map(|jobs| jobs.len()).max().unwrap_or(0);
    (0..rounds.div_ceil(LINES_PER_INVOICE))
        .flat_map(|round| {
            let billable = &billable;
            clients.iter().filter_map(move |client| {
                let jobs = billable.get(&client.id)?;
                let chunk = jobs.chunks(LINES_PER_INVOICE).nth(round)?;
                Some(Group {
                    client,
                    jobs: chunk.to_vec(),
                })
            })
        })
        .take(plan.invoices)
        .collect()
}

/// What payments and credit notes need to know of an issued invoice.
pub struct Issued {
    pub id: RecordId,
    pub client_id: RecordId,
    pub total: Money,
    pub base_total: Money,
    fx_snapshot_id: Option<RecordId>,
    lines: Vec<(RecordId, Money)>,
    components: Vec<(RecordId, CreditableComponent)>,
}

/// A draft and what issuing it calculates from.
struct Drafted<'a> {
    position: usize,
    client: &'a ClientRow,
    lines: Vec<(RecordId, Money)>,
    components: Vec<ComponentInput>,
}

/// The numbering sequence of one document kind and what its periods reached.
struct Sequence {
    id: RecordId,
    format: NumberFormat,
    reached: BTreeMap<String, u64>,
}

struct Biller<'a> {
    books: Books<'a>,
    details: BTreeMap<RecordId, &'a JobDetailRow>,
    client_details: BTreeMap<RecordId, &'a ClientDetailRow>,
    invoice_numbers: Option<Sequence>,
    credit_numbers: Option<Sequence>,
}

/// The finance rows of the dataset. Jobs and their details must be final.
pub fn finance(
    plan: &Plan,
    clients: &[ClientRow],
    jobs: &[JobRow],
    business: &BusinessRows,
    stamps: &mut Stamps,
) -> Result<FinanceRows, DomainError> {
    let mut biller = Biller {
        books: Books::open(stamps)?,
        details: (business.job_details.iter())
            .map(|detail| (detail.job_id, detail))
            .collect(),
        client_details: (business.client_details.iter())
            .map(|detail| (detail.client_id, detail))
            .collect(),
        invoice_numbers: None,
        credit_numbers: None,
    };
    for (index, group) in groups(plan, clients, jobs).iter().enumerate() {
        biller.bill(index, group)?;
    }
    biller.close()
}

impl Biller<'_> {
    fn bill(&mut self, index: usize, group: &Group<'_>) -> Result<(), DomainError> {
        let case = case(index);
        if case == Case::Draft {
            self.draft(index, group, None, true)?;
            return Ok(());
        }
        if case == Case::Rebilled {
            let replaced = self.draft(index, group, None, false)?;
            let voided = self.issue(&replaced)?;
            self.void(replaced.position)?;
            let correction = self.draft(index, group, Some(voided.id), true)?;
            self.issue(&correction)?;
            return Ok(());
        }
        let drafted = self.draft(index, group, None, true)?;
        let invoice = self.issue(&drafted)?;
        self.settle(case, &invoice)
    }

    fn settle(&mut self, case: Case, invoice: &Issued) -> Result<(), DomainError> {
        let third = (invoice.total.minor() / PARTIAL_DIVISOR).max(1);
        let third = Money::from_minor(invoice.total.currency(), third);
        match case {
            Case::Paid { with_fee } => self.books.pay(invoice, invoice.total, with_fee),
            Case::PartiallyPaid => self.books.pay(invoice, third, false),
            Case::PaidInAnotherCurrency => self.books.pay_across(invoice),
            Case::NetOnly => self.books.receive_net(invoice, third),
            Case::Refunded => {
                self.books.pay(invoice, invoice.total, false)?;
                self.credit(invoice, invoice.total)
            }
            Case::Reduced => self.credit(invoice, Money::zero(invoice.total.currency())),
            Case::Draft | Case::Unpaid | Case::Rebilled => Ok(()),
        }
    }

    /// Adds a draft invoice with its lines and components. `bills` reserves its
    /// jobs.
    fn draft<'g>(
        &mut self,
        index: usize,
        group: &Group<'g>,
        corrects_invoice_id: Option<RecordId>,
        bills: bool,
    ) -> Result<Drafted<'g>, DomainError> {
        let (id, created_at) = self.books.stamps.next()?;
        let position = self.books.rows.invoices.len();
        let currency = currency_of(&group.client.default_currency)?;
        let mut lines = Vec::with_capacity(group.jobs.len());
        for (number, job) in (1..).zip(&group.jobs) {
            let line = self.line(id, number, job)?;
            if bills {
                self.books.rows.job_billing.push(FinJobBillingRow {
                    job_id: job.id,
                    invoice_id: id,
                    line_id: line.id,
                    since: created_at,
                });
            }
            lines.push((line.id, Money::from_minor(currency, line.amount_minor)));
            self.books.rows.invoice_lines.push(line);
        }
        let components = components(index, currency)?;
        for (number, input) in (1..).zip(&components) {
            let (component_id, _) = self.books.stamps.next()?;
            self.books.rows.components.push(FinComponentRow {
                invoice_id: Some(id),
                ..component_row(component_id, number, input)
            });
        }
        self.books.rows.invoices.push(FinInvoiceRow {
            id,
            code: HumanCode::new("IV", position as u64 + 1)?,
            client_id: group.client.id,
            currency: group.client.default_currency.clone(),
            corrects_invoice_id,
            notes: None,
            entered_due_on: None,
            ledger_seq: 0,
            credit_seq: 0,
            created_at,
            issue: None,
        });
        Ok(Drafted {
            position,
            client: group.client,
            lines,
            components,
        })
    }

    fn line(
        &mut self,
        invoice_id: RecordId,
        position: u32,
        job: &JobRow,
    ) -> Result<FinInvoiceLineRow, DomainError> {
        let (id, _) = self.books.stamps.next()?;
        // A job of an earlier schema has no pricing snapshot.
        let pricing = self.details.get(&job.id).map(|detail| &detail.pricing);
        let unit = pricing.and_then(|pricing| pricing.unit.as_ref());
        Ok(FinInvoiceLineRow {
            id,
            invoice_id,
            position,
            job_id: job.id,
            job_code: job.code.clone(),
            description: job.title.clone(),
            pricing_mode: pricing.map(|pricing| pricing.mode.clone()),
            rate: pricing.and_then(|pricing| pricing.rate.clone()),
            quantity: job.quantity,
            unit_kind: unit.map(|unit| unit.kind.clone()),
            unit_name: unit.map(|unit| unit.name.clone()),
            price_source: pricing.map_or_else(
                || "legacy".to_owned(),
                |pricing| pricing.price_source.clone(),
            ),
            amount_minor: job.amount_minor,
        })
    }

    /// Writes the calculated amounts, the number and the frozen client facts of
    /// the draft added last.
    fn issue(&mut self, drafted: &Drafted<'_>) -> Result<Issued, DomainError> {
        let (_, issued_at) = self.books.stamps.next()?;
        let id = self.books.rows.invoices[drafted.position].id;
        let currency = currency_of(&drafted.client.default_currency)?;
        let amounts: Vec<Money> = drafted.lines.iter().map(|(_, amount)| *amount).collect();
        let calculation = exact(calculate(currency, &amounts, None, &drafted.components))?;
        let components = self.post_components(drafted.components.len(), &calculation)?;
        let (fx_snapshot_id, base_total) = self.books.invoice_base(calculation.total, issued_at)?;
        let number_id = self.number(DocumentKind::Invoice, issued_at)?;
        let due_on = (issued_at.date())
            .checked_add_days(i64::from(PAYMENT_TERMS_DAYS))
            .ok_or(DomainError::InvalidValue)?;
        let detail = self.client_details.get(&drafted.client.id);
        self.books.rows.invoices[drafted.position].issue = Some(FinInvoiceIssueRow {
            posting: posting(
                number_id,
                issued_at,
                &calculation,
                fx_snapshot_id,
                base_total,
            ),
            due_on,
            client_name: drafted.client.display_name.clone(),
            client_company: detail.and_then(|detail| detail.company.clone()),
            client_address: None,
            client_country: detail.and_then(|detail| detail.country.clone()),
            client_vat_id: detail.and_then(|detail| detail.vat_id.clone()),
            client_tax_code: None,
            payment_terms_days: Some(PAYMENT_TERMS_DAYS),
            voided: None,
        });
        self.books
            .open_ledger(Owner::Invoice(id), calculation.total, Some(base_total))?;
        Ok(Issued {
            id,
            client_id: drafted.client.id,
            total: calculation.total,
            base_total,
            fx_snapshot_id,
            lines: drafted.lines.clone(),
            components,
        })
    }

    /// Writes basis and amount on the last `entered` component rows, and
    /// returns what a credit note can credit of them.
    fn post_components(
        &mut self,
        entered: usize,
        calculation: &Calculation,
    ) -> Result<Vec<(RecordId, CreditableComponent)>, DomainError> {
        let first = self.books.rows.components.len() - entered;
        let rows = self.books.rows.components[first..].iter_mut();
        rows.enumerate()
            .map(|(position, row)| {
                let calculated = (calculation.components.iter())
                    .find(|component| component.source == Some(position))
                    .ok_or(DomainError::InvalidValue)?;
                row.basis_minor = Some(calculated.basis.minor());
                row.amount_minor = Some(calculated.amount.minor());
                let creditable = CreditableComponent {
                    kind: calculated.kind,
                    value: calculated.value,
                    taxable: calculated.taxable,
                    amount: calculated.amount,
                    credited: Money::zero(calculated.amount.currency()),
                };
                Ok((row.id, creditable))
            })
            .collect()
    }

    fn void(&mut self, position: usize) -> Result<(), DomainError> {
        let (_, at) = self.books.stamps.next()?;
        let issue = self.books.rows.invoices[position].issue.as_mut();
        issue.ok_or(DomainError::InvalidValue)?.voided = Some(FinVoidRow {
            on: at.date(),
            at,
            reason: "Dati del cliente errati".to_owned(),
        });
        Ok(())
    }

    /// Issues a credit note for half of the first line. It first reduces what
    /// is still unpaid of `paid`, and refunds the rest.
    fn credit(&mut self, invoice: &Issued, paid: Money) -> Result<(), DomainError> {
        let (id, created_at) = self.books.stamps.next()?;
        let currency = invoice.total.currency();
        let zero = Money::zero(currency);
        let &(line_id, line_amount) = invoice.lines.first().ok_or(DomainError::InvalidValue)?;
        let half = Money::from_minor(currency, (line_amount.minor() / 2).max(1));
        let lines: Vec<CreditableLine> = (invoice.lines.iter())
            .map(|&(_, amount)| CreditableLine {
                amount,
                credited: zero,
            })
            .collect();
        let components: Vec<CreditableComponent> =
            invoice.components.iter().map(|(_, c)| *c).collect();
        let creditable = CreditableInvoice {
            total: invoice.total,
            credited_total: zero,
            lines: &lines,
            components: &components,
        };
        let entered = [CreditLine {
            line: 0,
            amount: half,
        }];
        let credit = exact(calculate_credit(&creditable, CreditScope::Lines(&entered)))?;
        let calculation = credit.calculation;
        let split = exact(split_credit(
            calculation.total,
            &CreditPosition {
                invoice_total: invoice.total,
                invoice_base: invoice.base_total,
                prior_credits: zero,
                outstanding: invoice.total.checked_sub(paid)?,
                cash_received: paid,
                refundable_granted: zero,
            },
        ))?;
        self.credit_note_rows(id, invoice, line_id, half, &calculation)?;
        let number_id = self.number(DocumentKind::CreditNote, created_at)?;
        let posting = posting(
            number_id,
            created_at,
            &calculation,
            invoice.fx_snapshot_id,
            split.base_total,
        );
        let sequence = self.books.rows.credit_notes.len() as u64 + 1;
        self.books.rows.credit_notes.push(FinCreditNoteRow {
            id,
            code: HumanCode::new("CN", sequence)?,
            invoice_id: invoice.id,
            client_id: invoice.client_id,
            scope: "lines".to_owned(),
            currency: currency.code().as_str().to_owned(),
            notes: None,
            ledger_seq: 0,
            created_at,
            issue: Some(FinCreditNoteIssueRow {
                posting,
                reduction_minor: split.reduction.minor(),
                refundable_minor: split.refundable.minor(),
                credit_seq: 1,
                voided: None,
            }),
        });
        let note = Owner::CreditNote(id);
        self.books
            .open_ledger(note, calculation.total, Some(split.base_total))?;
        if split.reduction.minor() > 0 {
            self.books.reduce(invoice, note, split.reduction)?;
        }
        if split.refundable.minor() > 0 {
            self.books
                .refund(invoice.client_id, note, split.refundable)?;
        }
        Ok(())
    }

    fn credit_note_rows(
        &mut self,
        credit_note_id: RecordId,
        invoice: &Issued,
        invoice_line_id: RecordId,
        amount: Money,
        calculation: &Calculation,
    ) -> Result<(), DomainError> {
        let (id, _) = self.books.stamps.next()?;
        self.books
            .rows
            .credit_note_lines
            .push(FinCreditNoteLineRow {
                id,
                credit_note_id,
                invoice_line_id,
                amount_minor: amount.minor(),
            });
        for (number, component) in (1..).zip(&calculation.components) {
            let (id, _) = self.books.stamps.next()?;
            let source = component.source.ok_or(DomainError::InvalidValue)?;
            let input = ComponentInput {
                kind: component.kind,
                value: component.value,
                taxable: component.taxable,
            };
            self.books.rows.components.push(FinComponentRow {
                credit_note_id: Some(credit_note_id),
                basis_minor: Some(component.basis.minor()),
                amount_minor: Some(component.amount.minor()),
                source_component_id: invoice.components.get(source).map(|(id, _)| *id),
                ..component_row(id, number, &input)
            });
        }
        Ok(())
    }

    /// Draws the next legal number of the global sequence of `kind`.
    fn number(&mut self, kind: DocumentKind, at: UtcTimestamp) -> Result<RecordId, DomainError> {
        let sequence = match kind {
            DocumentKind::Invoice => &mut self.invoice_numbers,
            DocumentKind::CreditNote => &mut self.credit_numbers,
        };
        if sequence.is_none() {
            let (id, created_at) = self.books.stamps.next()?;
            let format = NumberFormat::default_for(kind);
            self.books
                .rows
                .numbering_sequences
                .push(sequence_row(id, kind, created_at));
            *sequence = Some(Sequence {
                id,
                format,
                reached: BTreeMap::new(),
            });
        }
        let sequence = sequence.as_mut().ok_or(DomainError::InvalidValue)?;
        let period = sequence.format.period_key(at.date());
        let reached = sequence.reached.entry(period.clone()).or_default();
        *reached += 1;
        let value = i64::try_from(*reached).map_err(|_| DomainError::Overflow)?;
        let number = sequence.format.render(at.date(), *reached);
        let sequence_id = sequence.id;
        let (id, _) = self.books.stamps.next()?;
        self.books.rows.document_numbers.push(FinDocumentNumberRow {
            id,
            document_kind: kind.code().to_owned(),
            number,
            origin: "issued".to_owned(),
            sequence_id: Some(sequence_id),
            period_key: Some(period),
            value: Some(value),
            allocated_at: at,
        });
        Ok(id)
    }

    /// Writes the counters and ledger positions the rows reached.
    fn close(mut self) -> Result<FinanceRows, DomainError> {
        for sequence in [&self.invoice_numbers, &self.credit_numbers]
            .into_iter()
            .flatten()
        {
            for (period, reached) in &sequence.reached {
                let next = i64::try_from(reached + 1).map_err(|_| DomainError::Overflow)?;
                self.books
                    .rows
                    .numbering_counters
                    .push(FinNumberingCounterRow {
                        sequence_id: sequence.id,
                        period_key: period.clone(),
                        next_value: next,
                    });
            }
        }
        Ok(self.books.close())
    }
}

/// The components entered on invoice `index`: always a tax, sometimes a
/// discount and an untaxed expense.
fn components(index: usize, currency: Currency) -> Result<Vec<ComponentInput>, DomainError> {
    let percent = |kind, text| -> Result<ComponentInput, DomainError> {
        Ok(ComponentInput {
            kind,
            value: ComponentValue::Percent(exact(Percent::parse(text))?),
            taxable: false,
        })
    };
    let mut components = Vec::new();
    if index.is_multiple_of(INVOICES_PER_DISCOUNT) {
        components.push(percent(ComponentKind::Discount, DISCOUNT_PERCENT)?);
    }
    components.push(percent(ComponentKind::Tax, TAX_PERCENT)?);
    if index.is_multiple_of(INVOICES_PER_EXPENSE) {
        components.push(ComponentInput {
            kind: ComponentKind::Expense,
            value: ComponentValue::Fixed(Money::from_minor(currency, EXPENSE_MINOR)),
            taxable: false,
        });
    }
    Ok(components)
}

/// A component as entered: its amounts are written at issue.
fn component_row(id: RecordId, position: u32, input: &ComponentInput) -> FinComponentRow {
    let (percent, fixed_minor) = match input.value {
        ComponentValue::Percent(percent) => (Some(percent.to_canonical_string()), None),
        ComponentValue::Fixed(amount) => (None, Some(amount.minor())),
    };
    let label = match input.kind {
        ComponentKind::Discount => "Sconto",
        ComponentKind::Tax => "IVA",
        _ => "Marca da bollo",
    };
    FinComponentRow {
        id,
        invoice_id: None,
        credit_note_id: None,
        position,
        kind: input.kind.code().to_owned(),
        label: label.to_owned(),
        percent,
        fixed_minor,
        taxable: input.taxable,
        basis_minor: None,
        amount_minor: None,
        source_component_id: None,
    }
}

fn sequence_row(id: RecordId, kind: DocumentKind, at: UtcTimestamp) -> FinNumberingSequenceRow {
    // The text of `NumberFormat::default_for`.
    let prefix = match kind {
        DocumentKind::Invoice => "{YYYY}-",
        DocumentKind::CreditNote => "NC-{YYYY}-",
    };
    FinNumberingSequenceRow {
        id,
        document_kind: kind.code().to_owned(),
        client_id: None,
        prefix: prefix.to_owned(),
        suffix: String::new(),
        min_digits: 4,
        reset_period: ResetPeriod::Yearly.code().to_owned(),
        archived_at: None,
        created_at: at,
    }
}

fn posting(
    number_id: RecordId,
    at: UtcTimestamp,
    calculation: &Calculation,
    fx_snapshot_id: Option<RecordId>,
    base_total: Money,
) -> FinPostingRow {
    FinPostingRow {
        number_id,
        issue_on: at.date(),
        issued_at: at,
        scale: calculation.total.currency().scale(),
        base_currency: base_total.currency().code().as_str().to_owned(),
        base_scale: base_total.currency().scale(),
        fx_snapshot_id,
        lines_total_minor: calculation.lines_total.minor(),
        net_minor: calculation.net.minor(),
        tax_basis_minor: calculation.tax_basis.minor(),
        tax_total_minor: calculation.tax_total.minor(),
        total_minor: calculation.total.minor(),
        base_total_minor: base_total.minor(),
        calc_policy: CALCULATION_POLICY.to_owned(),
    }
}
