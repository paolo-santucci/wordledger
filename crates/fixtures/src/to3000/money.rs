//! The four currencies of the set and the integer rate arithmetic.

/// Currencies that occur in the source files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cur {
    Eur,
    Usd,
    Gbp,
    Jpy,
}

impl Cur {
    pub fn code(self) -> &'static str {
        match self {
            Self::Eur => "EUR",
            Self::Usd => "USD",
            Self::Gbp => "GBP",
            Self::Jpy => "JPY",
        }
    }

    /// Decimals of the minor unit.
    pub fn scale(self) -> u32 {
        if self == Self::Jpy { 0 } else { 2 }
    }
}

/// Country and currency of client `index` (zero based): ten patterns repeat.
const COUNTRIES: [(&str, Cur); 10] = [
    ("IT", Cur::Eur),
    ("IT", Cur::Eur),
    ("IT", Cur::Eur),
    ("FR", Cur::Eur),
    ("DE", Cur::Eur),
    ("IT", Cur::Eur),
    ("US", Cur::Usd),
    ("GB", Cur::Gbp),
    ("US", Cur::Usd),
    ("JP", Cur::Jpy),
];

pub fn country(client: usize) -> (&'static str, Cur) {
    COUNTRIES[client % COUNTRIES.len()]
}

/// The client of invoice `number` (1 based), as a zero based index.
pub fn invoice_client(number: usize) -> usize {
    (number - 1) % crate::to3000::parties::CLIENTS
}

/// Euro cents of `total` minor units of `cur` at `rate` (euro per one unit,
/// in ten-thousandths), rounded half away from zero.
pub fn base_minor(total: i64, cur: Cur, rate: i64) -> i64 {
    let cents_per_unit = 10_i64.pow(2 - cur.scale());
    (total * rate * cents_per_unit + 5_000) / 10_000
}
