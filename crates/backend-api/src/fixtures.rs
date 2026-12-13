//! Contracts for synthetic fixtures, implemented only by the diagnostics
//! composition. Reports serialize their keys in declared order, with integers
//! as decimal strings.

use std::fmt::Display;

use serde::{Serialize, Serializer};
use wl_domain::{FixtureSize, RecordCounts, RecordId};

use crate::Result;

/// Every method fails with `SyntheticRequired` when the target dataset is not
/// marked synthetic.
pub trait FixtureAdmin {
    fn seed(&self, size: FixtureSize, seed: u64) -> Result<FixtureReport>;

    /// Oracle mismatches are part of the report, not an error.
    fn check(&self) -> Result<OracleReport>;

    fn info(&self) -> Result<DatasetInfo>;

    fn benchmark(
        &self,
        operation: BenchmarkOperation,
        size: FixtureSize,
        seed: u64,
    ) -> Result<BenchmarkReport>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkOperation {
    Seed,
    Check,
    Backup,
    Restore,
}

/// What the diagnostics binary knows about its own build, handed to the backend
/// for benchmark reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    pub git_sha: String,
    pub toolchain: String,
    /// `debug` or `release`.
    pub profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FixtureReport {
    pub size: FixtureSize,
    #[serde(serialize_with = "as_text")]
    pub seed: u64,
    #[serde(serialize_with = "as_text")]
    pub schema_version: u32,
    pub lineage_id: RecordId,
    pub counts: RecordCounts,
    #[serde(serialize_with = "as_text")]
    pub unknown_values: u64,
    pub manifest_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OracleReport {
    pub size: FixtureSize,
    #[serde(serialize_with = "as_text")]
    pub seed: u64,
    pub failures: Vec<OracleFailure>,
}

impl OracleReport {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// One oracle of the fixture manifest that the dataset does not satisfy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OracleFailure {
    /// Stable name such as `count.job`.
    pub oracle: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DatasetInfo {
    #[serde(serialize_with = "as_text")]
    pub schema_version: u32,
    pub synthetic: bool,
    pub counts: RecordCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BenchmarkReport {
    pub operation: BenchmarkOperation,
    #[serde(serialize_with = "as_text")]
    pub elapsed_ms: u64,
    #[serde(serialize_with = "as_text")]
    pub rows: u64,
    #[serde(serialize_with = "as_text")]
    pub seed: u64,
    pub size: FixtureSize,
    pub git_sha: String,
    pub toolchain: String,
    pub profile: String,
    pub os: String,
    pub arch: String,
    #[serde(serialize_with = "as_text")]
    pub cpus: u32,
}

fn as_text<T: Display, S: Serializer>(
    value: &T,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}
