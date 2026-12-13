use std::fmt;

/// Typed failure of a domain primitive. Messages never echo the rejected input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomainError {
    UnknownCurrency,
    CurrencyMismatch,
    Overflow,
    InvalidDecimal,
    ExcessScale,
    InvalidShare,
    NonPositiveRate,
    NeedsReview,
    /// Text that is not a valid timestamp, date, identifier or code.
    InvalidValue,
}

impl fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnknownCurrency => "unknown currency",
            Self::CurrencyMismatch => "currencies differ",
            Self::Overflow => "arithmetic overflow",
            Self::InvalidDecimal => "invalid decimal",
            Self::ExcessScale => "too many fractional digits",
            Self::InvalidShare => "invalid share",
            Self::NonPositiveRate => "rate must be positive",
            Self::NeedsReview => "value needs review",
            Self::InvalidValue => "invalid value",
        })
    }
}

impl std::error::Error for DomainError {}

/// Why an entered or computed price, date or time was refused. Messages never
/// echo the rejected input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueError {
    Malformed,
    OutOfRange,
    ExcessScale,
    Overflow,
}

impl fmt::Display for ValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Malformed => "malformed value",
            Self::OutOfRange => "value out of range",
            Self::ExcessScale => "too many fractional digits",
            Self::Overflow => "arithmetic overflow",
        })
    }
}

impl std::error::Error for ValueError {}
