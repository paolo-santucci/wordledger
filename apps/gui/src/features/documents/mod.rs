//! The documents module (V29, V104, V105, V121 to V123): the preview of a draft
//! and the archive of an issued document, reached from their records. The issue
//! review itself is drawn by the records that issue, with the panels of this
//! module, and its calls run here, on the thread of the library.
//!
//! Its previews use request tags whose view starts with `documents`, which is how
//! their replies find it.

mod archive;
#[cfg(test)]
pub(crate) mod documents_tests;
pub mod options;
pub mod panel;
mod preview;
pub mod stages;
mod view_archive;
mod view_preview;
pub mod worker;

use eframe::egui;
use wl_backend_api::{DocumentType, IssuedDocument, Language, PreviewPages, RecordKind, RecordRef};

use self::archive::Archive;
use self::preview::Preview;
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, credit_notes, invoices};
use crate::messages::Failure;
use crate::shell::Route;
use crate::worker::{Command, RequestTag};

pub use options::{Intent as ReviewIntent, Options, Review, TemplateChoice};

/// What a record asks of this module.
#[derive(Debug, Clone)]
pub enum Ask {
    /// The preview of a draft.
    Preview {
        record: RecordRef,
        doc_type: DocumentType,
        /// The language the preview starts with; the owner can change it.
        language: Language,
    },
    /// The archive of an issued document, with what the record knows of it.
    Archive {
        record: RecordRef,
        issued: Option<IssuedDocument>,
        /// What follows once the archive is read.
        then: ArchiveStep,
    },
}

/// The step to take once the archive is loaded.
// Open and Export are first asked by the invoice actions, TASK-30.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveStep {
    Show,
    Open,
    Export,
}

/// The module whose reply a reply of the library lane is.
pub enum Landed {
    Invoices(Result<invoices::worker::Reply, Failure>),
    CreditNotes(Result<credit_notes::worker::Reply, Failure>),
    Own(Result<worker::Reply, Failure>),
}

/// Sends a reply of the library lane to the module that asked, which its tag
/// names.
pub fn land(tag: RequestTag, reply: Result<worker::Reply, Failure>) -> Landed {
    use worker::Reply;
    let asked_by = |module: &str| tag.view.starts_with(module);
    match reply {
        Ok(Reply::Invoices(reply)) => Landed::Invoices(Ok(reply)),
        Ok(Reply::CreditNotes(reply)) => Landed::CreditNotes(Ok(reply)),
        Ok(Reply::Choices(choices)) if asked_by("invoices") => {
            Landed::Invoices(Ok(invoices::worker::Reply::Choices(choices)))
        }
        Ok(Reply::Choices(choices)) if asked_by("credit_notes") => {
            Landed::CreditNotes(Ok(credit_notes::worker::Reply::Choices(choices)))
        }
        Err(failure) if asked_by("invoices") => Landed::Invoices(Err(failure)),
        Err(failure) if asked_by("credit_notes") => Landed::CreditNotes(Err(failure)),
        own => Landed::Own(own),
    }
}

fn back_route(kind: RecordKind) -> Route {
    match kind {
        RecordKind::CreditNote => Route::CreditNotes,
        _ => Route::Invoices,
    }
}

#[derive(Default)]
enum View {
    #[default]
    Nothing,
    Preview(Box<Preview>),
    Archive(Box<Archive>),
}

#[derive(Default)]
pub struct Model {
    view: View,
}

impl Model {
    /// Shows what a record asked for.
    pub fn open(&mut self, ask: Ask) {
        self.view = match ask {
            Ask::Preview {
                record,
                doc_type,
                language,
            } => View::Preview(Box::new(Preview::new(record, doc_type, language))),
            Ask::Archive {
                record,
                issued,
                then,
            } => View::Archive(Box::new(Archive::new(record, issued, then))),
        };
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<worker::Reply, Failure>) {
        match &mut self.view {
            View::Preview(preview) if tag.view == preview::CHOICES => {
                let choices = result.and_then(|reply| match reply {
                    worker::Reply::Choices(choices) => Ok(choices),
                    _ => Err(Failure::BackendUnavailable),
                });
                preview.choices.accept(tag, choices);
            }
            View::Archive(archive) => archive.apply(tag, result),
            _ => {}
        }
    }

    pub fn apply_preview(&mut self, tag: RequestTag, result: Result<PreviewPages, Failure>) {
        if let View::Preview(preview) = &mut self.view {
            preview.apply(tag, result);
        }
    }

    /// Back to the record that asked.
    fn close(&mut self, route: Route, cx: &mut Context) {
        if matches!(self.view, View::Preview(_)) {
            cx.send(Command::CancelPreview);
        }
        self.view = View::Nothing;
        cx.navigate(route);
    }

    fn preview(&mut self, preview_intents: Vec<view_preview::Intent>, cx: &mut Context) {
        for intent in preview_intents {
            use view_preview::Intent;
            let View::Preview(preview) = &mut self.view else {
                return;
            };
            match intent {
                Intent::Back => {
                    let route = back_route(preview.record.kind);
                    self.close(route, cx);
                    return;
                }
                Intent::Retry => preview.retry(),
                Intent::Previous => preview.go_to(preview.page.saturating_sub(1)),
                Intent::Next => preview.go_to(preview.page + 1),
                Intent::ZoomIn => preview.zoom_in(),
                Intent::ZoomOut => preview.zoom_out(),
                Intent::Fit(available) => preview.fit_page(available),
                Intent::Language(language) => preview.set_language(language),
                Intent::Template(template) => preview.set_template(template),
            }
        }
    }

    fn archive(&mut self, intents: Vec<view_archive::Intent>, cx: &mut Context) {
        use view_archive::Intent;
        for intent in intents {
            let View::Archive(archive) = &mut self.view else {
                return;
            };
            match intent {
                Intent::Back => {
                    let route = back_route(archive.record.kind);
                    self.close(route, cx);
                    return;
                }
                Intent::Retry => archive.invalidate(),
                Intent::RetryAction => archive.retry_action(cx),
                Intent::Select(id) => archive.select(id),
                Intent::Open(action) => archive.open(action, cx),
                Intent::Export(what) => archive.save(what, cx),
                Intent::Regenerate => archive.regenerate(cx),
            }
        }
    }
}

impl Feature for Model {
    fn receive(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::Document(ask) => self.open(ask),
            _ => debug_assert!(false, "unexpected hand-off for documents"),
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        match &mut self.view {
            View::Nothing => {
                ui.label(texts.tr("documents.nothing"));
            }
            View::Preview(preview) => {
                if preview.choices.needs_load() {
                    let tag = preview.choices.begin(cx.tags, preview::CHOICES);
                    let request = worker::Request::Choices(preview.doc_type);
                    cx.send(Command::Documents(tag, request));
                }
                preview.send(cx);
                let intents = view_preview::show(ui, preview, texts);
                self.preview(intents, cx);
            }
            View::Archive(archive) => {
                archive.load(cx);
                let intents = view_archive::show(ui, archive, texts);
                self.archive(intents, cx);
            }
        }
    }

    fn invalidate(&mut self) {
        match &mut self.view {
            View::Preview(preview) => preview.invalidate(),
            View::Archive(archive) => archive.invalidate(),
            View::Nothing => {}
        }
    }
}
