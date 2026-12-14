//! Pure financial arithmetic on exact values (`fin-calc/1`). Nothing here reads
//! storage or a clock, and every overflow is an error.

use std::fmt;

use crate::DomainError;

mod balance;
mod calculation;
pub mod codes;
mod credit;
mod fx;
mod ledger;
mod numbering;
mod percent;
mod settlement;
mod valuation;

pub use balance::{
    CreditRefundability, InvoiceBalance, InvoiceLedger, LedgerBalance, Posting, SettlementState,
    ShareAdjustment, invoice_balance, ledger_balance,
};
pub use calculation::{
    CalculatedComponent, Calculation, ComponentInput, ComponentValue, CreditCalculation,
    CreditLine, CreditScope, CreditableComponent, CreditableInvoice, CreditableLine, calculate,
    calculate_credit, calculate_for_review,
};
pub use credit::{CreditPosition, CreditSplit, split_credit};
pub use fx::{RateSnapshot, base_amount, implied_rate, to_base};
pub use ledger::{Ledger, LedgerEntry, LedgerSide, ShareChange};
pub use numbering::NumberFormat;
pub use percent::{Percent, percent_of};
pub use settlement::{Difference, cash_amount, difference_delta, settlement_difference};
pub use valuation::{
    CatalogueRate, Position, PositionKind, RealizedTotals, Total, Valuation, ValuationRate,
    ValuedDocument, open_position, realized_totals, total, valuation_rate, value_position,
};

/// Why a figure cannot be given. It is never shown as zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    NetOnlyMovement,
    NoValuationRate,
}

/// Why a financial computation was refused. Messages never echo the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinanceError {
    Domain(DomainError),
    /// A percentage, or another value that may not be negative, is below zero.
    Negative,
    /// A percentage above 100.
    OutOfRange,
    /// The component at this index of the entered list was refused.
    Component {
        position: usize,
        problem: ComponentProblem,
    },
    NegativeNet,
    NegativeTaxBasis,
    TotalNotPositive,
    DraftEmpty,
    CreditExceedsInvoice,
    CreditLineExceeded,
    CreditNothingLeft,
    CreditExceedsRefundable,
    OverAllocatedDocument,
    OverAllocatedCash,
    /// The leg is already out of its ledger.
    AlreadyReversed,
    AmountsRequired,
    SameCurrencyAmountsDiffer,
    RateRequired,
    RateNotAllowed,
    SequenceFormat,
}

/// Why one entered component cannot take part in a calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentProblem {
    /// Adjustments and expenses have no defined percentage basis.
    PercentNotAllowed,
    /// Taxes are percentages only.
    FixedNotAllowed,
    Negative,
    /// The minimum fee is derived, never entered.
    ComputedOnly,
}

impl From<DomainError> for FinanceError {
    fn from(error: DomainError) -> Self {
        Self::Domain(error)
    }
}

impl fmt::Display for FinanceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Domain(error) => return error.fmt(formatter),
            Self::Negative => "value is negative",
            Self::OutOfRange => "value out of range",
            Self::Component { .. } => "component refused",
            Self::NegativeNet => "net amount is negative",
            Self::NegativeTaxBasis => "tax basis is negative",
            Self::TotalNotPositive => "total is not positive",
            Self::DraftEmpty => "document has no line",
            Self::CreditExceedsInvoice => "credit exceeds the invoice",
            Self::CreditLineExceeded => "credit exceeds the line",
            Self::CreditNothingLeft => "nothing left to credit",
            Self::CreditExceedsRefundable => "credit exceeds the refundable amount",
            Self::OverAllocatedDocument => "allocation exceeds the document",
            Self::OverAllocatedCash => "allocation exceeds the movement",
            Self::AlreadyReversed => "already reversed",
            Self::AmountsRequired => "both amounts are required",
            Self::SameCurrencyAmountsDiffer => "amounts differ within one currency",
            Self::RateRequired => "exchange rate required",
            Self::RateNotAllowed => "exchange rate not allowed",
            Self::SequenceFormat => "invalid number format",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for FinanceError {}

#[cfg(test)]
mod test_support {
    use crate::{CivilDate, CurrencyTable, Money, Rate};

    pub(super) fn money(code: &str, text: &str) -> Money {
        let currency = CurrencyTable::builtin()
            .get(code)
            .expect("built-in currency");
        Money::parse(currency, text).expect("valid amount")
    }
    pub(super) fn eur(text: &str) -> Money {
        money("EUR", text)
    }
    pub(super) fn usd(text: &str) -> Money {
        money("USD", text)
    }
    pub(super) fn date(text: &str) -> CivilDate {
        CivilDate::parse(text).expect("valid date")
    }
    pub(super) fn rate(text: &str) -> Rate {
        Rate::parse(text).expect("valid rate")
    }
}

#[cfg(test)]
mod tests;
