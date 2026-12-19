//! Loading synthetic data and reconciling a dataset with what it must hold.
//! Every operation refuses a dataset that is not marked synthetic.

use wl_backend_api::{BackendError, DatasetInfo, OracleFailure, Result};
use wl_domain::{
    ColumnTotals, DatasetSummary, FileSummary, FixtureBatch, KnownValueProbe, RecordCounts,
    RecordId,
};

use crate::{
    BusinessStore, BusinessTx, DatasetFiles, DatasetLocation, DatasetService, FixtureArtifacts,
    ProfileCatalog, ProfileLock,
};

/// One synthetic dataset to load. `contents[i]` holds the bytes of
/// `batch.files[i]`.
#[derive(Debug, Clone, Copy)]
pub struct FixtureLoad<'a> {
    pub batch: &'a FixtureBatch,
    pub contents: &'a [Vec<u8>],
    pub manifest: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome {
    pub schema_version: u32,
    /// Everything the dataset holds after the load.
    pub summary: DatasetSummary,
    pub manifest_sha256: String,
}

/// Every oracle a loaded dataset must satisfy.
#[derive(Debug, Clone)]
pub struct Expected {
    pub schema_version: u32,
    pub lineage_id: RecordId,
    /// Audit events are not generated, so their count is not compared.
    pub counts: RecordCounts,
    pub totals: ColumnTotals,
    pub files: FileSummary,
    pub unknown_values: u64,
    pub known_values: Vec<(KnownValueProbe, String)>,
}

/// What the dataset holds now.
struct Actual {
    schema_version: u32,
    lineage_id: RecordId,
    summary: DatasetSummary,
    content: FileSummary,
    /// In the order of the expected probes.
    known_values: Vec<Option<String>>,
}

pub struct ReconcileService<S, F, C, L, A> {
    datasets: DatasetService<F, C, L>,
    store: S,
    artifacts: A,
}

impl<S, F, C, L, A> ReconcileService<S, F, C, L, A>
where
    S: BusinessStore,
    F: DatasetFiles,
    C: ProfileCatalog,
    L: ProfileLock,
    A: FixtureArtifacts,
{
    pub fn new(datasets: DatasetService<F, C, L>, store: S, artifacts: A) -> Self {
        Self {
            datasets,
            store,
            artifacts,
        }
    }

    /// Loads into the synthetic dataset, creating it if the profile has none.
    /// The rows are committed only once the files and the manifest are written.
    pub fn load(&self, load: &FixtureLoad<'_>) -> Result<LoadOutcome> {
        let _held = self.datasets.lock_for_maintenance()?;
        let active = self.datasets.synthetic_for_load(load.batch.lineage_id)?;
        let (at, actor) = self.datasets.stamp();
        let mut writing = false;
        let loaded = self.store.write(|tx| {
            tx.bulk_load(load.batch, at, actor)?;
            // The load proved the dataset empty, so nothing refers to a file.
            writing = true;
            let manifest_sha256 = self.write_artifacts(&active.location, load)?;
            self.datasets
                .catalog()
                .record_lineage(active.instance, load.batch.lineage_id)?;
            let summary = tx.summary()?;
            Ok((summary, manifest_sha256))
        });
        if loaded.is_err() && writing {
            // Best effort: the failure of the load is the one reported.
            let _ = self.artifacts.clear(&active.location);
        }
        let (summary, manifest_sha256) = loaded?;
        Ok(LoadOutcome {
            // Only a dataset at this schema is ever loaded.
            schema_version: self.datasets.supported_schema(),
            summary,
            manifest_sha256,
        })
    }

    /// Compares the dataset with what `decode` reads in its manifest. A dataset
    /// without a manifest is `InvalidValue`, never a pass.
    pub fn check<T>(
        &self,
        decode: impl FnOnce(&[u8]) -> Result<(T, Expected)>,
    ) -> Result<(T, Vec<OracleFailure>)> {
        let _held = self.datasets.lock_shared()?;
        let (location, schema_version) = self.present()?;
        let manifest = self.artifacts.read_manifest(&location)?;
        let (decoded, expected) = decode(&manifest.ok_or(BackendError::InvalidValue)?)?;
        let (summary, known_values) = self.store.read(|tx| {
            let known_values = (expected.known_values.iter())
                .map(|(probe, _)| tx.known_value(probe))
                .collect::<Result<Vec<_>>>()?;
            Ok((tx.summary()?, known_values))
        })?;
        let actual = Actual {
            schema_version,
            lineage_id: self.datasets.files().lineage_id(&location)?,
            summary,
            content: self.artifacts.content_summary(&location)?,
            known_values,
        };
        Ok((decoded, mismatches(&expected, &actual)))
    }

    pub fn info(&self) -> Result<DatasetInfo> {
        let _held = self.datasets.lock_shared()?;
        let (_, schema_version) = self.present()?;
        let counts = self.store.read(|tx| Ok(tx.summary()?.counts))?;
        Ok(DatasetInfo {
            schema_version,
            synthetic: true,
            counts,
        })
    }

    /// The synthetic dataset there is, and its schema.
    fn present(&self) -> Result<(DatasetLocation, u32)> {
        let (active, schema) = self
            .datasets
            .synthetic()?
            .ok_or(BackendError::DatasetNotInitialized)?;
        Ok((active.location, schema))
    }

    fn write_artifacts(
        &self,
        location: &DatasetLocation,
        load: &FixtureLoad<'_>,
    ) -> Result<String> {
        self.artifacts.clear(location)?;
        for (file, bytes) in load.batch.files.iter().zip(load.contents) {
            self.artifacts
                .write_content(location, &file.sha256, bytes)?;
        }
        self.artifacts.write_manifest(location, load.manifest)
    }
}

/// One failure per oracle the dataset does not satisfy, in a fixed order.
fn mismatches(expected: &Expected, actual: &Actual) -> Vec<OracleFailure> {
    let mut failures = Failures(Vec::new());
    failures.compare(
        "schema_version",
        expected.schema_version,
        actual.schema_version,
    );
    failures.compare("lineage_id", expected.lineage_id, actual.lineage_id);
    let found = &actual.summary;
    for ((table, wanted), (_, held)) in tables(&expected.counts).zip(tables(&found.counts)) {
        failures.compare(&format!("count.{table}"), wanted, held);
    }
    // Totals cannot be listed by column, so they are one oracle.
    if expected.totals != found.totals {
        failures.push("totals", "as in the manifest", "different");
    }
    failures.files("files", &expected.files, &found.files);
    failures.files("content", &expected.files, &actual.content);
    failures.compare(
        "unknown_values",
        expected.unknown_values,
        found.unknown_values,
    );
    for ((probe, wanted), held) in expected.known_values.iter().zip(&actual.known_values) {
        if held.as_deref() != Some(wanted.as_str()) {
            let oracle = format!("known_value.{}.{}", probe.code, probe.field.name());
            failures.push(&oracle, wanted, held.as_deref().unwrap_or("(absent)"));
        }
    }
    failures.0
}

/// The generated tables with their counts.
fn tables(counts: &RecordCounts) -> impl Iterator<Item = (&'static str, u64)> {
    [
        ("client", counts.client),
        ("job", counts.job),
        ("invoice", counts.invoice),
        ("invoice_line", counts.invoice_line),
        ("payment", counts.payment),
        ("allocation", counts.allocation),
        ("file", counts.file),
        ("contact", counts.contact),
        ("party_channel", counts.party_channel),
        ("client_category", counts.client_category),
        ("client_history", counts.client_history),
        ("service_group", counts.service_group),
        ("service", counts.service),
        ("unit", counts.unit),
        ("unit_ratio", counts.unit_ratio),
        ("price", counts.price),
        ("special_status", counts.special_status),
        ("project", counts.project),
        ("quote", counts.quote),
        ("quote_item", counts.quote_item),
        ("job_special_status", counts.job_special_status),
        ("project_special_status", counts.project_special_status),
        ("job_membership_change", counts.job_membership_change),
        ("idempotency_record", counts.idempotency_record),
        ("fin_bank_fee", counts.fin_bank_fee),
        ("fin_batch_item", counts.fin_batch_item),
        ("fin_batch_run", counts.fin_batch_run),
        ("fin_cash_reversal", counts.fin_cash_reversal),
        ("fin_component", counts.fin_component),
        ("fin_credit_note", counts.fin_credit_note),
        ("fin_credit_note_line", counts.fin_credit_note_line),
        ("fin_document_number", counts.fin_document_number),
        ("fin_exchange_rate", counts.fin_exchange_rate),
        ("fin_invoice", counts.fin_invoice),
        ("fin_invoice_line", counts.fin_invoice_line),
        ("fin_job_billing", counts.fin_job_billing),
        ("fin_numbering_counter", counts.fin_numbering_counter),
        ("fin_numbering_sequence", counts.fin_numbering_sequence),
        ("fin_payment", counts.fin_payment),
        ("fin_rate_snapshot", counts.fin_rate_snapshot),
        ("fin_refund", counts.fin_refund),
        ("fin_reversal", counts.fin_reversal),
        ("fin_settlement", counts.fin_settlement),
        ("fin_settlement_leg", counts.fin_settlement_leg),
        ("fin_share_adjustment", counts.fin_share_adjustment),
        ("doc_facts", counts.doc_facts),
        ("doc_issue_journal", counts.doc_issue_journal),
        ("doc_issuer", counts.doc_issuer),
        ("doc_rendition", counts.doc_rendition),
        ("fs_entry", counts.fs_entry),
        ("fs_entry_version", counts.fs_entry_version),
        ("fs_folder_template", counts.fs_folder_template),
        ("fs_incident", counts.fs_incident),
        ("fs_operation", counts.fs_operation),
        ("fs_operation_step", counts.fs_operation_step),
        ("fs_record_folder", counts.fs_record_folder),
        ("tpl_default", counts.tpl_default),
        ("tpl_legacy_source", counts.tpl_legacy_source),
        ("tpl_template", counts.tpl_template),
        ("tpl_version", counts.tpl_version),
        ("tpl_version_file", counts.tpl_version_file),
        ("act_proposal", counts.act_proposal),
        ("act_proposal_target", counts.act_proposal_target),
        ("ui_saved_view", counts.ui_saved_view),
        ("time_session", counts.time_session),
        ("time_interval", counts.time_interval),
        ("time_entry", counts.time_entry),
        ("time_entry_correction", counts.time_entry_correction),
        ("kb_article", counts.kb_article),
        ("kb_attachment", counts.kb_attachment),
        ("cal_reminder", counts.cal_reminder),
        ("imp_run", counts.imp_run),
        ("imp_row", counts.imp_row),
        ("mig_run", counts.mig_run),
        ("mig_source_file", counts.mig_source_file),
        ("mig_id_map", counts.mig_id_map),
        ("mig_payload", counts.mig_payload),
        ("mig_skipped", counts.mig_skipped),
        ("mig_signoff", counts.mig_signoff),
    ]
    .into_iter()
}

struct Failures(Vec<OracleFailure>);

impl Failures {
    fn push(&mut self, oracle: &str, expected: &str, actual: &str) {
        self.0.push(OracleFailure {
            oracle: oracle.to_owned(),
            expected: expected.to_owned(),
            actual: actual.to_owned(),
        });
    }

    fn compare<T: PartialEq + ToString>(&mut self, oracle: &str, expected: T, actual: T) {
        if expected != actual {
            self.push(oracle, &expected.to_string(), &actual.to_string());
        }
    }

    fn files(&mut self, name: &str, expected: &FileSummary, actual: &FileSummary) {
        self.compare(&format!("{name}.count"), expected.count, actual.count);
        self.compare(&format!("{name}.bytes"), expected.bytes, actual.bytes);
        self.compare(&format!("{name}.digest"), &expected.digest, &actual.digest);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_record_count_but_the_audit_trail_is_reconciled() {
        // The field names, read from `Name { field: 0, .. }`.
        let shown = format!("{:?}", RecordCounts::default());
        let (_, fields) = shown.split_once('{').unwrap();
        let mut counted: BTreeSet<&str> = (fields.trim_end_matches('}').split(','))
            .filter_map(|field| field.split_once(':'))
            .map(|(name, _)| name.trim())
            .collect();
        assert!(counted.remove("audit_event"));

        let listed: Vec<&str> = tables(&RecordCounts::default())
            .map(|(table, _)| table)
            .collect();

        assert_eq!(listed.len(), counted.len(), "a table listed twice");
        assert_eq!(listed.into_iter().collect::<BTreeSet<_>>(), counted);
    }
}
