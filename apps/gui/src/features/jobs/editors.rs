//! The job editors open at once (FR-39 to FR-43, C66). Each is an open record:
//! its own draft, base revision and conflict state, found again by the id its
//! requests carried. A reply goes to the record that sent it, and the answer of
//! a record closed meanwhile is dropped.

use std::collections::HashMap;

use wl_backend_api::{BackendError, FieldId, Language, RecordId};

use super::form::{JobForm, STATUS_SEPARATOR};
use super::worker::{Refs, Write};
use crate::features::catalog::editing::{Form, Target};
use crate::forms::draft::Draft;
use crate::forms::records::{
    DraftId, OpenRecord, OpenRecords, OpenRefusal, RecordSummary, Refusal, SaveOutcome,
};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::conflict::{Difference, Resolution};
use crate::widgets::special_status;
use crate::worker::{RequestTag, Tags};

/// What a record of this module is called in the strip and the guard.
const KIND: &str = "job";

/// What one editor keeps besides its draft.
#[derive(Default)]
struct Notes {
    /// The first refused field takes the focus once.
    focus: bool,
    /// Why the last save, or the comparison, failed.
    failure: Option<Failure>,
    /// The job as read again after a conflict, and its revision.
    current: Option<(i64, JobForm)>,
    /// The fields the shown differences are about, in their order.
    fields: Vec<FieldId>,
    reading: Option<RequestTag>,
    read_failed: bool,
}

#[derive(Default)]
pub struct Editors {
    records: OpenRecords<JobForm>,
    notes: HashMap<DraftId, Notes>,
}

impl Editors {
    /// Opens an editor, or shows the one already open for the same job. The
    /// oldest clean editor is closed to make room; with none to close the
    /// editor is not opened and nothing is lost.
    pub fn open(
        &mut self,
        job: Option<(RecordId, i64)>,
        title: String,
        form: JobForm,
    ) -> Result<DraftId, OpenRefusal> {
        let (record, revision) = (job.map(|(id, _)| id), job.map(|(_, revision)| revision));
        let opened = self.records.open(KIND, record, title, revision, form)?;
        if let Some(closed) = opened.closed {
            self.notes.remove(&closed);
        }
        self.notes.entry(opened.id).or_insert_with(|| Notes {
            focus: true,
            ..Notes::default()
        });
        Ok(opened.id)
    }

    pub fn active_id(&self) -> Option<DraftId> {
        self.records.active()
    }

    pub fn active(&self) -> Option<&OpenRecord<JobForm>> {
        self.records.get(self.records.active()?)
    }

    pub fn active_mut(&mut self) -> Option<&mut OpenRecord<JobForm>> {
        let id = self.records.active()?;
        self.records.get_mut(id)
    }

    pub fn get_mut(&mut self, id: DraftId) -> Option<&mut OpenRecord<JobForm>> {
        self.records.get_mut(id)
    }

    pub fn summaries(&self) -> Vec<RecordSummary> {
        self.records.summaries()
    }

    pub fn is_dirty(&self) -> bool {
        self.records.iter().any(|open| open.draft().is_dirty())
    }

    pub fn is_saving(&self) -> bool {
        self.records.iter().any(|open| open.draft().is_saving())
    }

    pub fn show(&mut self, id: DraftId) {
        self.records.show(id);
    }

    pub fn close(&mut self, id: DraftId) -> bool {
        self.notes.remove(&id);
        self.records.close(id)
    }

    pub fn discard(&mut self, id: DraftId) {
        let Some(open) = self.records.get_mut(id) else {
            return;
        };
        open.draft_mut().discard();
        self.settle(id);
    }

    /// The dataset was replaced: each save in flight fails here and every
    /// draft is kept, marked.
    pub fn dataset_changed(&mut self) {
        self.records.dataset_changed();
    }

    pub fn failure(&self, id: DraftId) -> Option<Failure> {
        self.notes.get(&id)?.failure
    }

    /// Whether the focus moves to a field of this editor, asked once.
    pub fn take_focus(&mut self, id: DraftId) -> bool {
        self.notes
            .get_mut(&id)
            .is_some_and(|notes| std::mem::take(&mut notes.focus))
    }

    /// The write of one editor and the tag its reply will carry. Nothing is
    /// sent while a save is in flight, before a conflict is resolved, for a
    /// draft of another dataset or for entries that cannot be read; those are
    /// refused beside their fields, and the first of them takes the focus.
    pub fn submit(
        &mut self,
        id: DraftId,
        language: Language,
        tags: &mut Tags,
        view: &'static str,
    ) -> Option<(RequestTag, Write)> {
        let open = self.records.get(id)?;
        let target = open
            .record()
            .zip(open.base_revision())
            .map(|(id, revision)| Target { id, revision });
        let sent = self
            .records
            .submit(id, tags, view, |form| form.write(target, language));
        match sent {
            Ok(sent) => {
                self.notes.entry(id).or_default().failure = None;
                Some(sent)
            }
            Err(Refusal::Invalid) => {
                self.notes.entry(id).or_default().focus = true;
                None
            }
            Err(_) => None,
        }
    }

    /// Applies the answer of a save to the editor that sent it; `None` for the
    /// answer of a closed editor or of a save no longer awaited.
    pub fn reply(
        &mut self,
        tag: RequestTag,
        result: Result<(), Failure>,
    ) -> Option<(DraftId, SaveOutcome)> {
        let failure = result.err();
        let sent = match failure {
            None => Ok(()),
            Some(Failure::Backend(error)) => Err(error),
            Some(Failure::BackendUnavailable) => Err(BackendError::Storage),
        };
        let (id, outcome) = self.records.reply(tag, sent)?;
        let notes = self.notes.entry(id).or_default();
        notes.failure = failure;
        notes.focus = failure.is_some();
        Some((id, outcome))
    }

    /// The editors in conflict that have not read the job again: each gets the
    /// tag its reply will carry and the job to read.
    pub fn reads(&mut self, tags: &mut Tags, view: &'static str) -> Vec<(RequestTag, RecordId)> {
        let conflicts = self.records.iter().filter(|open| open.conflict().is_some());
        let wanted: Vec<_> = conflicts
            .filter_map(|open| Some((open.id(), open.record()?)))
            .collect();
        let mut reads = Vec::new();
        for (id, job) in wanted {
            let notes = self.notes.entry(id).or_default();
            if notes.current.is_none() && notes.reading.is_none() && !notes.read_failed {
                let tag = tags.next_record(view, id);
                notes.reading = Some(tag);
                reads.push((tag, job));
            }
        }
        reads
    }

    /// The job as read again for the editor that asked.
    pub fn compared(&mut self, tag: RequestTag, read: Result<(i64, JobForm), Failure>) {
        let Some(id) = tag.draft else {
            return;
        };
        let Some(notes) = self.notes.get_mut(&id).filter(|n| n.reading == Some(tag)) else {
            return;
        };
        notes.reading = None;
        match read {
            Ok(current) => notes.current = Some(current),
            Err(failure) => {
                notes.failure = Some(failure);
                notes.read_failed = true;
            }
        }
    }

    /// A comparison that failed is read again.
    pub fn retry_reads(&mut self) {
        for notes in self.notes.values_mut() {
            notes.read_failed = false;
            if notes.current.is_none() {
                notes.failure = None;
            }
        }
    }

    /// What differs between each draft in conflict and the job as it is now.
    pub fn refresh_differences(&mut self, texts: &'static Catalog, refs: Option<&Refs>) {
        let ids: Vec<DraftId> = self.notes.keys().copied().collect();
        for id in ids {
            let Some(open) = self
                .records
                .get(id)
                .filter(|open| open.conflict().is_some())
            else {
                continue;
            };
            let Some((revision, current)) = self.notes.get(&id).and_then(|n| n.current.as_ref())
            else {
                continue;
            };
            let (fields, differences) = differences(open.draft().value(), current, texts, refs);
            let revision = *revision;
            self.records.compare(id, revision, differences);
            self.notes.entry(id).or_default().fields = fields;
        }
    }

    pub fn resolve(
        &mut self,
        id: DraftId,
        resolution: Resolution,
        texts: &'static Catalog,
        refs: Option<&Refs>,
    ) {
        let Some((revision, current)) = self.notes.get(&id).and_then(|n| n.current.clone()) else {
            return;
        };
        match resolution {
            Resolution::TakeCurrent(index) => {
                let field = self
                    .notes
                    .get(&id)
                    .and_then(|n| n.fields.get(index).copied());
                if let (Some(field), Some(open)) = (field, self.records.get_mut(id)) {
                    open.draft_mut().value_mut().take(&current, field);
                }
                self.refresh_differences(texts, refs);
            }
            Resolution::KeepDraft => {
                if let Some(open) = self.records.get_mut(id) {
                    let typed = open.draft().value().clone();
                    *open.draft_mut() = Draft::new(current);
                    *open.draft_mut().value_mut() = typed;
                }
                self.records.keep_draft(id);
                self.settle(id);
            }
            Resolution::Reload => {
                if let Some(open) = self.records.get_mut(id) {
                    *open.draft_mut() = Draft::new(current);
                    open.set_base_revision(Some(revision));
                }
                self.records.dismiss_conflict(id);
                self.settle(id);
            }
        }
    }

    /// The comparison is over: what was read for it is dropped.
    fn settle(&mut self, id: DraftId) {
        let notes = self.notes.entry(id).or_default();
        notes.current = None;
        notes.fields.clear();
        notes.failure = None;
        notes.reading = None;
        notes.read_failed = false;
    }
}

/// The entries that differ, with the fields they belong to.
fn differences(
    draft: &JobForm,
    current: &JobForm,
    texts: &'static Catalog,
    refs: Option<&Refs>,
) -> (Vec<FieldId>, Vec<Difference>) {
    let typed = draft.entries().into_iter();
    let differing = typed
        .zip(current.entries())
        .filter(|((_, mine), (_, theirs))| mine != theirs);
    differing
        .map(|((field, mine), (_, theirs))| {
            let name = format!("field.{}", field.code());
            let difference = Difference::new(
                texts.tr(&name),
                shown(refs, field, mine, texts),
                shown(refs, field, theirs, texts),
            );
            (field, difference)
        })
        .unzip()
}

/// A compared entry as the owner reads it.
fn shown(refs: Option<&Refs>, field: FieldId, value: String, texts: &'static Catalog) -> String {
    let Some(refs) = refs else {
        return value;
    };
    if field == FieldId::JobSpecialStatuses {
        return status_names(refs, &value, texts);
    }
    let name = match field {
        FieldId::JobServiceGroup => refs
            .groups
            .iter()
            .find(|group| group.id.0.to_string() == value)
            .map(|group| group.name.clone()),
        FieldId::JobService => refs
            .services
            .iter()
            .find(|service| service.id.0.to_string() == value)
            .map(|service| service.name.clone()),
        _ => None,
    };
    name.unwrap_or(value)
}

/// The names behind a compared list of status identifiers.
fn status_names(refs: &Refs, value: &str, texts: &'static Catalog) -> String {
    let compared: Vec<&str> = value.split(STATUS_SEPARATOR).collect();
    let names: Vec<String> = refs
        .statuses
        .iter()
        .filter(|status| compared.contains(&status.id.0.to_string().as_str()))
        .map(|status| special_status::name(status, texts))
        .collect();
    names.join(", ")
}
