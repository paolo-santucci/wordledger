//! Exact counts and totals that describe a dataset, compared across backup and
//! restore. Integers serialize as decimal strings.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Minor-unit sums keyed by raw currency code, unknown codes included.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TotalsByCurrency(BTreeMap<String, i128>);

impl TotalsByCurrency {
    /// On overflow every total keeps its previous value.
    pub fn add(&mut self, currency: &str, minor: i128) -> Result<(), DomainError> {
        match self.0.entry(currency.to_owned()) {
            Entry::Vacant(slot) => {
                slot.insert(minor);
            }
            Entry::Occupied(mut slot) => {
                let sum = slot.get().checked_add(minor);
                *slot.get_mut() = sum.ok_or(DomainError::Overflow)?;
            }
        }
        Ok(())
    }

    /// In ascending code order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, i128)> {
        self.0.iter().map(|(code, sum)| (code.as_str(), *sum))
    }
}

/// Totals of each money column, serialized as a list sorted by column and
/// currency.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<TotalEntry>", into = "Vec<TotalEntry>")]
pub struct ColumnTotals(BTreeMap<String, TotalsByCurrency>);

impl ColumnTotals {
    pub fn add(&mut self, column: &str, currency: &str, minor: i128) -> Result<(), DomainError> {
        self.0
            .entry(column.to_owned())
            .or_default()
            .add(currency, minor)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TotalEntry {
    column: String,
    currency: String,
    #[serde(with = "decimal_string")]
    sum_minor: i128,
}

impl TryFrom<Vec<TotalEntry>> for ColumnTotals {
    type Error = &'static str;

    fn try_from(entries: Vec<TotalEntry>) -> Result<Self, Self::Error> {
        let mut totals = BTreeMap::<String, TotalsByCurrency>::new();
        for entry in entries {
            let column = totals.entry(entry.column).or_default();
            if column.0.insert(entry.currency, entry.sum_minor).is_some() {
                return Err("duplicate total");
            }
        }
        Ok(Self(totals))
    }
}

impl From<ColumnTotals> for Vec<TotalEntry> {
    fn from(totals: ColumnTotals) -> Self {
        totals
            .0
            .into_iter()
            .flat_map(|(column, sums)| {
                sums.0
                    .into_iter()
                    .map(move |(currency, sum_minor)| TotalEntry {
                        column: column.clone(),
                        currency,
                        sum_minor,
                    })
            })
            .collect()
    }
}

/// Rows per business table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordCounts {
    #[serde(with = "decimal_string")]
    pub client: u64,
    #[serde(with = "decimal_string")]
    pub job: u64,
    #[serde(with = "decimal_string")]
    pub invoice: u64,
    #[serde(with = "decimal_string")]
    pub invoice_line: u64,
    #[serde(with = "decimal_string")]
    pub payment: u64,
    #[serde(with = "decimal_string")]
    pub allocation: u64,
    #[serde(with = "decimal_string")]
    pub file: u64,
    #[serde(with = "decimal_string")]
    pub audit_event: u64,
}

/// Managed files: how many, their total size and a digest of their contents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSummary {
    #[serde(with = "decimal_string")]
    pub count: u64,
    #[serde(with = "decimal_string")]
    pub bytes: u64,
    pub digest: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetSummary {
    pub counts: RecordCounts,
    pub totals: ColumnTotals,
    pub files: FileSummary,
    /// Stored codes and currencies this version does not recognise.
    #[serde(with = "decimal_string")]
    pub unknown_values: u64,
}

/// Integers as canonical decimal text, so that no JSON reader loses precision.
mod decimal_string {
    use std::fmt::Display;
    use std::str::FromStr;

    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<T: Display, S: Serializer>(
        value: &T,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
    where
        T: FromStr + Display,
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        text.parse::<T>()
            .ok()
            .filter(|value| value.to_string() == text)
            .ok_or_else(|| D::Error::custom("not a canonical integer"))
    }
}
