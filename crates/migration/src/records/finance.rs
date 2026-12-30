//! Invoices: posted documents, drafts, and the read-only records of what the
//! source gives too little evidence to post.

use std::collections::{BTreeMap, BTreeSet};

use wl_backend_api::ReviewReason;
use wl_domain::finance::codes::{ComponentKind, RateDirection, RateSource};
use wl_domain::finance::{
    CalculatedComponent, Calculation, ComponentInput, ComponentValue, LedgerEntry, calculate,
};
use wl_domain::{
    CivilDate, CodeSet, Currency, FinComponentRow, FinInvoiceIssueRow, FinInvoiceLineRow,
    FinInvoiceRow, FinJobBillingRow, FinPostingRow, FinRateSnapshotRow, FinVoidRow, HumanCode,
    InvoiceLineRow, InvoiceRow, InvoiceStatus, Money, Quantity, Rate, RecordId, convert,
};

use super::components::PostedComponents;
use super::parties::Party;
use super::row::Row;
use super::work::Job;
use super::{Converter, SourceNumber, refused};
use crate::stage::{StageError, derive_id};

pub(super) const INVOICE: &[&str] = &[
    "source_id",
    "client_source_id",
    "number",
    "status",
    "final",
    "void",
    "currency",
    "posted_total",
    "rate",
    "posted_base",
    "issued_on",
    "due_on",
    "notes",
    "discount1_total",
    "discount1_value",
    "discount1_label",
    "discount2_total",
    "discount2_value",
    "discount2_label",
    "tax1_total",
    "tax1_value",
    "tax1_label",
    "tax2_total",
    "tax2_value",
    "tax2_label",
    "expense_total",
    "expense_label",
    "adjust_total",
    "adjusted_on",
    "adjust_notes",
    "settled_total",
    "credited_total",
];

/// The policy every posted invoice is calculated under; the posted totals of
/// an import satisfy it because the adjustment closes any difference.
const CALC_POLICY: &str = "fin-calc/1";
/// What an adjustment, a void and a note made by the import are labelled with.
pub(super) const ORIGIN: &str = "TO3000";
/// The longest document number kept, in bytes.
const MAX_NUMBER_BYTES: usize = 64;
const SINGLE: &str = "1";

/// Where an invoice was loaded.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// Issued, at this position of the invoice rows.
    Posted(usize),
    /// Voided or not yet issued: it takes no payment.
    Closed,
    /// A record of an earlier schema.
    ReadOnly,
}

/// What payments take from a loaded invoice.
pub(super) struct Invoice {
    pub(super) id: RecordId,
    pub(super) client: RecordId,
    pub(super) place: Place,
    pub(super) total: Option<Money>,
    pub(super) base: Option<Money>,
    pub(super) issue_on: Option<CivilDate>,
    pub(super) marked_paid: bool,
    pub(super) entries: Vec<LedgerEntry>,
}

/// What the source says a foreign amount is worth in the base currency.
#[derive(Clone, Copy, Default)]
pub(super) struct Evidence {
    pub(super) base: Option<Money>,
    pub(super) rate: Option<Rate>,
}

/// The facts of an invoice row that decide what it becomes.
struct Facts {
    client: Party,
    currency: Currency,
    status: Option<InvoiceStatus>,
    written_status: Option<String>,
    void: bool,
    number: Option<SourceNumber>,
    issue_on: Option<CivilDate>,
}

/// The jobs an invoice bills and the difference to its total.
struct Lines<'j> {
    jobs: Vec<&'j Job>,
    calculation: Calculation,
    /// By position in the components the calculation was given.
    labels: Vec<Option<String>>,
    /// The amounts of the source do not explain its total.
    adjusted: bool,
}

impl Converter<'_> {
    /// Reads every document number first: none may repeat for a client, and the internal
    /// codes start after any that is written like one.
    pub(super) fn reserve_numbers(&mut self) -> Result<(), StageError> {
        let mut seen = BTreeSet::new();
        for (position, row) in self.rows("invoice").into_iter().enumerate() {
            let Some(number) = document_number(&row) else {
                if row.text("number").is_some() {
                    self.review
                        .keep(&row, "number", ReviewReason::UnreadableValue);
                }
                continue;
            };
            if !seen.insert(number.id) {
                return Err(StageError::RepeatedNumber {
                    table: row.staged.table.clone(),
                    row: position + 1,
                });
            }
            self.codes.skip(&number.number);
            self.numbers.push(number);
        }
        Ok(())
    }

    pub(super) fn invoices(&mut self) -> Result<(), StageError> {
        let jobs = std::mem::take(&mut self.jobs);
        let mut billed: BTreeMap<&str, Vec<&Job>> = BTreeMap::new();
        for job in jobs.0.values().flatten() {
            if let Some(invoice) = &job.invoice {
                billed.entry(invoice).or_default().push(job);
            }
        }
        for jobs in billed.values_mut() {
            jobs.sort_by(|a, b| a.code.cmp(&b.code));
        }
        for row in self.rows("invoice") {
            let mine = billed.get(row.staged.key.as_str());
            self.invoice(&row, mine.map_or(&[], Vec::as_slice))?;
        }
        for row in self.rows("job") {
            let named = row.reference("invoice_source_id");
            if named.is_some_and(|key| self.invoices.get(key).is_none()) {
                self.review.note(&row, ReviewReason::LinkNotLoaded);
            }
        }
        Ok(())
    }

    fn invoice(&mut self, row: &Row<'_>, jobs: &[&Job]) -> Result<(), StageError> {
        let Some(client) = self.client_of(row).cloned() else {
            self.review.leave_out(row, ReviewReason::MissingReference);
            return Ok(());
        };
        let named = row.currency(&mut self.review).unwrap_or(client.currency);
        let total = row.money("posted_total", Some(named), &mut self.review);
        let (status, written_status) = row.known::<InvoiceStatus>("status", &mut self.review);
        let facts = Facts {
            currency: total.map_or(named, Money::currency),
            status,
            written_status,
            void: status == Some(InvoiceStatus::Void) || self.flag(row, "void") == Some(true),
            number: document_number(row),
            issue_on: row.date("issued_on", &mut self.review),
            client,
        };
        let code = self.codes.next("IV").map_err(refused)?;
        let billable: Vec<&Job> = (jobs.iter().copied())
            .filter(|job| job.client == facts.client.id && job.currency == facts.currency)
            .collect();
        for _ in billable.len()..jobs.len() {
            self.review.note(row, ReviewReason::LinkNotLoaded);
        }
        let components = PostedComponents::read(row, facts.currency, &mut self.review);
        let lines = lines(facts.currency, billable, total, &components)?;
        if lines.adjusted {
            self.review.note(row, ReviewReason::TotalAdjusted);
        }
        if let Some(total) = total {
            self.totals
                .add_total(total.currency().code().as_str(), total.minor())?;
        }
        let credited = row.money("credited_total", Some(facts.currency), &mut self.review);
        if credited.is_some_and(|credited| credited.minor() != 0) {
            self.review.note(row, ReviewReason::CreditNotLoaded);
        }
        let draft = status == Some(InvoiceStatus::Draft) || self.flag(row, "final") == Some(false);
        let (Some(total), Some(issue_on), false) = (total, facts.issue_on, draft) else {
            if !draft {
                self.review.note(row, ReviewReason::Incomplete);
            }
            self.draft(row, &facts, code, &lines, total);
            return Ok(());
        };
        let evidence = self.evidence(row, total);
        match (&facts.number, evidence.base) {
            (Some(number), Some(base)) if total.minor() > 0 => {
                let id = number.id;
                self.posted(
                    row,
                    &facts,
                    code,
                    &lines,
                    (id, issue_on, base, evidence.rate),
                )
            }
            (number, base) => {
                if number.is_none() || total.minor() <= 0 {
                    self.review.note(row, ReviewReason::Incomplete);
                }
                if base.is_none() {
                    self.review.note(row, ReviewReason::MissingRate);
                }
                self.read_only(row, &facts, code, &lines, (total, issue_on, evidence))
            }
        }
    }

    /// A yes or no of the source; anything else is noted.
    fn flag(&mut self, row: &Row<'_>, target: &str) -> Option<bool> {
        match row.code(target)?.code.to_lowercase().as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => {
                self.review.keep(row, target, ReviewReason::UnknownCode);
                None
            }
        }
    }

    /// The base value as posted, else what the posted rate gives, else none. A
    /// base of zero for an amount above zero is how the source leaves it out.
    pub(super) fn evidence(&mut self, row: &Row<'_>, amount: Money) -> Evidence {
        let posted = row
            .money("posted_base", Some(self.base), &mut self.review)
            .filter(|base| base.currency() == self.base);
        if amount.currency() == self.base {
            if posted.is_some_and(|base| base != amount) {
                self.review
                    .keep(row, "posted_base", ReviewReason::ConflictingRate);
            }
            return Evidence {
                base: Some(amount),
                rate: None,
            };
        }
        let posted = posted.filter(|base| base.minor() > 0);
        let rate = row
            .decimal("rate", &mut self.review)
            .and_then(|text| Rate::parse(&text).ok());
        let converted = rate.and_then(|rate| convert(amount, rate, self.base).ok());
        if let (Some(posted), Some(converted)) = (posted, converted)
            && posted != converted
        {
            self.review.note(row, ReviewReason::ConflictingRate);
        }
        Evidence {
            base: posted.or(converted),
            rate,
        }
    }

    /// Stores the posted rate and gives its id.
    pub(super) fn rate_snapshot(
        &mut self,
        owner: RecordId,
        currency: Currency,
        rate: Option<Rate>,
        rate_on: CivilDate,
    ) -> Option<RecordId> {
        let id = derive_id("rate", &owner.to_string());
        self.records
            .business
            .finance
            .rate_snapshots
            .push(FinRateSnapshotRow {
                id,
                currency: currency.code().as_str().to_owned(),
                base_currency: self.base.code().as_str().to_owned(),
                rate: rate?,
                direction: RateDirection::BasePerUnit.code().to_owned(),
                rate_on,
                source: RateSource::Entered.code().to_owned(),
                catalogue_rate_id: None,
                created_at: self.at,
            });
        Some(id)
    }

    fn posted(
        &mut self,
        row: &Row<'_>,
        facts: &Facts,
        code: HumanCode,
        lines: &Lines<'_>,
        (number_id, issue_on, base, rate): (RecordId, CivilDate, Money, Option<Rate>),
    ) -> Result<(), StageError> {
        let id = row.staged.id;
        let due_on = row.date("due_on", &mut self.review).unwrap_or_else(|| {
            self.review.note(row, ReviewReason::MissingDueDate);
            issue_on
        });
        let voided = facts.void.then(|| {
            self.review.note(row, ReviewReason::UnknownVoidDate);
            FinVoidRow {
                on: issue_on,
                at: self.at,
                reason: ORIGIN.to_owned(),
            }
        });
        let issued_at = self.created(Some(issue_on));
        let calculation = &lines.calculation;
        let posting = FinPostingRow {
            number_id,
            issue_on,
            issued_at,
            scale: facts.currency.scale(),
            base_currency: self.base.code().as_str().to_owned(),
            base_scale: self.base.scale(),
            fx_snapshot_id: self.rate_snapshot(id, facts.currency, rate, issue_on),
            lines_total_minor: calculation.lines_total.minor(),
            net_minor: calculation.net.minor(),
            tax_basis_minor: calculation.tax_basis.minor(),
            tax_total_minor: calculation.tax_total.minor(),
            total_minor: calculation.total.minor(),
            base_total_minor: base.minor(),
            calc_policy: CALC_POLICY.to_owned(),
        };
        let client = &facts.client;
        let place = if facts.void {
            Place::Closed
        } else {
            Place::Posted(self.records.business.finance.invoices.len())
        };
        self.records.business.finance.invoices.push(FinInvoiceRow {
            id,
            code,
            client_id: client.id,
            currency: facts.currency.code().as_str().to_owned(),
            corrects_invoice_id: None,
            notes: row.owned("notes"),
            entered_due_on: None,
            ledger_seq: 0,
            credit_seq: 0,
            created_at: issued_at,
            issue: Some(FinInvoiceIssueRow {
                posting,
                due_on,
                client_name: client.name.clone(),
                client_company: client.company.clone(),
                client_address: client.address.clone(),
                client_country: client.country.clone(),
                client_vat_id: client.vat_id.clone(),
                client_tax_code: client.tax_code.clone(),
                payment_terms_days: None,
                voided,
            }),
        });
        self.children(id, lines, !facts.void);
        self.invoices.insert(
            &row.staged.key,
            Invoice {
                id,
                client: client.id,
                place,
                total: Some(calculation.total),
                base: Some(base),
                issue_on: Some(issue_on),
                marked_paid: facts.status == Some(InvoiceStatus::Paid),
                entries: Vec::new(),
            },
        );
        Ok(())
    }

    /// A draft has no number of its own, so its notes say what the source had.
    fn draft(
        &mut self,
        row: &Row<'_>,
        facts: &Facts,
        code: HumanCode,
        lines: &Lines<'_>,
        total: Option<Money>,
    ) {
        let id = row.staged.id;
        let number = facts.number.as_ref();
        let origin = number.map(|number| format!("{ORIGIN} {}", number.number));
        let notes: Vec<String> = origin.into_iter().chain(row.owned("notes")).collect();
        for target in ["rate", "posted_base"] {
            self.review.keep(row, target, ReviewReason::UnplacedColumn);
        }
        self.records.business.finance.invoices.push(FinInvoiceRow {
            id,
            code,
            client_id: facts.client.id,
            currency: facts.currency.code().as_str().to_owned(),
            corrects_invoice_id: None,
            notes: (!notes.is_empty()).then(|| notes.join("\n")),
            entered_due_on: row.date("due_on", &mut self.review),
            ledger_seq: 0,
            credit_seq: 0,
            created_at: self.created(facts.issue_on),
            issue: None,
        });
        self.children(id, lines, true);
        self.invoices.insert(
            &row.staged.key,
            Invoice {
                id,
                client: facts.client.id,
                place: Place::Closed,
                total,
                base: None,
                issue_on: facts.issue_on,
                marked_paid: false,
                entries: Vec::new(),
            },
        );
    }

    fn children(&mut self, invoice_id: RecordId, lines: &Lines<'_>, billed: bool) {
        let since = self.at;
        let finance = &mut self.records.business.finance;
        for (position, job) in (1_u32..).zip(&lines.jobs) {
            let line_id = derive_id("invoice_line", &job.id.to_string());
            let unit = job.pricing.unit.as_ref();
            finance.invoice_lines.push(FinInvoiceLineRow {
                id: line_id,
                invoice_id,
                position,
                job_id: job.id,
                job_code: job.code.clone(),
                description: job.title.clone(),
                pricing_mode: Some(job.pricing.mode.clone()),
                rate: job.pricing.rate.clone(),
                quantity: job.quantity,
                unit_kind: unit.map(|unit| unit.kind.clone()),
                unit_name: unit.map(|unit| unit.name.clone()),
                price_source: job.pricing.price_source.clone(),
                amount_minor: job.amount_minor,
            });
            if billed {
                finance.job_billing.push(FinJobBillingRow {
                    job_id: job.id,
                    invoice_id,
                    line_id,
                    since,
                });
            }
        }
        for (position, component) in (1_u32..).zip(&lines.calculation.components) {
            finance.components.push(component_row(
                invoice_id,
                position,
                component,
                &lines.labels,
            ));
        }
    }

    /// The record of an earlier schema: it shows the total, and its base value
    /// as unavailable when there is no rate. The stored base is then zero, which
    /// no reader takes for a value because `fx_rate` is absent.
    fn read_only(
        &mut self,
        row: &Row<'_>,
        facts: &Facts,
        code: HumanCode,
        lines: &Lines<'_>,
        (total, issue_on, evidence): (Money, CivilDate, Evidence),
    ) -> Result<(), StageError> {
        let id = row.staged.id;
        for target in ["due_on", "notes"] {
            self.review.keep(row, target, ReviewReason::UnplacedColumn);
        }
        let issued = InvoiceStatus::Issued.code().to_owned();
        let status = match (facts.void, &facts.written_status) {
            (true, _) => InvoiceStatus::Void.code().to_owned(),
            (false, written) => written.clone().unwrap_or(issued),
        };
        self.records.legacy_invoices.push(InvoiceRow {
            id,
            code,
            client_id: facts.client.id,
            status,
            currency: total.currency().code().as_str().to_owned(),
            issue_date: issue_on,
            total_minor: total.minor(),
            base_currency: self.base.code().as_str().to_owned(),
            base_total_minor: evidence.base.map_or(0, Money::minor),
            fx_rate: evidence.rate,
            created_at: self.created(Some(issue_on)),
        });
        let single = Quantity::parse(SINGLE).map_err(refused)?;
        let mut positions = 1_u32..;
        for (line_no, job) in positions.by_ref().zip(&lines.jobs) {
            self.records.legacy_invoice_lines.push(InvoiceLineRow {
                id: derive_id("invoice_line", &job.id.to_string()),
                invoice_id: id,
                line_no,
                job_id: Some(job.id),
                description: job.title.clone(),
                quantity: single,
                unit_price_minor: job.amount_minor,
                amount_minor: job.amount_minor,
            });
        }
        // The record has no field for the number, so its last line shows it.
        let rest = total
            .checked_sub(lines.calculation.lines_total)
            .map_err(refused)?;
        let number = facts.number.as_ref().map(|number| number.number.as_str());
        if number.is_some() || rest.minor() != 0 {
            let line_no = u32::try_from(lines.jobs.len()).map_err(refused)?;
            self.records.legacy_invoice_lines.push(InvoiceLineRow {
                id: derive_id("invoice_adjustment", &id.to_string()),
                invoice_id: id,
                line_no: line_no.checked_add(1).ok_or(StageError::Record)?,
                job_id: None,
                description: number
                    .map_or_else(|| ORIGIN.to_owned(), |number| format!("{ORIGIN} {number}")),
                quantity: single,
                unit_price_minor: rest.minor(),
                amount_minor: rest.minor(),
            });
        }
        self.invoices.insert(
            &row.staged.key,
            Invoice {
                id,
                client: facts.client.id,
                place: Place::ReadOnly,
                total: Some(total),
                base: evidence.base,
                issue_on: Some(issue_on),
                marked_paid: false,
                entries: Vec::new(),
            },
        );
        Ok(())
    }
}

/// A number the store takes: printable and not too long.
fn document_number(row: &Row<'_>) -> Option<SourceNumber> {
    let number = row.text("number")?;
    let plain = number.len() <= MAX_NUMBER_BYTES && !number.chars().any(char::is_control);
    let client = row.reference("client_source_id").unwrap_or_default();
    plain.then(|| SourceNumber {
        id: derive_id("invoice_number", &format!("{client}/{number}")),
        number: number.to_owned(),
        scope: (!client.is_empty()).then(|| derive_id("invoice_number_scope", client)),
    })
}

/// The lines of the jobs and, when they do not add up to the posted total,
/// the adjustment that closes the difference.
fn lines<'j>(
    currency: Currency,
    jobs: Vec<&'j Job>,
    total: Option<Money>,
    components: &PostedComponents,
) -> Result<Lines<'j>, StageError> {
    let amounts: Vec<Money> = jobs
        .iter()
        .map(|job| Money::from_minor(currency, job.amount_minor))
        .collect();
    let posted = total.filter(|total| total.minor() > 0);
    if let Some(explained) = posted.and_then(|total| components.explain(&amounts, total)) {
        return Ok(Lines {
            jobs,
            calculation: explained.calculation,
            labels: explained.labels,
            adjusted: false,
        });
    }
    let sum = Money::checked_sum(currency, amounts.iter().copied()).map_err(refused)?;
    let difference = match posted {
        Some(total) => total.checked_sub(sum).map_err(refused)?,
        None => Money::zero(currency),
    };
    let adjustment = (difference.minor() != 0).then_some(ComponentInput {
        kind: ComponentKind::Adjustment,
        value: ComponentValue::Fixed(difference),
        taxable: false,
    });
    let calculation =
        calculate(currency, &amounts, None, adjustment.as_slice()).map_err(refused)?;
    Ok(Lines {
        jobs,
        adjusted: !calculation.components.is_empty(),
        calculation,
        labels: Vec::new(),
    })
}

fn component_row(
    invoice_id: RecordId,
    position: u32,
    component: &CalculatedComponent,
    labels: &[Option<String>],
) -> FinComponentRow {
    let (percent, fixed_minor) = match component.value {
        ComponentValue::Percent(percent) => (Some(percent.to_canonical_string()), None),
        ComponentValue::Fixed(amount) => (None, Some(amount.minor())),
    };
    let label = component
        .source
        .and_then(|index| labels.get(index)?.clone());
    FinComponentRow {
        id: derive_id("invoice_component", &format!("{invoice_id}/{position}")),
        invoice_id: Some(invoice_id),
        credit_note_id: None,
        position,
        kind: component.kind.code().to_owned(),
        label: label.unwrap_or_else(|| ORIGIN.to_owned()),
        percent,
        fixed_minor,
        taxable: component.taxable,
        basis_minor: Some(component.basis.minor()),
        amount_minor: Some(component.amount.minor()),
        source_component_id: None,
    }
}
