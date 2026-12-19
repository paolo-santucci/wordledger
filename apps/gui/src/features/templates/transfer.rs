//! V119 (import a portable template) and the export of a version (OQ-16).
// <!-- CANON GAP: C34 asks for a path chooser; no native chooser reaches the GUI,
// so each path is typed. -->
// <!-- CANON GAP: V119 stages a bundle and validates it before anything is stored.
// The library validates and stores in one call, and what it stores is a draft:
// nothing is published, and a refused bundle stores nothing. -->
// UI-CANON-0.7 amendment AM-03 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the export of a template bundle is a path field and a button of the
// existing components.

use eframe::egui;
use wl_backend_api::{
    BackendError, ImportReport, RenderDiagnostic, TemplateId, TemplateVersionRef, UserChosenPath,
};

use super::labels;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::worker::{Command, RequestTag};

pub const IMPORT: &str = "templates_import";
pub const EXPORT: &str = "templates_export";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Back,
    /// Opens the versions of the template the bundle was stored as.
    OpenDraft(TemplateId),
}

#[derive(Default)]
pub struct Import {
    path: String,
    pending: Option<RequestTag>,
    result: Option<Result<ImportReport, Failure>>,
}

impl Import {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The report of a bundle that was stored, for the module to read the
    /// catalogue again. A stale reply changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> bool {
        if self.pending.take_if(|asked| *asked == tag).is_none() {
            return false;
        }
        let result = result.and_then(|reply| match reply {
            Reply::Imported(report) => Ok(report),
            _ => Err(Failure::BackendUnavailable),
        });
        let stored = result.is_ok();
        self.result = Some(result);
        stored
    }

    pub fn invalidate(&mut self) {
        if self.pending.take().is_some() {
            self.result = Some(Err(Failure::BackendUnavailable));
        }
    }

    fn start(&mut self, cx: &mut Context) {
        if self.pending.is_some() || self.path.trim().is_empty() {
            return;
        }
        let zip = UserChosenPath::new(self.path.trim().into());
        let tag = cx.tags.next(IMPORT);
        self.pending = Some(tag);
        self.result = None;
        cx.send(Command::Templates(tag, Request::Import(zip)));
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) -> Option<Intent> {
        let texts = cx.texts;
        let mut intent = None;
        if ui.button(texts.tr("templates.import.back")).clicked() {
            intent = Some(Intent::Back);
        }
        ui.heading(texts.tr("templates.import.title"));
        let field = Field {
            label: texts.tr("templates.import.path"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut self.path, texts);
        form::read_only(
            ui,
            texts.tr("templates.import.fonts"),
            texts.tr("templates.import.no_fonts"),
        );
        self.outcome(ui, texts);
        let start = egui::Button::new(texts.tr("templates.import.validate"));
        let ready = self.pending.is_none() && !self.path.trim().is_empty();
        if ui.add_enabled(ready, start).clicked() {
            self.start(cx);
        }
        if let Some(Ok(report)) = &self.result
            && ui.button(texts.tr("templates.import.open_draft")).clicked()
        {
            intent = Some(Intent::OpenDraft(report.draft.template));
        }
        intent
    }

    fn outcome(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(texts.tr("templates.import.validating"));
            });
        }
        match &self.result {
            None => {}
            Some(Err(failure)) => refusal(ui, *failure, texts),
            Some(Ok(report)) => {
                let files = report.files.to_string();
                let version = labels::version_no(report.draft.version_no);
                let args = [("files", files.as_str()), ("version", version.as_str())];
                let passed =
                    texts.tr_plural("templates.import.passed", u64::from(report.files), &args);
                form::read_only(ui, texts.tr("templates.import.validation"), &passed);
                warnings(ui, &report.warnings, texts);
            }
        }
    }
}

/// Why a bundle was refused. An unsafe entry covers a font as well as a link,
/// a module or a path outside the bundle, and the owner is told so.
fn refusal(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    labels::failure(ui, failure, texts);
    let explanation = match failure {
        Failure::Backend(BackendError::ImportUnsafeEntry) => "templates.import.unsafe",
        Failure::Backend(BackendError::ImportTooLarge) => "templates.import.too_large",
        _ => return,
    };
    ui.label(texts.tr(explanation));
}

fn warnings(ui: &mut egui::Ui, warnings: &[RenderDiagnostic], texts: &'static Catalog) {
    if warnings.is_empty() {
        return;
    }
    ui.strong(texts.tr("templates.import.warnings"));
    for warning in warnings {
        let place = warning.path.as_deref().unwrap_or_default();
        ui.label(format!("{place} {}", warning.message).trim().to_owned());
    }
}

pub struct Export {
    version: TemplateVersionRef,
    path: String,
    pending: Option<RequestTag>,
    result: Option<Result<(), Failure>>,
}

impl Export {
    pub fn new(version: TemplateVersionRef) -> Self {
        Self {
            version,
            path: String::new(),
            pending: None,
            result: None,
        }
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.pending.take_if(|asked| *asked == tag).is_none() {
            return;
        }
        self.result = Some(result.and_then(|reply| match reply {
            Reply::Exported => Ok(()),
            _ => Err(Failure::BackendUnavailable),
        }));
    }

    pub fn invalidate(&mut self) {
        if self.pending.take().is_some() {
            self.result = Some(Err(Failure::BackendUnavailable));
        }
    }

    fn start(&mut self, cx: &mut Context) {
        if self.pending.is_some() || self.path.trim().is_empty() {
            return;
        }
        let target = UserChosenPath::new(self.path.trim().into());
        let tag = cx.tags.next(EXPORT);
        self.pending = Some(tag);
        self.result = None;
        let version = self.version.version;
        cx.send(Command::Templates(tag, Request::Export { version, target }));
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) -> Option<Intent> {
        let texts = cx.texts;
        let mut intent = None;
        if ui.button(texts.tr("templates.export.back")).clicked() {
            intent = Some(Intent::Back);
        }
        let number = labels::version_no(self.version.version_no);
        ui.heading(texts.tr_args("templates.export.title", &[("version", &number)]));
        let field = Field {
            label: texts.tr("templates.export.path"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut self.path, texts);
        match &self.result {
            None => {}
            Some(Ok(())) => {
                ui.label(texts.tr("templates.export.done"));
            }
            Some(Err(failure)) => {
                labels::failure(ui, *failure, texts);
            }
        }
        let run = egui::Button::new(texts.tr("templates.export.run"));
        let ready = self.pending.is_none() && !self.path.trim().is_empty();
        if ui.add_enabled(ready, run).clicked() {
            self.start(cx);
        }
        intent
    }
}
