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

    /// The canonical text of a request value, `-?digits(.digits)?`: leading
    /// zeros, trailing fraction zeros and the sign of zero are dropped. Nothing
    /// is rounded. Stored and archived text is read with [`ExactDecimal::parse`].
    pub fn normalize(text: &str) -> Result<String, DomainError> {
        let unsigned = text.strip_prefix('-');
        let negative = unsigned.is_some();
        let unsigned = unsigned.unwrap_or(text);
        let (integer, fraction) = match unsigned.split_once('.') {
            Some((integer, fraction)) if is_digits(fraction) => (integer, fraction),
            Some(_) => return Err(DomainError::InvalidDecimal),
            None => (unsigned, ""),
        };
        if !is_digits(integer) {
            return Err(DomainError::InvalidDecimal);
        }
        let integer = match integer.trim_start_matches('0') {
            "" => "0",
            significant => significant,
        };
        let fraction = fraction.trim_end_matches('0');
        let zero = integer == "0" && fraction.is_empty();
        let sign = if negative && !zero { "-" } else { "" };
        let point = if fraction.is_empty() { "" } else { "." };
        Ok(format!("{sign}{integer}{point}{fraction}"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_text_is_normalized_to_the_canonical_form() {
        for (entered, canonical) in [
            ("0.10", "0.1"),
            ("007", "7"),
            ("000.000", "0"),
            ("-0.0", "0"),
            ("-01.50", "-1.5"),
            ("12", "12"),
        ] {
            assert_eq!(ExactDecimal::normalize(entered), Ok(canonical.into()));
        }
        for malformed in ["", "-", ".5", "1.", "1,5", "1e3", "+1", " 1"] {
            assert_eq!(
                ExactDecimal::normalize(malformed),
                Err(DomainError::InvalidDecimal),
                "{malformed:?}"
            );
        }
        assert_eq!(
            ExactDecimal::parse("0.10"),
            Err(DomainError::InvalidDecimal)
        );
    }
}
