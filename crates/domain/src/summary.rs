//! Exact counts and totals that describe a dataset, compared across backup and
//! restore. Integers serialize as decimal strings.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::{Deserialize, Serialize};

use crate::{DomainError, decimal_string};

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
    /// Absent from a manifest written before schema 4, which had none of these.
    #[serde(default, with = "decimal_string")]
    pub contact: u64,
    #[serde(default, with = "decimal_string")]
    pub party_channel: u64,
    #[serde(default, with = "decimal_string")]
    pub client_category: u64,
    #[serde(default, with = "decimal_string")]
    pub client_history: u64,
    #[serde(default, with = "decimal_string")]
    pub service_group: u64,
    #[serde(default, with = "decimal_string")]
    pub service: u64,
    #[serde(default, with = "decimal_string")]
    pub unit: u64,
    #[serde(default, with = "decimal_string")]
    pub unit_ratio: u64,
    #[serde(default, with = "decimal_string")]
    pub price: u64,
    #[serde(default, with = "decimal_string")]
    pub special_status: u64,
    #[serde(default, with = "decimal_string")]
    pub project: u64,
    #[serde(default, with = "decimal_string")]
    pub quote: u64,
    #[serde(default, with = "decimal_string")]
    pub quote_item: u64,
    #[serde(default, with = "decimal_string")]
    pub job_special_status: u64,
    #[serde(default, with = "decimal_string")]
    pub project_special_status: u64,
    #[serde(default, with = "decimal_string")]
    pub job_membership_change: u64,
    #[serde(default, with = "decimal_string")]
    pub idempotency_record: u64,
    /// The finance tables of schema 5, absent from any older manifest.
    #[serde(default, with = "decimal_string")]
    pub fin_bank_fee: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_batch_item: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_batch_run: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_cash_reversal: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_component: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_credit_note: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_credit_note_line: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_document_number: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_exchange_rate: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_invoice: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_invoice_line: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_job_billing: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_numbering_counter: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_numbering_sequence: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_payment: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_rate_snapshot: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_refund: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_reversal: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_settlement: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_settlement_leg: u64,
    #[serde(default, with = "decimal_string")]
    pub fin_share_adjustment: u64,
    /// The documents, files and templates tables of schema 6, absent from any
    /// older manifest.
    #[serde(default, with = "decimal_string")]
    pub doc_facts: u64,
    #[serde(default, with = "decimal_string")]
    pub doc_issue_journal: u64,
    #[serde(default, with = "decimal_string")]
    pub doc_issuer: u64,
    #[serde(default, with = "decimal_string")]
    pub doc_rendition: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_entry: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_entry_version: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_folder_template: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_incident: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_operation: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_operation_step: u64,
    #[serde(default, with = "decimal_string")]
    pub fs_record_folder: u64,
    #[serde(default, with = "decimal_string")]
    pub tpl_default: u64,
    #[serde(default, with = "decimal_string")]
    pub tpl_legacy_source: u64,
    #[serde(default, with = "decimal_string")]
    pub tpl_template: u64,
    #[serde(default, with = "decimal_string")]
    pub tpl_version: u64,
    #[serde(default, with = "decimal_string")]
    pub tpl_version_file: u64,
    /// The tables of schema 7 (proposals, saved views, time, knowledgebase,
    /// reminders, imports and migration provenance), absent from any older
    /// manifest.
    #[serde(default, with = "decimal_string")]
    pub act_proposal: u64,
    #[serde(default, with = "decimal_string")]
    pub act_proposal_target: u64,
    #[serde(default, with = "decimal_string")]
    pub ui_saved_view: u64,
    #[serde(default, with = "decimal_string")]
    pub time_session: u64,
    #[serde(default, with = "decimal_string")]
    pub time_interval: u64,
    #[serde(default, with = "decimal_string")]
    pub time_entry: u64,
    #[serde(default, with = "decimal_string")]
    pub time_entry_correction: u64,
    #[serde(default, with = "decimal_string")]
    pub kb_article: u64,
    #[serde(default, with = "decimal_string")]
    pub kb_attachment: u64,
    #[serde(default, with = "decimal_string")]
    pub cal_reminder: u64,
    #[serde(default, with = "decimal_string")]
    pub imp_run: u64,
    #[serde(default, with = "decimal_string")]
    pub imp_row: u64,
    #[serde(default, with = "decimal_string")]
    pub mig_run: u64,
    #[serde(default, with = "decimal_string")]
    pub mig_source_file: u64,
    #[serde(default, with = "decimal_string")]
    pub mig_id_map: u64,
    #[serde(default, with = "decimal_string")]
    pub mig_payload: u64,
    #[serde(default, with = "decimal_string")]
    pub mig_skipped: u64,
    #[serde(default, with = "decimal_string")]
    pub mig_signoff: u64,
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
