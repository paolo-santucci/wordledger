//! Opaque record identifiers and the human codes shown to people.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Stable opaque identifier; its text form is 32 lowercase hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RecordId([u8; 16]);

impl RecordId {
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let canonical = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if text.len() != 32 || !text.bytes().all(canonical) {
            return Err(DomainError::InvalidValue);
        }
        u128::from_str_radix(text, 16)
            .map(|value| Self(value.to_be_bytes()))
            .map_err(|_| DomainError::InvalidValue)
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:032x}", u128::from_be_bytes(self.0))
    }
}

impl TryFrom<String> for RecordId {
    type Error = DomainError;

    fn try_from(text: String) -> Result<Self, DomainError> {
        Self::parse(&text)
    }
}

impl From<RecordId> for String {
    fn from(id: RecordId) -> Self {
        id.to_string()
    }
}

/// The only source of new record identifiers.
pub trait IdSource: Send + Sync {
    fn next_id(&self) -> RecordId;
}

/// A readable code such as `JB-000042`. It is not the record's identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HumanCode(String);

impl HumanCode {
    /// The number is zero-padded to six digits and grows beyond them.
    pub fn new(prefix: &str, number: u64) -> Result<Self, DomainError> {
        let capitals = !prefix.is_empty() && prefix.bytes().all(|byte| byte.is_ascii_uppercase());
        if !capitals || number == 0 {
            return Err(DomainError::InvalidValue);
        }
        Ok(Self(format!("{prefix}-{number:06}")))
    }

    /// Accepts only the form written by [`Self::new`].
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let (prefix, digits) = text.split_once('-').ok_or(DomainError::InvalidValue)?;
        let number = digits.parse().map_err(|_| DomainError::InvalidValue)?;
        let code = Self::new(prefix, number)?;
        if code.as_str() != text {
            return Err(DomainError::InvalidValue);
        }
        Ok(code)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HumanCode {
    type Error = DomainError;

    fn try_from(text: String) -> Result<Self, DomainError> {
        Self::parse(&text)
    }
}

impl From<HumanCode> for String {
    fn from(code: HumanCode) -> Self {
        code.0
    }
}

impl fmt::Display for HumanCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
