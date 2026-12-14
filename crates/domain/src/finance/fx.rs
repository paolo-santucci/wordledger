use crate::decimal::ExactDecimal;
use crate::{CivilDate, Currency, DomainError, Money, Rate, convert};

use super::FinanceError;
use super::codes::RateSource;

const IMPLIED_RATE_SCALE: u32 = 12;

/// The rate applied to one record: base units per one unit of `currency`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateSnapshot {
    currency: Currency,
    base: Currency,
    rate: Rate,
    rate_on: CivilDate,
    source: RateSource,
}

impl RateSnapshot {
    /// The base currency has no rate against itself.
    pub fn new(
        currency: Currency,
        base: Currency,
        rate: Rate,
        rate_on: CivilDate,
        source: RateSource,
    ) -> Result<Self, FinanceError> {
        if currency == base {
            return Err(FinanceError::RateNotAllowed);
        }
        Ok(Self {
            currency,
            base,
            rate,
            rate_on,
            source,
        })
    }

    pub fn currency(&self) -> Currency {
        self.currency
    }

    pub fn base(&self) -> Currency {
        self.base
    }

    pub fn rate(&self) -> Rate {
        self.rate
    }

    pub fn rate_on(&self) -> CivilDate {
        self.rate_on
    }

    pub fn source(&self) -> RateSource {
        self.source
    }
}

/// A foreign amount in the base currency of its snapshot.
pub fn to_base(amount: Money, snapshot: &RateSnapshot) -> Result<Money, FinanceError> {
    if amount.currency() != snapshot.currency {
        return Err(DomainError::CurrencyMismatch.into());
    }
    Ok(convert(amount, snapshot.rate, snapshot.base)?)
}

/// The base value of any amount: an amount already in the base currency is its
/// own base value and takes no rate.
pub fn base_amount(
    amount: Money,
    base: Currency,
    snapshot: Option<&RateSnapshot>,
) -> Result<Money, FinanceError> {
    if amount.currency() == base {
        return match snapshot {
            Some(_) => Err(FinanceError::RateNotAllowed),
            None => Ok(amount),
        };
    }
    let snapshot = snapshot.ok_or(FinanceError::RateRequired)?;
    if snapshot.base != base {
        return Err(DomainError::CurrencyMismatch.into());
    }
    to_base(amount, snapshot)
}

/// Document units per cash unit, half-up to 12 fractional digits. It is
/// information only: no amount is ever computed from it.
pub fn implied_rate(document: Money, cash: Money) -> Result<Rate, FinanceError> {
    if document.minor() <= 0 || cash.minor() <= 0 {
        return Err(DomainError::NonPositiveRate.into());
    }
    // Currency scales are at most 4, so the exponent stays within 8..=16.
    let exponent = IMPLIED_RATE_SCALE + u32::from(cash.currency().scale())
        - u32::from(document.currency().scale());
    let dividend = i128::from(document.minor())
        .checked_mul(10_i128.pow(exponent))
        .ok_or(DomainError::Overflow)?;
    let divisor = i128::from(cash.minor());
    let remainder = dividend % divisor;
    let scaled = dividend / divisor + i128::from(remainder >= divisor - remainder);
    let unit = 10_i128.pow(IMPLIED_RATE_SCALE);
    let text = format!("{}.{:012}", scaled / unit, scaled % unit);
    let canonical = ExactDecimal::normalize(&text)?;
    Rate::parse(&canonical).map_err(|error| match error {
        DomainError::InvalidDecimal => DomainError::Overflow.into(),
        other => other.into(),
    })
}
