//! The records open at once (FR-39 to FR-43, C66).
//!
//! Each open record has its own draft, base revision and conflict state, keyed
//! by a `DraftId` that no other record of the window shares, outside egui
//! memory. A reply is delivered by the id its request carried, so a record
//! never receives the answer of another, and the answer of a record closed
//! meanwhile is dropped. A change of dataset fails the saves in flight and keeps
//! every draft, marked: nothing is written into the new dataset.

use std::sync::atomic::{AtomicU64, Ordering};

use wl_backend_api::{BackendError, FieldError, RecordId};

use super::draft::Draft;
use crate::widgets::conflict::{Conflict, Difference};
use crate::worker::{RequestTag, Tags};

/// How many records may stay open (canon C66, EC-26).
pub const MAX_OPEN: usize = 12;

/// Names one open record for the life of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DraftId(u64);

impl DraftId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// How the save of one record ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    Failed(BackendError),
    /// The record was changed elsewhere: its resolver is open.
    Conflict,
    /// Decided here: the dataset was replaced while the save was in flight.
    DatasetChanged,
}

/// Why a record was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRefusal {
    /// Every open record has unsaved changes or a save in flight.
    Full,
}

/// Why a save was not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The record is closed.
    Closed,
    /// A save of this record is already in flight.
    InFlight,
    /// The draft belongs to a dataset that is no longer open.
    DatasetChanged,
    /// The record was changed elsewhere and the conflict is not resolved.
    Conflict,
    /// An entry cannot be read; the draft holds the field errors.
    Invalid,
}

/// The record that was opened, and the clean one closed to make room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    pub id: DraftId,
    pub closed: Option<DraftId>,
}

/// What the strip and the guard show of one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSummary {
    pub id: DraftId,
    pub title: String,
    pub dirty: bool,
    pub saving: bool,
    pub conflict: bool,
    /// Kept from a dataset that is no longer open.
    pub marked: bool,
    pub active: bool,
}

pub struct OpenRecord<T> {
    id: DraftId,
    kind: &'static str,
    record: Option<RecordId>,
    title: String,
    base_revision: Option<i64>,
    draft: Draft<T>,
    conflict: Option<Conflict>,
    pending: Option<RequestTag>,
    outcome: Option<SaveOutcome>,
    marked: bool,
}

impl<T: Clone + PartialEq> OpenRecord<T> {
    pub fn id(&self) -> DraftId {
        self.id
    }

    /// The stored record, or none for one that is being created.
    pub fn record(&self) -> Option<RecordId> {
        self.record
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// The revision the draft was started from.
    pub fn base_revision(&self) -> Option<i64> {
        self.base_revision
    }

    pub fn set_base_revision(&mut self, revision: Option<i64>) {
        self.base_revision = revision;
    }

    pub fn draft(&self) -> &Draft<T> {
        &self.draft
    }

    pub fn draft_mut(&mut self) -> &mut Draft<T> {
        &mut self.draft
    }

    pub fn conflict(&self) -> Option<&Conflict> {
        self.conflict.as_ref()
    }

    pub fn conflict_mut(&mut self) -> Option<&mut Conflict> {
        self.conflict.as_mut()
    }

    /// How the last save ended; none before one.
    #[cfg(test)]
    pub fn outcome(&self) -> Option<SaveOutcome> {
        self.outcome
    }

    /// Whether the draft is kept from a dataset that is no longer open.
    pub fn is_marked(&self) -> bool {
        self.marked
    }

    /// A save is in flight or unsaved text would be lost: it may not be closed
    /// to make room.
    fn is_busy(&self) -> bool {
        self.draft.is_dirty() || self.draft.is_saving()
    }
}

pub struct OpenRecords<T> {
    records: Vec<OpenRecord<T>>,
    active: Option<DraftId>,
}

impl<T> Default for OpenRecords<T> {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            active: None,
        }
    }
}

impl<T: Clone + PartialEq> OpenRecords<T> {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// The records in the order they were opened.
    pub fn iter(&self) -> impl Iterator<Item = &OpenRecord<T>> {
        self.records.iter()
    }

    pub fn get(&self, id: DraftId) -> Option<&OpenRecord<T>> {
        self.records.iter().find(|record| record.id == id)
    }

    pub fn get_mut(&mut self, id: DraftId) -> Option<&mut OpenRecord<T>> {
        self.records.iter_mut().find(|record| record.id == id)
    }

    /// The record shown, if any is open.
    pub fn active(&self) -> Option<DraftId> {
        self.active
    }

    pub fn show(&mut self, id: DraftId) {
        if self.get(id).is_some() {
            self.active = Some(id);
        }
    }

    /// Opens a record with its own draft, or shows the one already open for the
    /// same stored record. At the limit the oldest clean record is closed; if
    /// none is clean the record is not opened and nothing is lost.
    pub fn open(
        &mut self,
        kind: &'static str,
        record: Option<RecordId>,
        title: impl Into<String>,
        base_revision: Option<i64>,
        value: T,
    ) -> Result<Opened, OpenRefusal> {
        let same =
            |open: &OpenRecord<T>| record.is_some() && open.record == record && open.kind == kind;
        if let Some(open) = self.records.iter().find(|open| same(open)) {
            let id = open.id;
            self.active = Some(id);
            return Ok(Opened { id, closed: None });
        }
        let closed = if self.records.len() >= MAX_OPEN {
            let clean = self.records.iter().position(|open| !open.is_busy());
            let clean = clean.ok_or(OpenRefusal::Full)?;
            Some(self.records.remove(clean).id)
        } else {
            None
        };
        let id = DraftId::next();
        self.records.push(OpenRecord {
            id,
            kind,
            record,
            title: title.into(),
            base_revision,
            draft: Draft::new(value),
            conflict: None,
            pending: None,
            outcome: None,
            marked: false,
        });
        self.active = Some(id);
        Ok(Opened { id, closed })
    }

    /// Closes a record whatever it holds: the guard has been answered.
    pub fn close(&mut self, id: DraftId) -> bool {
        let before = self.records.len();
        self.records.retain(|record| record.id != id);
        let closed = self.records.len() != before;
        if closed && self.active == Some(id) {
            self.active = self.records.last().map(|record| record.id);
        }
        closed
    }

    /// The request of one record's save and the tag its reply will carry.
    /// Nothing is sent for a closed record, while a save is in flight, for a
    /// draft of another dataset, before a conflict is resolved or for entries
    /// that cannot be read.
    pub fn submit<R>(
        &mut self,
        id: DraftId,
        tags: &mut Tags,
        view: &'static str,
        request: impl FnOnce(&T) -> Result<R, Vec<FieldError>>,
    ) -> Result<(RequestTag, R), Refusal> {
        let record = self.get_mut(id).ok_or(Refusal::Closed)?;
        if record.marked {
            return Err(Refusal::DatasetChanged);
        }
        if record.draft.is_saving() {
            return Err(Refusal::InFlight);
        }
        if record.conflict.is_some() {
            return Err(Refusal::Conflict);
        }
        let request = record.draft.submit(request).ok_or(Refusal::Invalid)?;
        let tag = tags.next_record(view, id);
        record.pending = Some(tag);
        record.outcome = None;
        Ok((tag, request))
    }

    /// Applies the answer to the save that carried `tag` to the record that
    /// sent it. An answer for a closed record, or for a save no longer awaited,
    /// is dropped.
    pub fn reply(
        &mut self,
        tag: RequestTag,
        result: Result<(), BackendError>,
    ) -> Option<(DraftId, SaveOutcome)> {
        let id = tag.draft?;
        let record = self.get_mut(id)?;
        if record.pending != Some(tag) {
            return None;
        }
        record.pending = None;
        let outcome = match result {
            Ok(()) => {
                record.draft.save_succeeded();
                SaveOutcome::Saved
            }
            Err(BackendError::Conflict) => {
                record.draft.save_failed(BackendError::Conflict);
                record.conflict = Some(Conflict::default());
                SaveOutcome::Conflict
            }
            Err(error) => {
                record.draft.save_failed(error);
                SaveOutcome::Failed(error)
            }
        };
        record.outcome = Some(outcome);
        Some((id, outcome))
    }

    /// The record as read again after a conflict: what differs from the draft.
    pub fn compare(&mut self, id: DraftId, revision: i64, differences: Vec<Difference>) {
        if let Some(conflict) = self.get_mut(id).and_then(OpenRecord::conflict_mut) {
            conflict.compared(revision, differences);
        }
    }

    /// Keeps the draft and starts from the revision it was compared with, so
    /// that the next save is revalidated against it.
    pub fn keep_draft(&mut self, id: DraftId) {
        let Some(record) = self.get_mut(id) else {
            return;
        };
        let current = record
            .conflict
            .as_ref()
            .and_then(Conflict::current_revision);
        if let Some(revision) = current {
            record.base_revision = Some(revision);
            record.conflict = None;
        }
    }

    /// Closes the resolver of one record: the draft stays and nothing is written.
    pub fn dismiss_conflict(&mut self, id: DraftId) {
        if let Some(record) = self.get_mut(id) {
            record.conflict = None;
        }
    }

    /// The dataset was replaced. Each save in flight fails here, without waiting
    /// for an answer of the old dataset, and every draft is kept and marked.
    pub fn dataset_changed(&mut self) -> Vec<(DraftId, SaveOutcome)> {
        let mut failed = Vec::new();
        for record in &mut self.records {
            record.marked = true;
            if record.pending.take().is_some() {
                record.draft.abandon_save();
                record.outcome = Some(SaveOutcome::DatasetChanged);
                failed.push((record.id, SaveOutcome::DatasetChanged));
            }
        }
        failed
    }

    pub fn summaries(&self) -> Vec<RecordSummary> {
        let summary = |record: &OpenRecord<T>| RecordSummary {
            id: record.id,
            title: record.title.clone(),
            dirty: record.draft.is_dirty(),
            saving: record.draft.is_saving(),
            conflict: record.conflict.is_some(),
            marked: record.marked,
            active: self.active == Some(record.id),
        };
        self.records.iter().map(summary).collect()
    }
}
