//! Reconciliation of the staged dataset against the source (FR-94, FR-95).
//!
//! Two summaries of the same shape are compared: what the source holds and what
//! was staged. Counts are per table, posted totals per currency in minor units
//! and compared exactly. Every difference is a discrepancy and blocks Accept.
//! Skipped tables are listed by name, reason code and count only. The report
//! digest is SHA-256 of its canonical form, which does not include the run id,
//! so a retried run of the same source has the same digest.

use std::collections::{BTreeMap, BTreeSet};

use wl_backend_api::{
    CountLine, Discrepancy, MigrationRunId, ReconciliationReport, ReviewLine, SkipLine, TotalLine,
};

use crate::mapping::Mapping;
use crate::records::review_code;
use crate::stage::{
    Compiled, POSTED_TOTAL_TARGET, Plan, StageError, StageInput, StagedDataset, StagedValue, plan,
    put, put_all, reason_code, sha256_hex,
};

/// Rows per table and posted totals per currency, in minor units.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub counts: BTreeMap<String, u64>,
    pub totals: BTreeMap<String, i64>,
}

impl Summary {
    pub(crate) fn add_total(&mut self, currency: &str, minor: i64) -> Result<(), StageError> {
        let total = self.totals.entry(currency.to_owned()).or_insert(0);
        *total = total
            .checked_add(minor)
            .ok_or_else(|| StageError::Overflow {
                currency: currency.to_owned(),
            })?;
        Ok(())
    }
}

/// What the source holds: row counts of the tables that are staged and the
/// posted totals read straight from the source cells. Skipped tables are left out.
pub fn summarize_source(mapping: &Mapping, inputs: &[StageInput]) -> Result<Summary, StageError> {
    let mut summary = Summary::default();
    for input in inputs {
        let Plan::Stage(table) = plan(mapping, input)? else {
            continue;
        };
        summary
            .counts
            .insert(input.table.clone(), input.data.rows.len() as u64);
        let compiled = Compiled::new(table, input)?;
        for column in compiled
            .columns
            .iter()
            .filter(|c| c.spec.target == POSTED_TOTAL_TARGET)
        {
            for row in &input.data.rows {
                if let StagedValue::Money { minor, currency } = compiled.value(column, row)? {
                    summary.add_total(&currency, minor)?;
                }
            }
        }
    }
    Ok(summary)
}

impl StagedDataset {
    /// What was staged, counted from the staged rows alone.
    pub fn summary(&self) -> Result<Summary, StageError> {
        let mut summary = Summary::default();
        for row in &self.rows {
            *summary.counts.entry(row.table.clone()).or_insert(0) += 1;
            for field in row
                .fields
                .iter()
                .filter(|f| f.target == POSTED_TOTAL_TARGET)
            {
                if let StagedValue::Money { minor, currency } = &field.value {
                    summary.add_total(currency, *minor)?;
                }
            }
        }
        Ok(summary)
    }
}

/// Compares the two summaries. Lines are in table and currency order; a table
/// or currency present on one side only counts as zero on the other.
pub fn reconcile(
    run: MigrationRunId,
    source: &Summary,
    staged: &Summary,
    skipped: &[SkipLine],
    review: &[ReviewLine],
) -> ReconciliationReport {
    let counts = count_lines(source, staged);
    let totals = total_lines(source, staged);
    let discrepancies = counts
        .iter()
        .filter(|line| line.source != line.staged)
        .map(|line| Discrepancy::Count {
            table: line.table.clone(),
            source: line.source,
            staged: line.staged,
        })
        .chain(
            totals
                .iter()
                .filter(|line| line.source_minor != line.staged_minor)
                .map(|line| Discrepancy::Total {
                    currency: line.currency.clone(),
                    source_minor: line.source_minor,
                    staged_minor: line.staged_minor,
                }),
        )
        .collect();
    let mut skipped = skipped.to_vec();
    skipped.sort_by(|a, b| a.table.cmp(&b.table));
    let mut review = review.to_vec();
    review.sort_by(|a, b| (&a.table, a.reason).cmp(&(&b.table, b.reason)));
    let report_sha256 = digest(&counts, &totals, &skipped, &review);
    ReconciliationReport {
        run,
        report_sha256,
        counts,
        totals,
        discrepancies,
        skipped,
        review,
    }
}

fn count_lines(source: &Summary, staged: &Summary) -> Vec<CountLine> {
    let tables: BTreeSet<&String> = source.counts.keys().chain(staged.counts.keys()).collect();
    tables
        .into_iter()
        .map(|table| CountLine {
            table: table.clone(),
            source: source.counts.get(table).copied().unwrap_or(0),
            staged: staged.counts.get(table).copied().unwrap_or(0),
        })
        .collect()
}

fn total_lines(source: &Summary, staged: &Summary) -> Vec<TotalLine> {
    let currencies: BTreeSet<&String> = source.totals.keys().chain(staged.totals.keys()).collect();
    currencies
        .into_iter()
        .map(|currency| TotalLine {
            currency: currency.clone(),
            source_minor: source.totals.get(currency).copied().unwrap_or(0),
            staged_minor: staged.totals.get(currency).copied().unwrap_or(0),
        })
        .collect()
}

/// The discrepancies follow from the lines, so they are not hashed twice.
fn digest(
    counts: &[CountLine],
    totals: &[TotalLine],
    skipped: &[SkipLine],
    review: &[ReviewLine],
) -> String {
    let mut out = Vec::new();
    for line in counts {
        put_all(&mut out, &["count", &line.table]);
        put(&mut out, &line.source.to_string());
        put(&mut out, &line.staged.to_string());
    }
    for line in totals {
        put_all(&mut out, &["total", &line.currency]);
        put(&mut out, &line.source_minor.to_string());
        put(&mut out, &line.staged_minor.to_string());
    }
    for line in skipped {
        put_all(&mut out, &["skip", &line.table, reason_code(line.reason)]);
        put(&mut out, &line.count.to_string());
    }
    for line in review {
        put_all(&mut out, &["review", &line.table, review_code(line.reason)]);
        put(&mut out, &line.count.to_string());
    }
    sha256_hex(&out)
}
