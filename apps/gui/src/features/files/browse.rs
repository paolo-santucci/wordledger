//! V27 and V106: the files of the profile with who owns each and whether it can
//! be reached as two separate things, the detail of one, and the removal of a
//! reference (V129) or of a file, each after its own confirmation (C51).
// <!-- CANON GAP: V27 has a folder tree (220) and C35 related folders; no read
// lists the folders of the Business root, so the tree is the record filter: a
// row offers only that record's files. -->
// <!-- CANON GAP: C38 column sorting, filtering and resizing have no backend
// support; the backend fixes the order and the filters are the three storage
// and three availability choices of the query. -->
// <!-- CANON GAP: the Size, Type and Modified columns of V27 are not in the row
// the list returns; size, checksum and the time of the last version are in the
// detail, and the time is shown as RFC 3339 because no date format is given. -->

use eframe::egui;
use wl_backend_api::{
    BackendError, Cursor, DesktopOutcome, FileEntryId, FileEntryRow, FileEntryView, FileMode,
    FileQuery, FileState, PageRequest, RecordRef, UserConfirmed,
};

use super::common::{
    Call, backup_text, ownership_text, record_text, refusal, state_text, state_tone, warning,
};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status;
use crate::worker::RequestTag;

pub const LIST: &str = "files_list";
pub const DETAIL: &str = "files_detail";
pub const CHANGE: &str = "files_change";

/// What the owner asked the module to do beyond this view.
pub enum Intent {
    AddFiles(RecordRef),
}

#[derive(Default, Clone, PartialEq)]
struct Filter {
    mode: Option<FileMode>,
    state: Option<FileState>,
    record: Option<RecordRef>,
}

/// A deletion the owner has started.
#[derive(Clone)]
struct Removal {
    id: FileEntryId,
    revision: i64,
    managed: bool,
}

enum Question {
    RemoveReference(Removal),
    Trash(Removal),
    /// The trash cannot take the file: the second question.
    Permanent(Removal),
}

enum Notice {
    Added(usize),
    ReferenceRemoved,
    Trashed,
    DeletedPermanently,
    Unavailable,
}

#[derive(Default)]
pub struct Browse {
    list: PagedList<FileEntryRow>,
    filter: Filter,
    selected: Option<FileEntryId>,
    detail: Remote<Box<FileEntryView>>,
    call: Call,
    /// The confirmation on screen and whether it still has to take the focus.
    question: Option<(Question, bool)>,
    /// The deletion in flight, which the trash may refuse.
    deleting: Option<Removal>,
    notice: Option<Notice>,
    failure: Option<Failure>,
}

impl Browse {
    pub fn is_saving(&self) -> bool {
        self.call.is_busy()
    }

    /// The files changed elsewhere in the module: read them again.
    pub fn reload(&mut self) {
        self.list.invalidate();
        self.detail.invalidate();
    }

    pub fn invalidate(&mut self) {
        self.reload();
        if self.call.forget() {
            self.failure = Some(Failure::BackendUnavailable);
        }
        self.question = None;
        self.deleting = None;
    }

    pub fn added(&mut self, count: usize) {
        self.notice = Some(Notice::Added(count));
        self.reload();
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> bool {
        match tag.view {
            LIST => {
                let page = result.and_then(|reply| match reply {
                    Reply::List(page) => Ok(page),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.list.accept(tag, page);
                false
            }
            DETAIL => {
                let view = result.and_then(|reply| match reply {
                    Reply::Detail(view) => Ok(view),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.detail.accept(tag, view);
                false
            }
            _ => self.apply_change(tag, result),
        }
    }

    /// `true` when a file or a reference changed.
    fn apply_change(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> bool {
        if !self.call.answered(tag) {
            return false;
        }
        let deleting = self.deleting.take();
        let (notice, changed) = match result {
            Ok(Reply::ReferenceRemoved) => (Some(Notice::ReferenceRemoved), true),
            Ok(Reply::Deleted(report)) if report.trashed => (Some(Notice::Trashed), true),
            Ok(Reply::Deleted(_)) => (Some(Notice::DeletedPermanently), true),
            Ok(Reply::Detail(_)) => (None, true),
            Ok(Reply::Opened(DesktopOutcome::Done)) => (None, false),
            Ok(Reply::Opened(DesktopOutcome::Unavailable(_))) => (Some(Notice::Unavailable), false),
            Ok(_) => {
                self.failure = Some(Failure::BackendUnavailable);
                return false;
            }
            Err(Failure::Backend(BackendError::PermanentDeleteNotConfirmed))
                if deleting.is_some() =>
            {
                self.question = deleting.map(|removal| (Question::Permanent(removal), true));
                return false;
            }
            Err(failure) => {
                self.failure = Some(failure);
                return false;
            }
        };
        self.notice = notice;
        if changed {
            self.selected = None;
            self.reload();
        }
        changed
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) -> Option<Intent> {
        self.load(cx);
        let texts = cx.texts;
        let intent = self.toolbar(ui, texts);
        self.notices(ui, texts);
        self.rows(ui, cx);
        self.detail_pane(ui, cx);
        self.ask(ui.ctx(), cx);
        intent
    }

    fn load(&mut self, cx: &mut Context) {
        if self.list.needs_load() {
            let filtered = self.filter != Filter::default();
            let tag = self.list.refresh(cx.tags, LIST, filtered);
            let query = self.query(None);
            cx.send(crate::worker::Command::Files(tag, Request::List(query)));
        }
        if let Some(id) = self.selected
            && self.detail.needs_load()
        {
            let tag = self.detail.begin(cx.tags, DETAIL);
            cx.send(crate::worker::Command::Files(tag, Request::Detail(id)));
        }
    }

    fn query(&self, cursor: Option<Cursor>) -> FileQuery {
        FileQuery {
            record: self.filter.record.clone(),
            mode: self.filter.mode,
            state: self.filter.state,
            page: PageRequest {
                limit: None,
                cursor,
            },
        }
    }

    fn set_filter(&mut self, filter: Filter) {
        if filter != self.filter {
            self.filter = filter;
            self.selected = None;
            self.list.invalidate();
            self.detail.invalidate();
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Intent> {
        let mut filter = self.filter.clone();
        ui.horizontal_wrapped(|ui| {
            let storage = [
                (None, "files.filter.all"),
                (Some(FileMode::Managed), "files.filter.managed"),
                (Some(FileMode::Linked), "files.filter.linked"),
            ];
            for (mode, name) in storage {
                if ui
                    .selectable_label(filter.mode == mode, texts.tr(name))
                    .clicked()
                {
                    filter.mode = mode;
                }
            }
            ui.separator();
            let states = [
                (None, "files.filter.any_state"),
                (Some(FileState::Missing), "files.filter.missing"),
                (Some(FileState::Incident), "files.filter.incident"),
            ];
            for (state, name) in states {
                if ui
                    .selectable_label(filter.state == state, texts.tr(name))
                    .clicked()
                {
                    filter.state = state;
                }
            }
        });
        let mut intent = None;
        ui.horizontal_wrapped(|ui| {
            if let Some(record) = self.filter.record.clone() {
                let name = record_text(&record, texts);
                ui.label(texts.tr_args("files.filter.record", &[("record", &name)]));
                if ui.button(texts.tr("files.action.all_records")).clicked() {
                    filter.record = None;
                }
                let add = egui::Button::new(texts.tr("files.action.add"));
                if ui.add_enabled(!self.call.is_busy(), add).clicked() {
                    intent = Some(Intent::AddFiles(record));
                }
            } else {
                let add = egui::Button::new(texts.tr("files.action.add"));
                ui.add_enabled(false, add);
                ui.weak(texts.tr("files.add.needs_record"));
            }
        });
        self.set_filter(filter);
        ui.add_space(FIELD_GAP);
        intent
    }

    fn notices(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        match &self.notice {
            Some(Notice::Added(count)) => {
                let count = count.to_string();
                ui.label(texts.tr_args("files.notice.added", &[("n", &count)]));
            }
            Some(Notice::ReferenceRemoved) => {
                ui.label(texts.tr("files.notice.reference_removed"));
            }
            Some(Notice::Trashed) => {
                ui.label(texts.tr("files.notice.trashed"));
            }
            Some(Notice::DeletedPermanently) => {
                ui.label(texts.tr("files.notice.deleted"));
            }
            Some(Notice::Unavailable) => warning(ui, texts.tr("files.notice.open_unavailable")),
            None => {}
        }
        if let Some(failure) = self.failure {
            refusal(ui, failure, texts);
        }
    }

    fn rows(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        if let Some(panel) = self.list.panel() {
            if let Some(PanelAction::Retry) = state::show(ui, panel, None, texts) {
                self.list.invalidate();
            }
            return;
        }
        let rows = self.list.rows();
        let selected = rows.iter().position(|row| Some(row.id) == self.selected);
        let columns = [
            Column::text(texts.tr("files.col.name"), 200.0),
            Column::text(texts.tr("files.col.association"), 160.0),
            Column::text(texts.tr("files.col.storage"), 150.0),
            Column::text(texts.tr("files.col.location"), 260.0),
            Column::text(texts.tr("files.col.availability"), 130.0),
        ];
        let row = |index: usize| cells(&rows[index], texts);
        let event = grid::show(
            ui,
            "files-grid",
            &columns,
            rows.len(),
            selected,
            self.list.has_more(),
            row,
            texts,
        );
        match event {
            Some(GridEvent::Select(index)) => self.select(index),
            Some(GridEvent::Open(index)) => self.open(index, cx),
            Some(GridEvent::More) => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    let query = self.query(Some(cursor));
                    cx.send(crate::worker::Command::Files(tag, Request::List(query)));
                }
            }
            None => {}
        }
    }

    fn select(&mut self, index: usize) {
        let Some(row) = self.list.rows().get(index) else {
            return;
        };
        if self.selected != Some(row.id) {
            self.selected = Some(row.id);
            self.detail.invalidate();
            self.failure = None;
            self.notice = None;
        }
    }

    fn open(&mut self, index: usize, cx: &mut Context) {
        let Some(row) = self.list.rows().get(index) else {
            return;
        };
        let id = row.id;
        self.start(cx, Request::Open(id));
    }

    fn start(&mut self, cx: &mut Context, request: Request) {
        if self.call.is_busy() {
            return;
        }
        self.failure = None;
        self.notice = None;
        self.call.send(cx, CHANGE, request);
    }

    fn detail_pane(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        if self.selected.is_none() {
            return;
        }
        ui.separator();
        if let Some(failure) = self.detail.failure() {
            if let Some(PanelAction::Retry) = state::error(ui, failure, texts) {
                self.detail.invalidate();
            }
            return;
        }
        let Some(view) = self.detail.value().cloned() else {
            ui.spinner();
            return;
        };
        readouts(ui, &view, texts);
        self.actions(ui, &view, cx);
    }

    fn actions(&mut self, ui: &mut egui::Ui, view: &FileEntryView, cx: &mut Context) {
        let texts = cx.texts;
        let (row, idle) = (&view.row, !self.call.is_busy());
        let removal = Removal {
            id: row.id,
            revision: row.revision,
            managed: row.mode == FileMode::Managed,
        };
        if view.protected {
            warning(ui, texts.tr("files.detail.protected"));
        }
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(idle, egui::Button::new(texts.tr("files.action.open")))
                .clicked()
            {
                next = Some(Request::Open(row.id));
            }
            if self.filter.record.is_none()
                && ui.button(texts.tr("files.action.only_record")).clicked()
            {
                let filter = Filter {
                    record: Some(row.record.clone()),
                    ..self.filter.clone()
                };
                self.set_filter(filter);
            }
            if row.mode == FileMode::Linked {
                let mut include = view.include_content;
                let label = texts.tr("files.action.include_content");
                let toggle = egui::Checkbox::new(&mut include, label);
                if ui.add_enabled(idle, toggle).changed() {
                    next = Some(Request::SetInclusion {
                        id: row.id,
                        revision: row.revision,
                        include,
                    });
                }
            }
            if !view.protected {
                self.removal_buttons(ui, &removal, row.state, texts);
            }
        });
        if let Some(request) = next {
            self.start(cx, request);
        }
    }

    fn removal_buttons(
        &mut self,
        ui: &mut egui::Ui,
        removal: &Removal,
        state: FileState,
        texts: &'static Catalog,
    ) {
        let label = texts.tr("files.action.remove_reference");
        let remove = button::add(ui, ActionRole::Destructive, true, label).clicked();
        if remove {
            self.question = Some((Question::RemoveReference(removal.clone()), true));
        }
        if removal.managed && state != FileState::Removed {
            let label = texts.tr("files.action.delete");
            let delete = button::add(ui, ActionRole::Destructive, true, label).clicked();
            if delete {
                self.question = Some((Question::Trash(removal.clone()), true));
            }
        }
    }

    /// The confirmations (C51): V129 keeps the original, a deletion goes to the
    /// trash, and only a refused trash leads to the permanent one.
    fn ask(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let texts = cx.texts;
        let Some((question, focus)) = &mut self.question else {
            return;
        };
        let (removal, lines, title, accept, id) = match question {
            Question::RemoveReference(removal) => {
                let effect = if removal.managed {
                    "files.remove.effect_managed"
                } else {
                    "files.remove.effect_linked"
                };
                let lines = [
                    texts.tr(effect),
                    texts.tr("files.remove.delete_is_separate"),
                ];
                (
                    removal.clone(),
                    lines.to_vec(),
                    "files.remove.title",
                    "files.remove.accept",
                    "files-remove",
                )
            }
            Question::Trash(removal) => {
                let lines = vec![texts.tr("files.delete.effect")];
                (
                    removal.clone(),
                    lines,
                    "files.delete.title",
                    "files.delete.accept",
                    "files-delete",
                )
            }
            Question::Permanent(removal) => {
                let lines = vec![texts.tr("files.delete.permanent_effect")];
                let names = (
                    "files.delete.permanent_title",
                    "files.delete.permanent_accept",
                );
                (removal.clone(), lines, names.0, names.1, "files-permanent")
            }
        };
        let confirmation = Confirmation {
            id,
            title: texts.tr(title),
            consequences: &lines,
            accept: texts.tr(accept),
            role: ActionRole::Destructive,
        };
        let Some(accepted) = dialog::show(ctx, &confirmation, focus, texts) else {
            return;
        };
        let question = self.question.take().map(|(question, _)| question);
        if !accepted {
            return;
        }
        let request = match question {
            Some(Question::RemoveReference(_)) => Request::RemoveReference {
                id: removal.id,
                revision: removal.revision,
            },
            Some(Question::Trash(_)) => self.deletion(&removal, None),
            _ => self.deletion(&removal, Some(UserConfirmed::by_owner())),
        };
        self.start(cx, request);
    }

    fn deletion(&mut self, removal: &Removal, permanent: Option<UserConfirmed>) -> Request {
        self.deleting = Some(removal.clone());
        Request::Delete {
            id: removal.id,
            revision: removal.revision,
            confirmed: UserConfirmed::by_owner(),
            permanent,
        }
    }
}

/// The cells of one row; the first names it.
fn cells(row: &FileEntryRow, texts: &'static Catalog) -> Row {
    let location = match &row.relative_path {
        Some(path) => path.clone(),
        None => texts.tr("files.location.external").to_owned(),
    };
    Row::new([
        row.name.clone(),
        record_text(&row.record, texts),
        ownership_text(row.ownership, texts).to_owned(),
        location,
    ])
    .status(state_tone(row.state), state_text(row.state, texts))
}

/// The detail of one entry. Ownership and availability are two readouts, and the
/// backup coverage is what the ownership says and nothing inferred.
fn readouts(ui: &mut egui::Ui, view: &FileEntryView, texts: &'static Catalog) {
    let row = &view.row;
    ui.strong(&row.name);
    form::read_only(
        ui,
        texts.tr("files.col.association"),
        &record_text(&row.record, texts),
    );
    form::read_only(
        ui,
        texts.tr("files.col.storage"),
        ownership_text(row.ownership, texts),
    );
    form::read_only(
        ui,
        texts.tr("files.detail.backup"),
        backup_text(row.ownership, texts),
    );
    let place = row
        .relative_path
        .as_deref()
        .or(view.external_path_display.as_deref())
        .unwrap_or_else(|| texts.tr("files.location.external"));
    form::read_only(ui, texts.tr("files.col.location"), place);
    ui.weak(texts.tr("files.col.availability"));
    status::label(ui, state_tone(row.state), state_text(row.state, texts));
    ui.add_space(FIELD_GAP);
    if let Some(latest) = view.versions.last() {
        form::read_only(ui, texts.tr("files.detail.checksum"), &latest.sha256);
        let bytes = latest.byte_len.to_string();
        let size = texts.tr_args("files.detail.bytes", &[("n", &bytes)]);
        form::read_only(ui, texts.tr("files.detail.size"), &size);
        let captured = latest.captured_at.to_rfc3339();
        form::read_only(ui, texts.tr("files.detail.captured"), &captured);
    }
}
