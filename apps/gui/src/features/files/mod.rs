//! The files module: the files of the profile (V27, V106), associating them
//! with a record (V128), what changed outside the application (V127), removing
//! a reference (V129) and relocating the Business root (V76).
//!
//! Every call runs on the library thread. A reply counts only for the latest
//! request of its view, and what the owner typed stays when a request fails.

mod associate;
mod browse;
mod common;
#[cfg(test)]
mod files_tests;
#[cfg(test)]
pub mod grid_harness;
#[cfg(test)]
mod grid_tests;
mod reconcile;
mod relocate;
pub mod worker;
#[cfg(test)]
mod worker_tests;

use eframe::egui;
#[cfg(test)]
use wl_backend_api::RecordRef;
use wl_backend_api::{FolderSettingsView, RescanReport};

use crate::features::{Context, Feature, PageLayout};
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::form;
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::paged::Remote;
use crate::widgets::state::{self, PanelAction};
use crate::worker::{Command, RequestTag};
use common::warning;
use worker::{Reply, Request};

const ROOT: &str = "files_root";

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Files,
    Reconcile,
    Relocate,
}

#[derive(Default)]
pub struct Model {
    /// What the latest rescan found, or why it failed.
    pub rescan: Option<Result<RescanReport, Failure>>,
    /// The owner came from V35 to move the Business root (V76).
    pub relocation_asked: bool,
    page: Page,
    root: Remote<FolderSettingsView>,
    /// The last settings read, shown while they are read again.
    shown: Option<FolderSettingsView>,
    browse: browse::Browse,
    /// V128, which takes the page while it is open.
    form: Option<associate::Form>,
    reconcile: reconcile::Reconcile,
    relocate: relocate::Relocate,
}

impl Model {
    /// The Business root changed elsewhere: the root and the first page are read
    /// again. Drops what was read; keeps what was typed and every pending write.
    pub fn refresh_root(&mut self) {
        self.root.invalidate();
        self.browse.reload();
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let reload = match tag.view {
            ROOT => {
                let settings = result.and_then(|reply| match reply {
                    Reply::Settings(settings) => Ok(settings),
                    _ => Err(Failure::BackendUnavailable),
                });
                if self.root.accept(tag, settings) {
                    self.shown = self.root.value().cloned();
                }
                false
            }
            browse::LIST | browse::DETAIL | browse::CHANGE => {
                self.browse.apply(tag, result);
                false
            }
            associate::SEND | associate::ADOPT => {
                self.apply_form(tag, result);
                false
            }
            relocate::OPERATION | relocate::TEMPLATES => {
                let moved = self.relocate.apply(tag, result);
                if moved {
                    self.root.invalidate();
                }
                false
            }
            _ => self.reconcile.apply(tag, result, &mut self.rescan),
        };
        if reload {
            self.browse.reload();
        }
    }

    fn apply_form(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(form) = &mut self.form else {
            return;
        };
        match form.apply(tag, result) {
            Some(associate::Done::Added(count)) => {
                self.form = None;
                self.browse.added(count);
            }
            Some(associate::Done::Adopted) => {
                self.form = None;
                self.browse.reload();
            }
            None => {}
        }
    }

    /// The start-up rescan (OQ-19).
    pub fn rescanned(&mut self, result: Result<RescanReport, Failure>) {
        self.rescan = Some(result);
        self.reconcile.report_changed();
    }

    pub fn open_relocation(&mut self) {
        self.relocation_asked = true;
    }

    /// Opens the association of files with one record, for the views of a
    /// record to start from.
    #[cfg(test)]
    pub fn add_files_for(&mut self, record: RecordRef) {
        self.page = Page::Files;
        self.form = Some(associate::Form::new(record));
    }

    /// Whether the relocation that was previewed may be started.
    #[cfg(test)]
    pub fn relocation_can_start(&self) -> bool {
        self.relocate.can_start()
    }

    fn load(&mut self, cx: &mut Context) {
        if self.root.needs_load() {
            let tag = self.root.begin(cx.tags, ROOT);
            cx.send(Command::Files(tag, Request::Settings));
        }
    }

    /// C47 with its one action: there is nothing to list without a root.
    fn no_root(ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.vertical_centered(|ui| {
            ui.strong(texts.tr("files.no_root"));
            ui.label(texts.tr("files.no_root.explain"));
            if ui.button(texts.tr("files.no_root.action")).clicked() {
                cx.navigate(Route::Settings);
            }
        });
    }

    fn pages(&mut self, ui: &mut egui::Ui, cx: &mut Context, settings: &FolderSettingsView) {
        let texts = cx.texts;
        let Some(root) = &settings.root else {
            self.relocation_asked = false;
            Self::no_root(ui, cx);
            return;
        };
        form::read_only(ui, texts.tr("files.root.label"), &root.path_display);
        if !root.available {
            warning(ui, texts.tr("files.root.unavailable"));
        }
        if std::mem::take(&mut self.relocation_asked) {
            self.form = None;
            self.page = Page::Relocate;
        }
        if let Some(form) = &mut self.form {
            form.show(ui, cx);
            return;
        }
        self.tabs(ui, texts);
        ui.add_space(FIELD_GAP);
        match self.page {
            Page::Files => {
                if let Some(browse::Intent::AddFiles(record)) = self.browse.show(ui, cx) {
                    self.form = Some(associate::Form::new(record));
                }
            }
            Page::Reconcile => self.reconcile.show(ui, cx, &self.rescan),
            Page::Relocate => self.relocate.show(ui, cx, &root.path_display),
        }
    }

    fn tabs(&mut self, ui: &mut egui::Ui, texts: &'static crate::i18n::Catalog) {
        ui.horizontal(|ui| {
            let tabs = [
                (Page::Files, "files.tab.files"),
                (Page::Reconcile, "files.tab.reconcile"),
                (Page::Relocate, "files.tab.relocate"),
            ];
            for (page, name) in tabs {
                if ui
                    .selectable_label(self.page == page, texts.tr(name))
                    .clicked()
                {
                    self.page = page;
                }
            }
        });
    }
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        if let Some(failure) = self.root.failure() {
            if let Some(PanelAction::Retry) = state::error(ui, failure, texts) {
                self.root.invalidate();
            }
            return;
        }
        let Some(settings) = self.shown.clone() else {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
            return;
        };
        self.pages(ui, cx, &settings);
    }

    fn invalidate(&mut self) {
        self.rescan = None;
        self.root.invalidate();
        self.shown = None;
        self.browse.invalidate();
        self.reconcile.invalidate();
        self.relocate.invalidate();
        if let Some(form) = &mut self.form {
            form.invalidate();
        }
    }

    fn page_layout(&self) -> PageLayout {
        match self.form {
            Some(_) => PageLayout::OwnScroll,
            None => PageLayout::ShellScroll,
        }
    }

    fn is_dirty(&self) -> bool {
        self.form.as_ref().is_some_and(associate::Form::is_dirty)
    }

    fn is_saving(&self) -> bool {
        let form = self.form.as_ref().is_some_and(associate::Form::is_saving);
        form || self.browse.is_saving() || self.reconcile.is_saving() || self.relocate.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        if let Some(form) = &mut self.form {
            form.save(cx);
        }
    }

    fn discard(&mut self) {
        self.form = None;
    }

    fn close_editor(&mut self) {
        self.form = None;
    }
}
