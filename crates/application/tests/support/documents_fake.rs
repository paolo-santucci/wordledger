//! The issuance ports of the financial fake. It refuses what schema 6 refuses:
//! a second live journal row, a stage that moves backwards, a second original
//! and a row naming an unregistered blob.

#![allow(dead_code, reason = "each test target uses its own part")]

use wl_application::documents::{
    BlobRef, BlobTx, FactsTx, IssueJournalTx, IssuerTx, JournalStage, RecordKey, RenditionTx,
    StoredFacts, StoredIssueJournal, StoredIssuer, StoredRendition,
};
use wl_application::files::{IncidentResolution, IncidentTx, StoredIncident, StoredSubject};
use wl_application::query::Keyset;
use wl_backend_api::{
    BackendError, DocumentQuery, IdempotencyKey, IncidentId, IncidentQuery, RenditionId,
    RenditionRole, Result, TemplateVersionId,
};
use wl_domain::{RecordId, UtcTimestamp};

use super::FakeTx;

#[derive(Clone, Default)]
pub struct Docs {
    pub blobs: Vec<BlobRef>,
    pub issuer: Option<StoredIssuer>,
    pub facts: Vec<StoredFacts>,
    pub renditions: Vec<StoredRendition>,
    pub journals: Vec<StoredIssueJournal>,
    pub incidents: Vec<StoredIncident>,
}

impl Docs {
    fn registered(&self, sha256: &str) -> Result<()> {
        if self.blobs.iter().any(|blob| blob.sha256 == sha256) {
            Ok(())
        } else {
            Err(BackendError::Storage)
        }
    }
}

fn live(row: &StoredIssueJournal) -> bool {
    !matches!(row.stage, JournalStage::Failed | JournalStage::Abandoned)
}

fn allowed(old: &StoredIssueJournal, new: &StoredIssueJournal) -> bool {
    use JournalStage as S;
    if matches!(old.stage, S::Published | S::Failed | S::Abandoned) {
        return false;
    }
    old.stage == new.stage
        || matches!(new.stage, S::Failed | S::Abandoned)
        || matches!(
            (old.stage, new.stage),
            (S::Prepared, S::Rendered) | (S::Rendered, S::Committed) | (S::Committed, S::Published)
        )
        || (old.stage == S::Rendered && new.stage == S::Prepared && new.attempt == old.attempt + 1)
}

impl BlobTx for FakeTx {
    fn register_blob(&mut self, blob: &BlobRef, _: UtcTimestamp) -> Result<()> {
        if !self
            .data
            .docs
            .blobs
            .iter()
            .any(|row| row.sha256 == blob.sha256)
        {
            self.data.docs.blobs.push(blob.clone());
        }
        Ok(())
    }
    fn blob(&mut self, sha256: &str) -> Result<Option<BlobRef>> {
        let found = self.data.docs.blobs.iter().find(|row| row.sha256 == sha256);
        Ok(found.cloned())
    }
}

impl IssuerTx for FakeTx {
    fn issuer(&mut self) -> Result<Option<StoredIssuer>> {
        Ok(self.data.docs.issuer.clone())
    }
    fn save_issuer(&mut self, issuer: &StoredIssuer) -> Result<()> {
        self.data.docs.issuer = Some(issuer.clone());
        Ok(())
    }
}

impl FactsTx for FakeTx {
    fn facts(&mut self, id: RecordId) -> Result<Option<StoredFacts>> {
        Ok(self
            .data
            .docs
            .facts
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }
    fn facts_of(&mut self, record: RecordKey) -> Result<Option<StoredFacts>> {
        let found = self.data.docs.facts.iter().find(|row| row.record == record);
        Ok(found.cloned())
    }
    fn insert_facts(&mut self, facts: &StoredFacts) -> Result<()> {
        self.data.docs.registered(&facts.facts_sha256)?;
        if self.facts_of(facts.record)?.is_some() {
            return Err(BackendError::Storage);
        }
        self.data.docs.facts.push(facts.clone());
        Ok(())
    }
}

impl RenditionTx for FakeTx {
    fn rendition(&mut self, id: RenditionId) -> Result<Option<StoredRendition>> {
        let found = self.data.docs.renditions.iter().find(|row| row.id == id);
        Ok(found.cloned())
    }
    fn list_renditions(
        &mut self,
        _: &DocumentQuery,
        _: Option<&Keyset>,
        _: u16,
    ) -> Result<Vec<StoredRendition>> {
        Ok(self.data.docs.renditions.clone())
    }
    fn original_of(&mut self, record: RecordKey) -> Result<Option<StoredRendition>> {
        let rows = &self.data.docs.renditions;
        let found = rows
            .iter()
            .find(|row| row.record == record && row.role == RenditionRole::Original);
        Ok(found.cloned())
    }
    fn version_is_used(&mut self, version: TemplateVersionId) -> Result<bool> {
        let rows = &self.data.docs.renditions;
        Ok(rows.iter().any(|row| row.template_version == version))
    }
    fn insert_rendition(&mut self, rendition: &StoredRendition) -> Result<()> {
        let docs = &self.data.docs;
        docs.registered(&rendition.snapshot_sha256)?;
        docs.registered(&rendition.pdf_sha256)?;
        docs.registered(&rendition.bundle_sha256)?;
        if let Some(report) = &rendition.validation.report_sha256 {
            docs.registered(report)?;
        }
        if rendition.role == RenditionRole::Original
            && self.original_of(rendition.record)?.is_some()
        {
            return Err(BackendError::OriginalExists);
        }
        self.data.docs.renditions.push(rendition.clone());
        Ok(())
    }
}

impl IssueJournalTx for FakeTx {
    fn journal_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredIssueJournal>> {
        let mut rows = self.data.docs.journals.iter().filter(|row| row.key == *key);
        let found = rows
            .clone()
            .find(|row| live(row))
            .or_else(|| rows.next_back());
        Ok(found.cloned())
    }
    fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>> {
        let rows = self.data.docs.journals.iter();
        let open = rows.filter(|row| live(row) && row.stage != JournalStage::Published);
        Ok(open.cloned().collect())
    }
    fn insert_journal(&mut self, row: &StoredIssueJournal) -> Result<()> {
        let rows = &self.data.docs.journals;
        if rows.iter().any(|old| old.key == row.key && live(old)) {
            return Err(BackendError::Storage);
        }
        self.data.docs.journals.push(row.clone());
        Ok(())
    }
    fn update_journal(&mut self, row: &StoredIssueJournal) -> Result<()> {
        for hash in [&row.pdf_sha256, &row.bundle_sha256, &row.report_sha256]
            .into_iter()
            .flatten()
        {
            self.data.docs.registered(hash)?;
        }
        let rows = &mut self.data.docs.journals;
        let old = rows
            .iter_mut()
            .find(|old| old.id == row.id)
            .ok_or(BackendError::NotFound)?;
        if !allowed(old, row) {
            return Err(BackendError::Storage);
        }
        *old = row.clone();
        Ok(())
    }
}

impl IncidentTx for FakeTx {
    fn list_incidents(
        &mut self,
        _: &IncidentQuery,
        _: Option<&Keyset>,
        _: u16,
    ) -> Result<Vec<StoredIncident>> {
        Ok(self.data.docs.incidents.clone())
    }
    fn open_incident(
        &mut self,
        subject: &StoredSubject,
        expected_sha256: &str,
    ) -> Result<Option<StoredIncident>> {
        let found = self.data.docs.incidents.iter().find(|row| {
            row.resolved.is_none()
                && row.subject == *subject
                && row.expected_sha256 == expected_sha256
        });
        Ok(found.cloned())
    }
    fn insert_incident(&mut self, incident: &StoredIncident) -> Result<()> {
        self.data.docs.registered(&incident.expected_sha256)?;
        self.data.docs.incidents.push(incident.clone());
        Ok(())
    }
    fn resolve_incident(
        &mut self,
        _: IncidentId,
        _: UtcTimestamp,
        _: IncidentResolution,
    ) -> Result<()> {
        unreachable!("no document use case resolves an incident")
    }
}
