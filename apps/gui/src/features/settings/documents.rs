//! The Documents group of V32: the PDF/A validator. Nothing is downloaded; the
//! owner names a veraPDF program, and without one a document cannot be issued
//! as verified PDF/A.

// UI-CANON-0.7 amendment AM-02 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the validator setting is a C55 group of V32 with a typed path.

use eframe::egui;
use wl_backend_api::{
    DocumentSettingsAdmin, UnavailableValidator, UserChosenPath, ValidatorState, ValidatorStatus,
};

use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::paged::Remote;
use crate::widgets::state;
use crate::worker::{Command, RequestTag};

const READ: &str = "validator_read";
const WRITE: &str = "validator_write";

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Status,
    /// `None` removes the validator.
    Set(Option<UserChosenPath>),
}

/// What the backend answered.
pub enum Reply {
    Status(ValidatorStatus),
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Set(ValidatorStatus),
}

pub fn handle(backend: &impl DocumentSettingsAdmin, request: Request) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Status => Reply::Status(backend.validator_status()?),
        Request::Set(executable) => Reply::Set(backend.validator_set(executable)?),
    })
}

#[derive(Default)]
struct Entry {
    path: String,
    focus: bool,
}

enum Intent {
    Change,
    Remove,
    Retry,
}

#[derive(Default)]
pub struct Model {
    status: Remote<ValidatorStatus>,
    entry: Option<Entry>,
    pending: Option<RequestTag>,
    failure: Option<Failure>,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            READ => {
                let result = result.and_then(|reply| match reply {
                    Reply::Status(status) => Ok(status),
                    Reply::Set(_) => Err(wrong),
                });
                self.status.accept(tag, result);
            }
            WRITE if self.pending == Some(tag) => {
                self.pending = None;
                match result {
                    Ok(Reply::Set(_)) => {
                        self.entry = None;
                        self.status.invalidate();
                    }
                    Ok(Reply::Status(_)) => self.failure = Some(wrong),
                    Err(failure) => self.failure = Some(failure),
                }
            }
            _ => {}
        }
    }

    pub fn invalidate(&mut self) {
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
        self.status.invalidate();
    }

    pub fn is_dirty(&self) -> bool {
        self.entry
            .as_ref()
            .is_some_and(|entry| !entry.path.is_empty())
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn close(&mut self) {
        self.entry = None;
        self.failure = None;
    }

    pub fn save(&mut self, cx: &mut Context) {
        let typed = self.entry.as_ref().filter(|entry| !entry.path.is_empty());
        if let Some(entry) = typed {
            let path = UserChosenPath::new(entry.path.clone().into());
            self.send(Some(path), cx);
        }
    }

    fn send(&mut self, executable: Option<UserChosenPath>, cx: &mut Context) {
        if self.pending.is_some() {
            return;
        }
        let tag = cx.tags.next(WRITE);
        self.pending = Some(tag);
        self.failure = None;
        cx.send(Command::DocumentSettings(tag, Request::Set(executable)));
    }

    /// The group of the settings page.
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        if self.status.needs_load() {
            let tag = self.status.begin(cx.tags, READ);
            cx.send(Command::DocumentSettings(tag, Request::Status));
        }
        let texts = cx.texts;
        ui.strong(texts.tr("settings.validator.title"));
        ui.label(texts.tr("settings.validator.explanation"));
        let intent = self.group(ui, texts);
        if let Some(failure) = self.failure {
            failed(ui, failure, texts);
        }
        match intent {
            Some(Intent::Change) => {
                self.entry = Some(Entry {
                    focus: true,
                    ..Entry::default()
                });
            }
            Some(Intent::Remove) => self.send(None, cx),
            Some(Intent::Retry) => self.status.invalidate(),
            None => return,
        }
        ui.ctx().request_repaint();
    }

    fn group(&self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Intent> {
        if let Some(failure) = self.status.failure() {
            return state::error(ui, failure, texts).map(|_| Intent::Retry);
        }
        let Some(status) = self.status.value() else {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
            return None;
        };
        let label = texts.tr("settings.validator.state");
        form::read_only(ui, label, texts.tr(state_name(status.state)));
        if let Some(path) = &status.executable_display {
            form::read_only(ui, texts.tr("settings.validator.path"), path);
        }
        if let Some(version) = &status.version {
            form::read_only(ui, texts.tr("settings.validator.version"), version);
        }
        ui.horizontal(|ui| {
            let change = ui.button(texts.tr("settings.validator.change")).clicked();
            let remove = status.executable_display.is_some() && {
                let label = texts.tr("settings.validator.remove");
                let idle = self.pending.is_none();
                button::add(ui, ActionRole::Destructive, idle, label).clicked()
            };
            (change.then_some(Intent::Change)).or(remove.then_some(Intent::Remove))
        })
        .inner
    }

    pub fn is_editing(&self) -> bool {
        self.entry.is_some()
    }

    /// The typed path, which takes the page: the field and the failure scroll
    /// above the fixed bar (`PageLayout::OwnScroll`).
    pub fn show_editor(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let (texts, saving, dirty) = (cx.texts, self.is_saving(), self.is_dirty());
        let failure = self.failure;
        let Some(entry) = &mut self.entry else {
            return;
        };
        let body = |ui: &mut egui::Ui| {
            ui.strong(texts.tr("settings.validator.title"));
            ui.label(texts.tr("settings.validator.explanation"));
            if let Some(failure) = failure {
                failed(ui, failure, texts);
            }
            let field = Field {
                label: texts.tr("settings.validator.path"),
                required: false,
                error: None,
                focus: std::mem::take(&mut entry.focus),
            };
            form::text(ui, field, &mut entry.path, texts);
        };
        let bar = |ui: &mut egui::Ui| form::commit_bar(ui, dirty, saving, texts);
        let id = egui::Id::new("settings-documents-editor");
        match form::editor(ui, id, body, bar).1 {
            Some(Commit::Save) => self.save(cx),
            Some(Commit::Cancel) => self.close(),
            None => return,
        }
        ui.ctx().request_repaint();
    }
}

fn failed(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
}

fn state_name(state: ValidatorState) -> &'static str {
    use UnavailableValidator as U;
    match state {
        ValidatorState::Ready => "settings.validator.ready",
        ValidatorState::Unavailable(U::NotConfigured) => "settings.validator.not_configured",
        ValidatorState::Unavailable(U::NotRunnable) => "settings.validator.not_runnable",
        ValidatorState::Unavailable(U::VersionUnreadable) => {
            "settings.validator.version_unreadable"
        }
    }
}
