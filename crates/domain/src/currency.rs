use crate::DomainError;

/// Three ASCII capital letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CurrencyCode([u8; 3]);

impl CurrencyCode {
    pub fn as_str(&self) -> &str {
        // Only the built-in table creates codes, all of them ASCII.
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
}

/// A currency together with the number of fractional digits of its minor unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Currency {
    code: CurrencyCode,
    scale: u8,
}

impl Currency {
    pub fn code(&self) -> CurrencyCode {
        self.code
    }

    pub(crate) fn code_str(&self) -> &str {
        self.code.as_str()
    }

    pub fn scale(&self) -> u8 {
        self.scale
    }
}

const fn entry(code: &[u8; 3], scale: u8) -> Currency {
    Currency {
        code: CurrencyCode(*code),
        scale,
    }
}

/// Sorted by code.
const BUILTIN: &[Currency] = &[
    entry(b"AUD", 2),
    entry(b"BHD", 3),
    entry(b"CAD", 2),
    entry(b"CHF", 2),
    entry(b"CZK", 2),
    entry(b"DKK", 2),
    entry(b"EUR", 2),
    entry(b"GBP", 2),
    entry(b"HUF", 2),
    entry(b"JPY", 0),
    entry(b"KWD", 3),
    entry(b"NOK", 2),
    entry(b"PLN", 2),
    entry(b"SEK", 2),
    entry(b"USD", 2),
];

pub struct CurrencyTable {
    entries: &'static [Currency],
}

impl CurrencyTable {
    pub fn builtin() -> &'static CurrencyTable {
        &CurrencyTable { entries: BUILTIN }
    }

    pub fn currencies(&self) -> &'static [Currency] {
        self.entries
    }

    /// Exact, case-sensitive lookup.
    pub fn get(&self, code: &str) -> Result<Currency, DomainError> {
        self.entries
            .iter()
            .find(|currency| currency.code.as_str() == code)
            .copied()
            .ok_or(DomainError::UnknownCurrency)
    }
}
