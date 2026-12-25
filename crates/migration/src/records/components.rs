//! The discounts, taxes and expenses of a posted invoice.
//!
//! The source posts each amount beside the value it was calculated from. They
//! are taken together or not at all: only a set that gives the posted total
//! under the calculation policy of the application explains that total.

use wl_domain::finance::codes::ComponentKind;
use wl_domain::finance::{
    Calculation, ComponentInput, ComponentValue, Percent, calculate, percent_of,
};
use wl_domain::{Currency, Money};

use super::row::{Review, Row};

const DISCOUNTS: [[&str; 3]; 2] = [
    ["discount1_total", "discount1_value", "discount1_label"],
    ["discount2_total", "discount2_value", "discount2_label"],
];
const TAXES: [[&str; 3]; 2] = [
    ["tax1_total", "tax1_value", "tax1_label"],
    ["tax2_total", "tax2_value", "tax2_label"],
];

/// One posted amount that is not zero.
struct Posted {
    amount: Money,
    value: Option<String>,
    label: Option<String>,
}

pub(super) struct PostedComponents {
    discounts: Vec<Posted>,
    taxes: Vec<Posted>,
    expense: Option<Posted>,
}

/// A calculation with the label of each component it was given.
pub(super) struct Explained {
    pub(super) calculation: Calculation,
    pub(super) labels: Vec<Option<String>>,
}

impl PostedComponents {
    pub(super) fn read(row: &Row<'_>, currency: Currency, review: &mut Review) -> Self {
        let mut posted = |[total, value, label]: [&str; 3]| {
            let amount = row.money(total, Some(currency), review)?;
            (amount.minor() != 0 && amount.currency() == currency).then(|| Posted {
                amount,
                value: row.decimal(value, review),
                label: row.owned(label),
            })
        };
        Self {
            discounts: DISCOUNTS.into_iter().filter_map(&mut posted).collect(),
            taxes: TAXES.into_iter().filter_map(&mut posted).collect(),
            expense: posted(["expense_total", "", "expense_label"]),
        }
    }

    /// The components that lead from the jobs to `total`, if they do.
    pub(super) fn explain(&self, jobs: &[Money], total: Money) -> Option<Explained> {
        // The source writes a discount either as a deduction or as its size.
        [false, true]
            .into_iter()
            .filter_map(|deducted| self.attempt(jobs, total.currency(), deducted))
            .find(|explained| explained.calculation.total == total)
    }

    fn attempt(&self, jobs: &[Money], currency: Currency, deducted: bool) -> Option<Explained> {
        let subtotal = Money::checked_sum(currency, jobs.iter().copied()).ok()?;
        let mut net = subtotal;
        let mut inputs = Vec::new();
        let mut labels = Vec::new();
        for posted in &self.discounts {
            let signed = if deducted {
                posted.amount.checked_neg().ok()?
            } else {
                posted.amount
            };
            net = net.checked_add(signed).ok()?;
            let size = Money::from_minor(currency, signed.minor().checked_abs()?);
            inputs.push(ComponentInput {
                kind: if signed.minor() < 0 {
                    ComponentKind::Discount
                } else {
                    ComponentKind::Markup
                },
                value: posted
                    .percent(subtotal, size)
                    .map_or(ComponentValue::Fixed(size), ComponentValue::Percent),
                taxable: false,
            });
            labels.push(posted.label.clone());
        }
        for posted in &self.taxes {
            inputs.push(ComponentInput {
                kind: ComponentKind::Tax,
                // A tax is always a percentage here.
                value: ComponentValue::Percent(posted.percent(net, posted.amount)?),
                taxable: false,
            });
            labels.push(posted.label.clone());
        }
        if let Some(posted) = &self.expense {
            inputs.push(ComponentInput {
                kind: if posted.amount.minor() < 0 {
                    ComponentKind::Adjustment
                } else {
                    ComponentKind::Expense
                },
                value: ComponentValue::Fixed(posted.amount),
                taxable: false,
            });
            labels.push(posted.label.clone());
        }
        Some(Explained {
            calculation: calculate(currency, jobs, None, &inputs).ok()?,
            labels,
        })
    }
}

impl Posted {
    /// The value as a percentage that gives `amount` on `basis`. The source may
    /// hold 22 % as 22 or as 0.22.
    fn percent(&self, basis: Money, amount: Money) -> Option<Percent> {
        let value = self.value.as_deref()?.trim_start_matches('-');
        [value.to_owned(), hundredfold(value)]
            .iter()
            .filter_map(|text| Percent::parse(text).ok())
            .find(|percent| percent_of(basis, *percent) == Ok(amount))
    }
}

/// A canonical decimal without a sign, times one hundred.
fn hundredfold(value: &str) -> String {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let padded = format!("{fraction:0<2}");
    let (moved, rest) = padded.split_at(2);
    let digits = format!("{whole}{moved}");
    let whole = match digits.trim_start_matches('0') {
        "" => "0",
        digits => digits,
    };
    if rest.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{rest}")
    }
}
