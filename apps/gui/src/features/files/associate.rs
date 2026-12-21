//! V128: associating files and folders with a record. Copy is the default; move
//! and link are chosen, a name that exists is never overwritten without a
//! choice, and what is typed stays after a refusal.
// <!-- CANON GAP: C34 has a Browse button and V128 starts from a dropped file,
// but no chooser or drop target reaches the GUI, so the sources are typed paths,
// one per line, as in V35. -->
// <!-- CANON GAP: V128 shows a collision check before the action; the backend
// answers a conflict only when the association is attempted, and applies
// nothing then, so the check is the attempt itself. -->

use std::path::PathBuf;

use eframe::egui;
use wl_backend_api::{
    Associate, AssociateMode, AssociateResult, ConflictResolution, FileConflictView, RecordRef,
    UserChosenPath,
};

use super::common::{Call, record_text, refusal};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::worker::RequestTag;

pub const SEND: &str = "files_associate";
pub const ADOPT: &str = "files_adopt";

/// What an answer changed.
pub enum Done {
    /// The files are associated, or nothing was left to add.
    Added(usize),
    /// The folder is adopted.
    Adopted,
}

/// The confirmation on screen.
enum Asking {
    /// Moving takes the originals out of their place.
    Move,
    /// Replacing sends what is there to the trash.
    Replace,
}

/// What the commit bar was asked for.
enum Pressed {
    Submit,
    Cancel,
}

/// What the commit bar shows.
#[derive(Clone, Copy)]
struct Bar {
    saving: bool,
    dirty: bool,
    usable: bool,
}

impl Bar {
    /// The state on the left; the action then Cancel on the right, Cancel
    /// rightmost (AM-13). Laid out left to right so that Tab follows the
    /// reading order, and pushed right by the width the pair took before.
    fn show(self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Pressed> {
        ui.separator();
        ui.horizontal(|ui| {
            if self.saving {
                ui.spinner();
                ui.label(texts.tr("shell.commit.saving"));
            } else if self.dirty {
                ui.label(texts.tr("shell.commit.dirty"));
            }
            let width_id = ui.id().with("associate-actions");
            let last = ui.data(|data| data.get_temp::<f32>(width_id));
            ui.add_space((ui.available_width() - last.unwrap_or(0.0)).max(0.0));
            let actions = ui.horizontal(|ui| {
                let submit = egui::Button::new(texts.tr("files.add.submit"));
                let submit = ui.add_enabled(self.usable, submit).clicked();
                let cancel = ui.button(texts.tr("shell.commit.cancel")).clicked();
                let cancel = cancel.then_some(Pressed::Cancel);
                submit.then_some(Pressed::Submit).or(cancel)
            });
            let width = actions.response.rect.width();
            if last.is_none_or(|last| (width - last).abs() > 0.5) {
                ui.data_mut(|data| data.insert_temp(width_id, width));
                ui.ctx().request_repaint();
            }
            actions.inner
        })
        .inner
    }
}

pub struct Form {
    record: RecordRef,
    sources: String,
    mode: AssociateMode,
    include_content: bool,
    subfolder: String,
    folder: String,
    call: Call,
    adopting: bool,
    conflicts: Option<Vec<FileConflictView>>,
    asking: Option<(Asking, bool)>,
    failure: Option<Failure>,
    focus: bool,
}

impl Form {
    pub fn new(record: RecordRef) -> Self {
        Self {
            record,
            sources: String::new(),
            mode: AssociateMode::Copy,
            include_content: false,
            subfolder: String::new(),
            folder: String::new(),
            call: Call::default(),
            adopting: false,
            conflicts: None,
            asking: None,
            failure: None,
            focus: true,
        }
    }

    /// Something is typed that closing would lose.
    pub fn is_dirty(&self) -> bool {
        !self.sources.trim().is_empty() || !self.folder.trim().is_empty()
    }

    pub fn is_saving(&self) -> bool {
        self.call.is_busy()
    }

    /// A new epoch: what was typed stays, an answer on its way is lost.
    pub fn invalidate(&mut self) {
        if self.call.forget() {
            self.failure = Some(Failure::BackendUnavailable);
        }
        self.asking = None;
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> Option<Done> {
        if !self.call.answered(tag) {
            return None;
        }
        self.adopting = false;
        match result {
            Ok(Reply::Associated(AssociateResult { applied, conflicts })) => {
                if conflicts.is_empty() {
                    return Some(Done::Added(applied.len()));
                }
                self.conflicts = Some(conflicts);
                None
            }
            Ok(Reply::Adopted(_)) => Some(Done::Adopted),
            Ok(_) => {
                self.failure = Some(Failure::BackendUnavailable);
                None
            }
            Err(failure) => {
                self.failure = Some(failure);
                None
            }
        }
    }

    /// The Save of the guard: only what needs no confirmation of its own.
    pub fn save(&mut self, cx: &mut Context) {
        if self.mode != AssociateMode::Move {
            self.submit(None, cx);
        }
    }

    fn lines(&self) -> Vec<UserChosenPath> {
        let paths = self
            .sources
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        paths
            .map(|line| UserChosenPath::new(PathBuf::from(line)))
            .collect()
    }

    fn request(&self, on_conflict: Option<ConflictResolution>) -> Associate {
        let subfolder = self.subfolder.trim();
        Associate {
            record: self.record.clone(),
            sources: self.lines(),
            mode: self.mode,
            include_content: self.mode == AssociateMode::Link && self.include_content,
            subfolder: (!subfolder.is_empty()).then(|| subfolder.to_owned()),
            on_conflict,
        }
    }

    fn submit(&mut self, on_conflict: Option<ConflictResolution>, cx: &mut Context) {
        if self.call.is_busy() || self.lines().is_empty() {
            return;
        }
        self.failure = None;
        self.conflicts = None;
        let request = Request::Associate(self.request(on_conflict));
        self.call.send(cx, SEND, request);
    }

    fn adopt(&mut self, cx: &mut Context) {
        let folder = self.folder.trim();
        if self.call.is_busy() || folder.is_empty() {
            return;
        }
        self.failure = None;
        self.adopting = true;
        let folder = UserChosenPath::new(PathBuf::from(folder));
        let record = self.record.clone();
        self.call.send(cx, ADOPT, Request::Adopt { record, folder });
    }

    /// C31 editor frame: the fields scroll above the bar, which holds the
    /// action and Cancel. The failure and the conflicts are part of the body.
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let busy = self.call.is_busy();
        let state = Bar {
            saving: busy && !self.adopting,
            dirty: self.is_dirty(),
            usable: !busy && !self.lines().is_empty(),
        };
        let id = egui::Id::new("files-associate-editor");
        let (_, pressed) = form::editor(ui, id, |ui| self.body(ui, cx), |ui| state.show(ui, texts));
        match pressed {
            Some(Pressed::Submit) if self.mode == AssociateMode::Move => {
                self.asking = Some((Asking::Move, true));
            }
            Some(Pressed::Submit) => self.submit(None, cx),
            Some(Pressed::Cancel) => cx.leave_editor(),
            None => {}
        }
        self.ask(ui.ctx(), cx);
    }

    fn body(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.strong(texts.tr("files.add.title"));
        ui.add_space(FIELD_GAP);
        form::read_only(
            ui,
            texts.tr("files.add.record"),
            &record_text(&self.record, texts),
        );
        self.inputs(ui, texts);
        self.effects(ui, texts);
        if let Some(failure) = self.failure {
            refusal(ui, failure, texts);
        }
        self.conflict_panel(ui, cx);
        self.adoption(ui, cx);
    }

    fn inputs(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        let sources = Field {
            label: texts.tr("files.add.sources"),
            required: true,
            error: None,
            focus: std::mem::take(&mut self.focus),
        };
        form::multiline(ui, sources, &mut self.sources, texts);
        let modes = [
            (AssociateMode::Copy, "files.add.mode.copy"),
            (AssociateMode::Move, "files.add.mode.move"),
            (AssociateMode::Link, "files.add.mode.link"),
        ];
        for (mode, name) in modes {
            ui.radio_value(&mut self.mode, mode, texts.tr(name));
        }
        let link = self.mode == AssociateMode::Link;
        let content = egui::Checkbox::new(
            &mut self.include_content,
            texts.tr("files.add.include_content"),
        );
        ui.add_enabled(link, content);
        ui.add_space(FIELD_GAP);
        let subfolder = Field {
            label: texts.tr("files.add.subfolder"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, subfolder, &mut self.subfolder, texts);
    }

    /// V128 states the consequence of each choice before the owner acts.
    fn effects(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        let effect = match self.mode {
            AssociateMode::Copy => "files.add.effect.copy",
            AssociateMode::Move => "files.add.effect.move",
            AssociateMode::Link => "files.add.effect.link",
        };
        ui.label(texts.tr(effect));
        ui.label(texts.tr("files.add.effect.backup"));
        ui.add_space(FIELD_GAP);
    }

    /// Nothing was added: the owner picks one resolution for the names that
    /// exist, or leaves everything as it is.
    fn conflict_panel(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let Some(conflicts) = &self.conflicts else {
            return;
        };
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, format!("⚠ {}", texts.tr("files.conflict.title")));
        for conflict in conflicts {
            let line = texts.tr_args(
                "files.conflict.line",
                &[
                    ("name", &conflict.source_name),
                    ("target", &conflict.target),
                ],
            );
            ui.label(line);
        }
        let idle = !self.call.is_busy();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            let keep = ui.add_enabled(
                idle,
                egui::Button::new(texts.tr("files.conflict.keep_both")),
            );
            let skip = ui.add_enabled(idle, egui::Button::new(texts.tr("files.conflict.skip")));
            let replace = button::add(
                ui,
                ActionRole::Destructive,
                idle,
                texts.tr("files.conflict.replace"),
            );
            if keep.clicked() {
                chosen = Some(Some(ConflictResolution::KeepBoth));
            } else if skip.clicked() {
                chosen = Some(Some(ConflictResolution::Skip));
            } else if replace.clicked() {
                chosen = Some(None);
            }
        });
        if ui.button(texts.tr("files.conflict.cancel")).clicked() {
            self.conflicts = None;
        }
        match chosen {
            Some(Some(resolution)) => self.submit(Some(resolution), cx),
            Some(None) => self.asking = Some((Asking::Replace, true)),
            None => {}
        }
        ui.add_space(FIELD_GAP);
    }

    /// Adopting leaves the folder where it is and moves nothing.
    fn adoption(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.add_space(SECTION_GAP);
        ui.strong(texts.tr("files.adopt.title"));
        ui.label(texts.tr("files.adopt.effect"));
        let folder = Field {
            label: texts.tr("files.adopt.folder"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, folder, &mut self.folder, texts);
        let usable = !self.call.is_busy() && !self.folder.trim().is_empty();
        let adopt = egui::Button::new(texts.tr("files.adopt.submit"));
        if ui.add_enabled(usable, adopt).clicked() {
            self.adopt(cx);
        }
    }

    fn ask(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let texts = cx.texts;
        let Some((asking, focus)) = &mut self.asking else {
            return;
        };
        let (title, effect, accept, id) = match asking {
            Asking::Move => (
                "files.add.move_title",
                "files.add.effect.move",
                "files.add.move_accept",
                "files-move",
            ),
            Asking::Replace => (
                "files.replace.title",
                "files.replace.effect",
                "files.replace.accept",
                "files-replace",
            ),
        };
        let lines = [texts.tr(effect)];
        // Replacing sends the existing file to the trash; moving only
        // relocates the owner's own sources.
        let role = match asking {
            Asking::Replace => ActionRole::Destructive,
            Asking::Move => ActionRole::Primary,
        };
        let confirmation = Confirmation {
            id,
            title: texts.tr(title),
            consequences: &lines,
            accept: texts.tr(accept),
            role,
        };
        let Some(accepted) = dialog::show(ctx, &confirmation, focus, texts) else {
            return;
        };
        let asked = self.asking.take().map(|(asking, _)| asking);
        if !accepted {
            return;
        }
        match asked {
            Some(Asking::Replace) => {
                self.submit(Some(ConflictResolution::ReplaceMovingExistingToTrash), cx);
            }
            _ => self.submit(None, cx),
        }
    }
}
