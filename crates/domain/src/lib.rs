use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    Disabled,
    ReadOnly,
    ReadWrite,
}
impl AccessMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::ReadOnly => "read_only",
            Self::ReadWrite => "read_write",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "disabled" => Some(Self::Disabled),
            "read_only" => Some(Self::ReadOnly),
            "read_write" => Some(Self::ReadWrite),
            _ => None,
        }
    }
    pub fn rank(self) -> u8 {
        match self { Self::Disabled => 0, Self::ReadOnly => 1, Self::ReadWrite => 2 }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalInterface { Cli, Mcp }
impl ExternalInterface {
    pub fn as_str(self) -> &'static str {
        match self { Self::Cli => "cli", Self::Mcp => "mcp" }
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Capability { Read, Write }
impl Capability {
    pub fn permitted(self, mode: AccessMode) -> bool {
        matches!((self, mode),
            (Self::Read, AccessMode::ReadOnly | AccessMode::ReadWrite)
            | (Self::Write, AccessMode::ReadWrite))
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DemoRecord { pub value: i64, pub revision: i64 }

pub fn checked_increment(value: i64) -> Option<i64> { value.checked_add(1) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_matrix() {
        for mode in [AccessMode::Disabled, AccessMode::ReadOnly, AccessMode::ReadWrite] {
            assert_eq!(Capability::Read.permitted(mode), mode != AccessMode::Disabled);
            assert_eq!(Capability::Write.permitted(mode), mode == AccessMode::ReadWrite);
        }
    }
}
