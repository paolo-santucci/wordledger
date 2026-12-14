use crate::decimal::{ExactDecimal, split_decimal};
use crate::rounding::rescale;
use crate::{DomainError, Money};

use super::FinanceError;

const MAX_PERCENT_SCALE: u32 = 6;
const HUNDRED: i128 = 100;
/// Dividing by 100 moves the decimal point two places.
const HUNDRED_SCALE: u32 = 2;

/// A percentage from 0 to 100 with at most 6 fractional digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Percent(ExactDecimal);

impl Percent {
    /// Accepts the canonical decimal form only. It never rounds.
    pub fn parse(text: &str) -> Result<Self, FinanceError> {
        if split_decimal(text)?.negative {
            return Err(FinanceError::Negative);
        }
        let value = ExactDecimal::parse(text)?;
        if value.scale() > MAX_PERCENT_SCALE {
            return Err(DomainError::ExcessScale.into());
        }
        // The scale is at most 6 here, so the limit is at most 10^8.
        if value.mantissa() > HUNDRED * 10_i128.pow(value.scale()) {
            return Err(FinanceError::OutOfRange);
        }
        Ok(Self(value))
    }

    pub fn to_canonical_string(&self) -> String {
        self.0.to_canonical_string()
    }
}

/// `amount x percent / 100`, rounded once, half-up with ties away from zero.
pub fn percent_of(amount: Money, percent: Percent) -> Result<Money, DomainError> {
    let product = i128::from(amount.minor())
        .checked_mul(percent.0.mantissa())
        .ok_or(DomainError::Overflow)?;
    let currency = amount.currency();
    let scale = u32::from(currency.scale()) + percent.0.scale() + HUNDRED_SCALE;
    rescale(product, scale, currency)
}
