use serde::{Deserialize, Serialize};

use crate::decimal::split_decimal;
use crate::{Currency, CurrencyTable, DomainError};

/// An exact amount held as integer minor units of its currency.
/// Serialized as `{"currency":"EUR","amount":"12.30"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "MoneyText", into = "MoneyText")]
pub struct Money {
    currency: Currency,
    minor: i64,
}

impl Money {
    pub fn from_minor(currency: Currency, minor: i64) -> Money {
        Money { currency, minor }
    }

    /// Accepts `-?(0|[1-9][0-9]*)(\.[0-9]+)?` with at most as many fractional
    /// digits as the currency scale. It never rounds.
    pub fn parse(currency: Currency, text: &str) -> Result<Money, DomainError> {
        let parts = split_decimal(text)?;
        let scale = usize::from(currency.scale());
        if parts.fraction.len() > scale {
            return Err(DomainError::ExcessScale);
        }
        let padding = std::iter::repeat_n(b'0', scale - parts.fraction.len());
        let magnitude = parts
            .integer
            .bytes()
            .chain(parts.fraction.bytes())
            .chain(padding)
            .try_fold(0_i128, |total, digit| {
                total.checked_mul(10)?.checked_add(i128::from(digit - b'0'))
            })
            .ok_or(DomainError::Overflow)?;
        let signed = if parts.negative {
            -magnitude
        } else {
            magnitude
        };
        Self::from_wide(currency, signed)
    }

    pub(crate) fn from_wide(currency: Currency, minor: i128) -> Result<Money, DomainError> {
        i64::try_from(minor)
            .map(|minor| Money::from_minor(currency, minor))
            .map_err(|_| DomainError::Overflow)
    }

    pub fn zero(currency: Currency) -> Money {
        Money::from_minor(currency, 0)
    }

    pub fn checked_neg(self) -> Result<Money, DomainError> {
        Self::from_wide(self.currency, -i128::from(self.minor))
    }

    /// The sum of amounts that are all in `currency`; zero for none.
    pub fn checked_sum(
        currency: Currency,
        amounts: impl IntoIterator<Item = Money>,
    ) -> Result<Money, DomainError> {
        amounts
            .into_iter()
            .try_fold(Money::zero(currency), Money::checked_add)
    }

    pub fn minor(self) -> i64 {
        self.minor
    }

    pub fn currency(self) -> Currency {
        self.currency
    }

    pub(crate) fn currency_code(&self) -> &str {
        self.currency.code_str()
    }

    pub fn checked_add(self, other: Money) -> Result<Money, DomainError> {
        self.require_same_currency(other)?;
        Self::from_wide(
            self.currency,
            i128::from(self.minor) + i128::from(other.minor),
        )
    }

    pub fn checked_sub(self, other: Money) -> Result<Money, DomainError> {
        self.require_same_currency(other)?;
        Self::from_wide(
            self.currency,
            i128::from(self.minor) - i128::from(other.minor),
        )
    }

    pub(crate) fn require_same_currency(self, other: Money) -> Result<(), DomainError> {
        if self.currency != other.currency {
            return Err(DomainError::CurrencyMismatch);
        }
        Ok(())
    }

    /// Fixed number of fractional digits for the currency; zero has no sign.
    pub fn to_canonical_string(self) -> String {
        let sign = if self.minor < 0 { "-" } else { "" };
        let magnitude = self.minor.unsigned_abs();
        let width = usize::from(self.currency.scale());
        if width == 0 {
            return format!("{sign}{magnitude}");
        }
        let unit = 10_u64.pow(u32::from(self.currency.scale()));
        let (major, fraction) = (magnitude / unit, magnitude % unit);
        format!("{sign}{major}.{fraction:0width$}")
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MoneyText {
    currency: String,
    amount: String,
}

impl TryFrom<MoneyText> for Money {
    type Error = DomainError;

    fn try_from(text: MoneyText) -> Result<Self, DomainError> {
        let currency = CurrencyTable::builtin().get(&text.currency)?;
        Money::parse(currency, &text.amount)
    }
}

impl From<Money> for MoneyText {
    fn from(money: Money) -> Self {
        MoneyText {
            currency: money.currency.code().as_str().to_owned(),
            amount: money.to_canonical_string(),
        }
    }
}
