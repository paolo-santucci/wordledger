//! Unit prices with more precision than money, and the one rounding that turns
//! them into an item total.

use crate::decimal::ExactDecimal;
use crate::rounding::rescale;
use crate::{Currency, Money, Quantity, ValueError};

const MAX_PRICE_SCALE: u32 = 6;

/// A non-negative price per unit with at most 6 fractional digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitPrice {
    currency: Currency,
    value: ExactDecimal,
}

impl UnitPrice {
    /// Accepts the canonical decimal form only. It never rounds.
    pub fn parse(currency: Currency, text: &str) -> Result<Self, ValueError> {
        let value = ExactDecimal::parse(text).map_err(|_| ValueError::Malformed)?;
        if value.mantissa() < 0 {
            return Err(ValueError::OutOfRange);
        }
        if value.scale() > MAX_PRICE_SCALE {
            return Err(ValueError::ExcessScale);
        }
        Ok(Self { currency, value })
    }

    pub fn currency(self) -> Currency {
        self.currency
    }

    pub fn to_canonical_string(self) -> String {
        self.value.to_canonical_string()
    }
}

/// `quantity x price`, rounded once on the total, half-up with ties away from
/// zero, to the scale of the price currency.
pub fn price_item(price: UnitPrice, quantity: Quantity) -> Result<Money, ValueError> {
    let count = quantity.value();
    if count.mantissa() < 0 {
        return Err(ValueError::OutOfRange);
    }
    // An `i128` overflow means the total cannot fit `i64` minor units: both
    // scales together are at most 12.
    let product = price
        .value
        .mantissa()
        .checked_mul(count.mantissa())
        .ok_or(ValueError::Overflow)?;
    total(product, price.value.scale() + count.scale(), price.currency)
}

/// A flat total, which is taken as entered and so must fit the currency scale.
pub fn price_flat(price: UnitPrice) -> Result<Money, ValueError> {
    if price.value.scale() > u32::from(price.currency.scale()) {
        return Err(ValueError::ExcessScale);
    }
    total(price.value.mantissa(), price.value.scale(), price.currency)
}

fn total(value: i128, scale: u32, currency: Currency) -> Result<Money, ValueError> {
    // Rescaling can only fail by overflowing.
    rescale(value, scale, currency).map_err(|_| ValueError::Overflow)
}
