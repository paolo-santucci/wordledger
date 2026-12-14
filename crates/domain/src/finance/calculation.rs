//! The one invoice calculation and the credit-note calculation built on it.

use crate::{Currency, DomainError, Money};

use super::codes::ComponentKind;
use super::{ComponentProblem, FinanceError, Percent, percent_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentValue {
    Percent(Percent),
    /// Entered in the document currency; signed for adjustments only.
    Fixed(Money),
}

/// A discount, markup, adjustment, expense or tax as entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComponentInput {
    pub kind: ComponentKind,
    pub value: ComponentValue,
    /// Read for adjustments and expenses only.
    pub taxable: bool,
}

/// A component with the basis it was applied to and its signed amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalculatedComponent {
    /// Index in the entered list; `None` for the derived minimum fee.
    pub source: Option<usize>,
    pub kind: ComponentKind,
    pub value: ComponentValue,
    pub taxable: bool,
    /// The running subtotal that entered the component's stage.
    pub basis: Money,
    pub amount: Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calculation {
    pub lines_total: Money,
    /// In the order they were applied.
    pub components: Vec<CalculatedComponent>,
    pub net: Money,
    pub tax_basis: Money,
    pub tax_total: Money,
    pub total: Money,
}

/// The fixed order of application; inside a stage the entered order holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    MinimumFee,
    DiscountsAndMarkups,
    TaxableItems,
    Taxes,
    NonTaxableItems,
}

#[derive(Clone, Copy)]
struct Entry {
    source: Option<usize>,
    kind: ComponentKind,
    value: ComponentValue,
    taxable: bool,
}

impl Entry {
    fn new(source: usize, kind: ComponentKind, value: ComponentValue, taxable: bool) -> Self {
        let is_item = matches!(kind, ComponentKind::Adjustment | ComponentKind::Expense);
        Self {
            source: Some(source),
            kind,
            value,
            taxable: taxable && is_item,
        }
    }

    fn stage(&self) -> Stage {
        match self.kind {
            ComponentKind::MinimumFee => Stage::MinimumFee,
            ComponentKind::Discount | ComponentKind::Markup => Stage::DiscountsAndMarkups,
            ComponentKind::Adjustment | ComponentKind::Expense if self.taxable => {
                Stage::TaxableItems
            }
            ComponentKind::Adjustment | ComponentKind::Expense => Stage::NonTaxableItems,
            ComponentKind::Tax => Stage::Taxes,
        }
    }
}

/// Lines are the stored, already rounded job amounts. The minimum fee applies
/// only when it is in the document currency. A total of zero is returned: only
/// issuing refuses it. A negative stage is refused.
pub fn calculate(
    currency: Currency,
    lines: &[Money],
    minimum: Option<Money>,
    components: &[ComponentInput],
) -> Result<Calculation, FinanceError> {
    let calculation = calculate_for_review(currency, lines, minimum, components)?;
    refuse_negative_stages(&calculation)?;
    Ok(calculation)
}

/// [`calculate`] without the refusal of negative stages, to show a stored draft
/// that can no longer be saved or issued as it is. Never post its figures.
pub fn calculate_for_review(
    currency: Currency,
    lines: &[Money],
    minimum: Option<Money>,
    components: &[ComponentInput],
) -> Result<Calculation, FinanceError> {
    let lines_total = Money::checked_sum(currency, lines.iter().copied())?;
    let mut entries = Vec::with_capacity(components.len() + 1);
    entries.extend(minimum_fee(lines_total, minimum)?);
    for (position, input) in components.iter().enumerate() {
        check(position, input)?;
        entries.push(Entry::new(position, input.kind, input.value, input.taxable));
    }
    assemble(lines_total, &entries, apply)
}

fn minimum_fee(lines_total: Money, minimum: Option<Money>) -> Result<Option<Entry>, DomainError> {
    let Some(minimum) = minimum.filter(|minimum| {
        minimum.currency() == lines_total.currency() && lines_total.minor() < minimum.minor()
    }) else {
        return Ok(None);
    };
    Ok(Some(Entry {
        source: None,
        kind: ComponentKind::MinimumFee,
        value: ComponentValue::Fixed(minimum.checked_sub(lines_total)?),
        taxable: false,
    }))
}

fn check(position: usize, input: &ComponentInput) -> Result<(), FinanceError> {
    let negative = matches!(input.value, ComponentValue::Fixed(amount) if amount.minor() < 0);
    let percent = matches!(input.value, ComponentValue::Percent(_));
    let problem = match input.kind {
        ComponentKind::MinimumFee => Some(ComponentProblem::ComputedOnly),
        ComponentKind::Adjustment | ComponentKind::Expense if percent => {
            Some(ComponentProblem::PercentNotAllowed)
        }
        ComponentKind::Tax if !percent => Some(ComponentProblem::FixedNotAllowed),
        ComponentKind::Discount | ComponentKind::Markup | ComponentKind::Expense if negative => {
            Some(ComponentProblem::Negative)
        }
        _ => None,
    };
    match problem {
        Some(problem) => Err(FinanceError::Component { position, problem }),
        None => Ok(()),
    }
}

/// The signed amount of an entered component on its basis.
fn apply(entry: &Entry, basis: Money) -> Result<Money, DomainError> {
    let amount = match entry.value {
        ComponentValue::Percent(percent) => percent_of(basis, percent)?,
        ComponentValue::Fixed(amount) => amount,
    };
    if entry.kind == ComponentKind::Discount {
        amount.checked_neg()
    } else {
        Ok(amount)
    }
}

/// Runs the stages over `entries`, taking each amount from `amount_of`.
fn assemble(
    lines_total: Money,
    entries: &[Entry],
    amount_of: impl Fn(&Entry, Money) -> Result<Money, DomainError>,
) -> Result<Calculation, FinanceError> {
    let mut components = Vec::with_capacity(entries.len());
    let mut running = lines_total;
    let mut run_stage = |stage: Stage, basis: Money| -> Result<Money, DomainError> {
        let mut sum = Money::zero(basis.currency());
        for entry in entries.iter().filter(|entry| entry.stage() == stage) {
            let amount = amount_of(entry, basis)?;
            sum = sum.checked_add(amount)?;
            components.push(CalculatedComponent {
                source: entry.source,
                kind: entry.kind,
                value: entry.value,
                taxable: entry.taxable,
                basis,
                amount,
            });
        }
        Ok(sum)
    };
    running = running.checked_add(run_stage(Stage::MinimumFee, running)?)?;
    running = running.checked_add(run_stage(Stage::DiscountsAndMarkups, running)?)?;
    let net = running;
    let tax_basis = net.checked_add(run_stage(Stage::TaxableItems, net)?)?;
    let tax_total = run_stage(Stage::Taxes, tax_basis)?;
    let taxed = tax_basis.checked_add(tax_total)?;
    let total = taxed.checked_add(run_stage(Stage::NonTaxableItems, taxed)?)?;
    Ok(Calculation {
        lines_total,
        components,
        net,
        tax_basis,
        tax_total,
        total,
    })
}

fn refuse_negative_stages(calculation: &Calculation) -> Result<(), FinanceError> {
    if calculation.net.minor() < 0 {
        Err(FinanceError::NegativeNet)
    } else if calculation.tax_basis.minor() < 0 {
        Err(FinanceError::NegativeTaxBasis)
    } else if calculation.total.minor() < 0 {
        Err(FinanceError::TotalNotPositive)
    } else {
        Ok(())
    }
}

/// An invoice line and what active credit notes already credited on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditableLine {
    pub amount: Money,
    pub credited: Money,
}

/// A stored invoice component and what active credit notes already credited
/// against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditableComponent {
    pub kind: ComponentKind,
    pub value: ComponentValue,
    pub taxable: bool,
    pub amount: Money,
    pub credited: Money,
}

/// An issued invoice as a credit note sees it. Lines and components are in
/// position order.
#[derive(Debug, Clone, Copy)]
pub struct CreditableInvoice<'a> {
    pub total: Money,
    /// Sum of the totals of the earlier active credit notes.
    pub credited_total: Money,
    pub lines: &'a [CreditableLine],
    pub components: &'a [CreditableComponent],
}

/// An amount credited on the invoice line at index `line`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditLine {
    pub line: usize,
    pub amount: Money,
}

#[derive(Debug, Clone, Copy)]
pub enum CreditScope<'a> {
    Remainder,
    Lines(&'a [CreditLine]),
}

/// `source` of each component is the index of the invoice component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditCalculation {
    pub lines: Vec<CreditLine>,
    pub calculation: Calculation,
}

pub fn calculate_credit(
    invoice: &CreditableInvoice<'_>,
    scope: CreditScope<'_>,
) -> Result<CreditCalculation, FinanceError> {
    let credit = match scope {
        CreditScope::Remainder => credit_remainder(invoice)?,
        CreditScope::Lines(entered) => credit_lines(invoice, entered)?,
    };
    let cumulative = invoice
        .credited_total
        .checked_add(credit.calculation.total)?;
    if cumulative.minor() > invoice.total.minor() {
        return Err(FinanceError::CreditExceedsInvoice);
    }
    Ok(credit)
}

/// Everything not yet credited, taken from the stored amounts so that all the
/// credit notes add up to the invoice exactly.
fn credit_remainder(invoice: &CreditableInvoice<'_>) -> Result<CreditCalculation, FinanceError> {
    if invoice.total.checked_sub(invoice.credited_total)?.minor() <= 0 {
        return Err(FinanceError::CreditNothingLeft);
    }
    let mut lines = Vec::with_capacity(invoice.lines.len());
    for (line, stored) in invoice.lines.iter().enumerate() {
        let amount = stored.amount.checked_sub(stored.credited)?;
        if amount.minor() > 0 {
            lines.push(CreditLine { line, amount });
        }
    }
    let currency = invoice.total.currency();
    let lines_total = Money::checked_sum(currency, lines.iter().map(|line| line.amount))?;
    let mut entries = Vec::with_capacity(invoice.components.len());
    let mut remaining = Vec::with_capacity(invoice.components.len());
    for (position, stored) in invoice.components.iter().enumerate() {
        entries.push(Entry::new(
            position,
            stored.kind,
            stored.value,
            stored.taxable,
        ));
        remaining.push(stored.amount.checked_sub(stored.credited)?);
    }
    let calculation = assemble(lines_total, &entries, |entry, _| {
        entry
            .source
            .and_then(|position| remaining.get(position).copied())
            .ok_or(DomainError::InvalidValue)
    })?;
    Ok(CreditCalculation { lines, calculation })
}

/// The entered line amounts with the invoice's percentage discounts, markups
/// and taxes. Fixed components and the minimum fee are not applied again.
fn credit_lines(
    invoice: &CreditableInvoice<'_>,
    entered: &[CreditLine],
) -> Result<CreditCalculation, FinanceError> {
    check_credit_lines(invoice.lines, entered)?;
    let (sources, inputs): (Vec<_>, Vec<_>) = invoice
        .components
        .iter()
        .enumerate()
        .filter(|(_, stored)| is_repeated_on_line_credits(stored))
        .map(|(position, stored)| {
            let input = ComponentInput {
                kind: stored.kind,
                value: stored.value,
                taxable: stored.taxable,
            };
            (position, input)
        })
        .unzip();
    let amounts: Vec<_> = entered.iter().map(|line| line.amount).collect();
    let mut calculation = calculate(invoice.total.currency(), &amounts, None, &inputs)?;
    for component in &mut calculation.components {
        component.source = component
            .source
            .and_then(|index| sources.get(index).copied());
    }
    Ok(CreditCalculation {
        lines: entered.to_vec(),
        calculation,
    })
}

fn is_repeated_on_line_credits(component: &CreditableComponent) -> bool {
    matches!(component.value, ComponentValue::Percent(_))
        && matches!(
            component.kind,
            ComponentKind::Discount | ComponentKind::Markup | ComponentKind::Tax
        )
}

/// Each line at most once, for more than zero and at most what it has left.
fn check_credit_lines(
    lines: &[CreditableLine],
    entered: &[CreditLine],
) -> Result<(), FinanceError> {
    if entered.is_empty() {
        return Err(FinanceError::DraftEmpty);
    }
    let mut seen = vec![false; lines.len()];
    for credit in entered {
        let (Some(line), Some(seen)) = (lines.get(credit.line), seen.get_mut(credit.line)) else {
            return Err(DomainError::InvalidValue.into());
        };
        if std::mem::replace(seen, true) {
            return Err(DomainError::InvalidValue.into());
        }
        let left = line.amount.checked_sub(line.credited)?;
        left.require_same_currency(credit.amount)?;
        if credit.amount.minor() <= 0 || credit.amount.minor() > left.minor() {
            return Err(FinanceError::CreditLineExceeded);
        }
    }
    Ok(())
}
