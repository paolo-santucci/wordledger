//! The Defaults tab of V28: one global default per document type. A default pins
//! a version; a saved default that became incompatible stays visible with its
//! reason and is never replaced silently (C63, OD-6, OD-9).
// <!-- CANON GAP: V28 asks for a default per document type and locale, and for a
// "validation pending" state. The contract keeps one default per type, checked
// for the language asked, and has no pending state. -->
// <!-- CANON GAP: the contract cannot read the revision of a default, only the
// one a write returns. A default set before this window saved one is written with
// no revision, which the library refuses as a conflict. -->

use std::collections::HashMap;

use eframe::egui;
use wl_backend_api::{
    DefaultChoice, DocumentType, Incompatibility, Language, Resolution, ResolutionStep, TemplateId,
    TemplateRow, TemplateVersionId, TemplateVersionRef,
};

use super::labels;
use super::worker::{DefaultWrite, Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Commit};
use crate::widgets::paged::Remote;
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status::{self, Tone};
use crate::worker::{Command, RequestTag};

pub const LOAD: &str = "templates_defaults";
pub const SAVE: &str = "templates_defaults_save";

type Answers = Vec<(DocumentType, Result<Resolution, Failure>)>;

/// What one row says about its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Compatible { newer: bool },
    NotSet,
    Incompatible(Incompatibility),
    Unavailable(Failure),
}

#[derive(Default)]
pub struct Defaults {
    loaded: Remote<Answers>,
    language: Language,
    /// The rows changed and not saved; `None` is "Not set".
    staged: HashMap<DocumentType, Option<TemplateVersionRef>>,
    /// What this window last saw written, which the next write has to name.
    revisions: HashMap<DocumentType, i64>,
    saving: Option<RequestTag>,
    failures: HashMap<DocumentType, Failure>,
}

impl Defaults {
    pub fn needs_load(&self, language: Language) -> bool {
        if self.language != language && !self.loaded.is_loading() {
            return true;
        }
        self.loaded.needs_load()
    }

    pub fn load(&mut self, cx: &mut Context) {
        self.language = cx.language;
        let tag = self.loaded.begin(cx.tags, LOAD);
        cx.send(Command::Templates(tag, Request::Defaults(cx.language)));
    }

    pub fn apply_loaded(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Defaults(answers) => Ok(answers),
            _ => Err(Failure::BackendUnavailable),
        });
        self.loaded.accept(tag, result);
    }

    pub fn invalidate(&mut self) {
        self.loaded.invalidate();
        self.failures.clear();
        if self.saving.take().is_some() {
            self.fail_all(Failure::BackendUnavailable);
        }
    }

    fn answer(&self, doc_type: DocumentType) -> Option<&Result<Resolution, Failure>> {
        let answers = self.loaded.value()?;
        answers
            .iter()
            .find(|(found, _)| *found == doc_type)
            .map(|(_, answer)| answer)
    }

    /// The default the library holds: the version it resolves, or the one it
    /// refused for this language.
    pub fn baseline(&self, doc_type: DocumentType) -> Option<TemplateVersionRef> {
        let resolution = self.answer(doc_type)?.as_ref().ok()?;
        resolution.resolved.or_else(|| {
            let global = resolution
                .rejected
                .iter()
                .find(|(step, _, _)| *step == ResolutionStep::Global);
            global.map(|(_, reference, _)| *reference)
        })
    }

    pub fn current(&self, doc_type: DocumentType) -> Option<TemplateVersionRef> {
        match self.staged.get(&doc_type) {
            Some(staged) => *staged,
            None => self.baseline(doc_type),
        }
    }

    pub fn status(&self, doc_type: DocumentType, rows: &[TemplateRow]) -> Status {
        let resolution = match self.answer(doc_type) {
            Some(Ok(resolution)) => resolution,
            Some(Err(failure)) => return Status::Unavailable(*failure),
            None => return Status::NotSet,
        };
        if let Some(reference) = resolution.resolved {
            return Status::Compatible {
                newer: newer_exists(reference, rows),
            };
        }
        let global = resolution
            .rejected
            .iter()
            .find(|(step, _, _)| *step == ResolutionStep::Global);
        match global {
            Some((_, _, why)) => Status::Incompatible(*why),
            None => Status::NotSet,
        }
    }

    /// Stages a value; one equal to what is held is not a change.
    pub fn stage(&mut self, doc_type: DocumentType, choice: Option<TemplateVersionRef>) {
        self.failures.remove(&doc_type);
        if choice == self.baseline(doc_type) {
            self.staged.remove(&doc_type);
        } else {
            self.staged.insert(doc_type, choice);
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self.staged.is_empty()
    }

    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    pub fn discard(&mut self) {
        self.staged.clear();
        self.failures.clear();
    }

    /// The templates that are a global default.
    pub fn is_default(&self, template: TemplateId) -> bool {
        DocumentType::ALL.into_iter().any(|doc_type| {
            self.baseline(doc_type)
                .is_some_and(|held| held.template == template)
        })
    }

    /// The version of a template that is the default, if it is one.
    pub fn default_version(&self, template: TemplateId) -> Option<TemplateVersionId> {
        let held = DocumentType::ALL
            .into_iter()
            .filter_map(|doc_type| self.baseline(doc_type));
        held.into_iter()
            .find(|held| held.template == template)
            .map(|held| held.version)
    }

    /// Sends one write for each changed row; none when nothing changed.
    pub fn save(&mut self, cx: &mut Context) {
        if self.saving.is_some() || self.staged.is_empty() {
            return;
        }
        let writes: Vec<DefaultWrite> = DocumentType::ALL
            .into_iter()
            .filter_map(|doc_type| {
                let choice = self.staged.get(&doc_type)?;
                Some(DefaultWrite {
                    doc_type,
                    choice: choice.map(|reference| DefaultChoice {
                        template: reference.template,
                        version: Some(reference.version),
                    }),
                    expected_revision: self.revisions.get(&doc_type).copied(),
                })
            })
            .collect();
        let tag = cx.tags.next(SAVE);
        self.saving = Some(tag);
        self.failures.clear();
        cx.send(Command::Templates(tag, Request::SaveDefaults(writes)));
    }

    pub fn apply_saved(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.saving != Some(tag) {
            return;
        }
        self.saving = None;
        let answers = match result {
            Ok(Reply::DefaultsSaved(answers)) => answers,
            Ok(_) => return self.fail_all(Failure::BackendUnavailable),
            Err(failure) => return self.fail_all(failure),
        };
        for (doc_type, answer) in answers {
            match answer {
                Ok(view) => {
                    self.staged.remove(&doc_type);
                    match view.revision {
                        Some(revision) => self.revisions.insert(doc_type, revision),
                        None => self.revisions.remove(&doc_type),
                    };
                }
                Err(failure) => {
                    self.failures.insert(doc_type, failure);
                }
            }
        }
        // What the library holds now is read again.
        self.loaded.invalidate();
    }

    fn fail_all(&mut self, failure: Failure) {
        for doc_type in self.staged.keys() {
            self.failures.insert(*doc_type, failure);
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[TemplateRow],
        language: Language,
        texts: &'static Catalog,
    ) -> Option<Commit> {
        let (dirty, saving) = (self.is_dirty(), self.is_saving());
        let id = egui::Id::new("templates-defaults-editor");
        let body = |ui: &mut egui::Ui| self.table(ui, rows, language, texts);
        let bar = |ui: &mut egui::Ui| form::commit_bar(ui, dirty, saving, texts);
        form::editor(ui, id, body, bar).1
    }

    /// C31 editor body: the failure of the read and one row for each type; the
    /// per-row failures of a save are part of the rows.
    fn table(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[TemplateRow],
        language: Language,
        texts: &'static Catalog,
    ) {
        if let Some(failure) = self.loaded.failure()
            && state::error(ui, failure, texts) == Some(PanelAction::Retry)
        {
            self.loaded.invalidate();
        }
        egui::Grid::new("templates-defaults")
            .striped(true)
            .show(ui, |ui| {
                ui.weak(texts.tr("templates.column.type"));
                ui.weak(texts.tr("templates.defaults.template"));
                ui.weak(texts.tr("templates.defaults.status"));
                ui.end_row();
                for doc_type in DocumentType::ALL {
                    self.row(ui, doc_type, rows, language, texts);
                    ui.end_row();
                }
            });
    }

    fn row(
        &mut self,
        ui: &mut egui::Ui,
        doc_type: DocumentType,
        rows: &[TemplateRow],
        language: Language,
        texts: &'static Catalog,
    ) {
        let name = ui.label(texts.tr(labels::doc_type(doc_type)));
        let current = self.current(doc_type);
        let shown = match current {
            Some(reference) => labels::version_text(reference, rows, language, texts),
            None => texts.tr("templates.defaults.not_set").to_owned(),
        };
        let mut choice = current;
        let combo = egui::ComboBox::from_id_salt(("templates-default", doc_type.code()))
            .selected_text(shown)
            .width(260.0)
            .show_ui(ui, |ui| {
                let unset = texts.tr("templates.defaults.not_set");
                ui.selectable_value(&mut choice, None, unset);
                for candidate in candidates(doc_type, rows) {
                    let text = labels::version_text(candidate, rows, language, texts);
                    ui.selectable_value(&mut choice, Some(candidate), text);
                }
            });
        combo.response.labelled_by(name.id);
        if choice != current {
            self.stage(doc_type, choice);
        }
        ui.vertical(|ui| {
            self.status_cell(ui, doc_type, rows, texts);
        });
    }

    fn status_cell(
        &self,
        ui: &mut egui::Ui,
        doc_type: DocumentType,
        rows: &[TemplateRow],
        texts: &'static Catalog,
    ) {
        match self.status(doc_type, rows) {
            Status::Compatible { newer } => {
                status::label(ui, Tone::Neutral, texts.tr("templates.defaults.compatible"));
                if newer {
                    ui.weak(texts.tr("templates.defaults.newer"));
                }
            }
            Status::NotSet => {
                ui.weak(texts.tr("templates.defaults.not_set"));
            }
            Status::Incompatible(why) => {
                status::label(
                    ui,
                    Tone::Warning,
                    texts.tr("templates.defaults.incompatible"),
                );
                ui.label(texts.tr(labels::incompatibility(why)));
            }
            Status::Unavailable(failure) => {
                status::label(ui, Tone::Danger, failure.message(texts));
            }
        }
        if self.staged.contains_key(&doc_type) {
            ui.weak(texts.tr("templates.defaults.unsaved"));
        }
        if let Some(failure) = self.failures.get(&doc_type) {
            status::label(ui, Tone::Danger, failure.message(texts));
            if !self.revisions.contains_key(&doc_type) {
                ui.weak(texts.tr("templates.defaults.revision_unknown"));
            }
        }
    }
}

/// The published versions a default may pin: the latest of each template of the
/// type.
pub fn candidates(doc_type: DocumentType, rows: &[TemplateRow]) -> Vec<TemplateVersionRef> {
    rows.iter()
        .filter(|row| row.doc_type == doc_type)
        .filter_map(|row| row.latest_published)
        .collect()
}

fn newer_exists(pinned: TemplateVersionRef, rows: &[TemplateRow]) -> bool {
    rows.iter()
        .find(|row| row.id == pinned.template)
        .and_then(|row| row.latest_published)
        .is_some_and(|latest| latest.version_no > pinned.version_no)
}
