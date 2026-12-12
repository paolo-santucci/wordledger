use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Longest digit string that is always exactly representable.
const MAX_SIGNIFICANT_DIGITS: usize = 28;
const MAX_FRACTION_DIGITS: usize = 28;
const MAX_RATE_SCALE: u32 = 12;
const MAX_QUANTITY_SCALE: u32 = 6;

pub(crate) struct DecimalParts<'a> {
    pub negative: bool,
    pub integer: &'a str,
    pub fraction: &'a str,
}

/// Splits `-?(0|[1-9][0-9]*)(\.[0-9]+)?`; anything else is invalid.
pub(crate) fn split_decimal(text: &str) -> Result<DecimalParts<'_>, DomainError> {
    let unsigned = text.strip_prefix('-');
    let negative = unsigned.is_some();
    let unsigned = unsigned.unwrap_or(text);
    let (integer, fraction) = match unsigned.split_once('.') {
        Some((integer, fraction)) if is_digits(fraction) => (integer, fraction),
        Some(_) => return Err(DomainError::InvalidDecimal),
        None => (unsigned, ""),
    };
    let leading_zero = integer.len() > 1 && integer.starts_with('0');
    if !is_digits(integer) || leading_zero {
        return Err(DomainError::InvalidDecimal);
    }
    Ok(DecimalParts {
        negative,
        integer,
        fraction,
    })
}

pub(crate) fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Exact decimal in canonical text form: `-?(0|[1-9][0-9]*)(\.[0-9]*[1-9])?`.
/// Text that could not be held exactly is rejected, never rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ExactDecimal(Decimal);

impl ExactDecimal {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let parts = split_decimal(text)?;
        let negative_zero = parts.negative && parts.integer == "0" && parts.fraction.is_empty();
        if negative_zero || parts.fraction.ends_with('0') {
            return Err(DomainError::InvalidDecimal);
        }
        let digits = [parts.integer, parts.fraction].concat();
        let significant = digits.trim_start_matches('0').len();
        if significant > MAX_SIGNIFICANT_DIGITS || parts.fraction.len() > MAX_FRACTION_DIGITS {
            return Err(DomainError::InvalidDecimal);
        }
        let magnitude: i128 = digits.parse().map_err(|_| DomainError::InvalidDecimal)?;
        let mantissa = if parts.negative {
            -magnitude
        } else {
            magnitude
        };
        Decimal::try_from_i128_with_scale(mantissa, parts.fraction.len() as u32)
            .map(Self)
            .map_err(|_| DomainError::InvalidDecimal)
    }

    pub fn to_canonical_string(&self) -> String {
        self.0.to_string()
    }

    pub(crate) fn mantissa(&self) -> i128 {
        self.0.mantissa()
    }

    pub(crate) fn scale(&self) -> u32 {
        self.0.scale()
    }

    fn with_max_scale(self, max_scale: u32) -> Result<Self, DomainError> {
        if self.scale() > max_scale {
            return Err(DomainError::ExcessScale);
        }
        Ok(self)
    }
}

/// A positive exchange or tax rate with at most 12 fractional digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rate(ExactDecimal);

impl Rate {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let value = ExactDecimal::parse(text)?.with_max_scale(MAX_RATE_SCALE)?;
        if value.mantissa() <= 0 {
            return Err(DomainError::NonPositiveRate);
        }
        Ok(Self(value))
    }

    pub fn to_canonical_string(&self) -> String {
        self.0.to_canonical_string()
    }

    pub(crate) fn value(self) -> ExactDecimal {
        self.0
    }
}

/// A quantity of any sign with at most 6 fractional digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Quantity(ExactDecimal);

impl Quantity {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        ExactDecimal::parse(text)?
            .with_max_scale(MAX_QUANTITY_SCALE)
            .map(Self)
    }

    pub fn to_canonical_string(&self) -> String {
        self.0.to_canonical_string()
    }

    pub(crate) fn value(self) -> ExactDecimal {
        self.0
    }
}

macro_rules! string_conversions {
    ($($name:ident),+) => {$(
        impl TryFrom<String> for $name {
            type Error = DomainError;

            fn try_from(text: String) -> Result<Self, DomainError> {
                Self::parse(&text)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.to_canonical_string()
            }
        }
    )+};
}

string_conversions!(ExactDecimal, Rate, Quantity);
