//! V27 and V106: the files of the profile with who owns each and whether it can
//! be reached as two separate things, the detail of one, and the removal of a
//! reference (V129) or of a file, each after its own confirmation (C51).
// <!-- CANON GAP: V27 has a folder tree (220) and C35 related folders; no read
// lists the folders of the Business root, so the tree is the record filter: a
// row offers only that record's files. -->
// <!-- CANON GAP: C38 column sorting and filtering have no backend support;
// the backend fixes the order and the filters are the three storage and three
// availability choices of the query. -->
// <!-- CANON GAP: the Size, Type and Modified columns of V27 are not in the row
// the list returns; size, checksum and the time of the last version are in the
// detail, and the time is shown as RFC 3339 because no date format is given. -->

use eframe::egui;
use wl_backend_api::{
    BackendError, ColumnId, Cursor, DesktopOutcome, FileEntryId, FileEntryRow, FileEntryView,
    FileMode, FileQuery, FileState, Page, PageRequest, RecordRef, UserConfirmed,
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
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status;
use crate::worker::RequestTag;

pub const LIST: &str = "files_list";
pub const DETAIL: &str = "files_detail";
pub const CHANGE: &str = "files_change";

/// Id, catalogue context and width of each column; the widths add up to 750pt.
const COLUMNS: [(&str, &str, u16); 5] = [
    ("name", "files.col.name", 180),
    ("association", "files.col.association", 140),
    ("storage", "files.col.storage", 130),
    ("location", "files.col.location", 180),
    ("availability", "files.col.availability", 120),
];
const MIN_WIDTH: u16 = 104;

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

/// Selection, cursor and column layout of the list, by entry id.
struct Grid(GridCore<FileEntryId>);

impl Default for Grid {
    fn default() -> Self {
        let columns = COLUMNS.map(|(id, _, width)| ColumnDef {
            id: column_id(id),
            min_width: MIN_WIDTH,
            default_width: width,
        });
        let core = GridCore::new(columns.into(), SelectionMode::Single);
        Self(core.unwrap_or_else(|_| unreachable!("the files columns are a valid catalogue")))
    }
}

fn column_id(id: &str) -> ColumnId {
    ColumnId::new(id).unwrap_or_else(|| unreachable!("{id} is a valid column identifier"))
}

#[derive(Default)]
pub struct Browse {
    list: PagedList<FileEntryRow>,
    grid: Grid,
    /// A following page is on its way.
    paging: bool,
    filter: Filter,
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
    pub fn selected(&self) -> Option<FileEntryId> {
        self.grid.0.selection().ids().next().copied()
    }

    #[cfg(test)]
    pub fn cursor(&self) -> Option<FileEntryId> {
        self.grid.0.cursor().copied()
    }

    #[cfg(test)]
    pub fn filter_mode(&self) -> Option<FileMode> {
        self.filter.mode
    }

    pub fn is_saving(&self) -> bool {
        self.call.is_busy()
    }

    /// The files changed elsewhere in the module: read them again.
    pub fn reload(&mut self) {
        self.list.invalidate();
        self.paging = false;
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
                self.accept_page(tag, page);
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

    /// Ids that are no longer loaded leave the selection and the cursor.
    fn accept_page(&mut self, tag: RequestTag, page: Result<Page<FileEntryRow>, Failure>) {
        if !self.list.accept(tag, page) {
            return;
        }
        self.paging = false;
        // After a failure or a cursor mismatch there is no new page to compare.
        if self.list.failure().is_some() || self.list.needs_load() {
            return;
        }
        let before = self.selected();
        let ids: Vec<_> = self.list.rows().iter().map(|row| row.id).collect();
        self.grid.0.loaded(&ids, self.list.total());
        if self.selected() != before {
            self.detail.invalidate();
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
            self.grid.0.clear_selection();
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
        if let Some(id) = self.selected()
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
            self.grid.0.clear_selection();
            self.grid.0.set_cursor(None);
            self.reload();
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

    /// C47, V42, C48 and C74 stand in place of the grid; a following page
    /// that failed is told above the rows, which stay.
    fn rows(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        if let Some(panel) = self.list.panel() {
            self.panel(ui, panel, texts);
            return;
        }
        if let Some(failure) = self.list.failure()
            && state::error(ui, failure, texts).is_some()
        {
            self.more(cx);
        }
        self.grid(ui, cx);
    }

    fn panel(&mut self, ui: &mut egui::Ui, panel: Panel, texts: &'static Catalog) {
        if let Some(PanelAction::Retry) = state::show(ui, panel, None, texts) {
            self.list.invalidate();
        }
        if panel != Panel::NoMatches {
            return;
        }
        let clear = |ui: &mut egui::Ui| ui.button(texts.tr("invoices.filter.clear")).clicked();
        if ui.vertical_centered(clear).inner {
            self.set_filter(Filter::default());
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let columns = COLUMNS.map(|(id, title, _)| ColumnInfo {
            id: column_id(id),
            title: texts.tr(title).to_owned(),
            numeric: false,
        });
        let spec = CoreSpec {
            id_salt: "files-grid",
            columns: &columns,
            label: texts.tr("files.title"),
            has_more: self.list.has_more(),
            loading: self.paging,
            texts,
        };
        let rows = Rows {
            rows: self.list.rows(),
            texts,
        };
        let before = self.selected();
        let actions = core_view::show(ui, &mut self.grid.0, &rows, &spec);
        if self.selected() != before {
            self.detail.invalidate();
            self.failure = None;
            self.notice = None;
        }
        for action in actions {
            match action {
                // The core keeps the selection.
                CoreAction::Selected(_) => {}
                CoreAction::Open(id) => self.start(cx, Request::Open(id)),
                CoreAction::More => self.more(cx),
            }
        }
    }

    fn more(&mut self, cx: &mut Context) {
        if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
            self.paging = true;
            let query = self.query(Some(cursor));
            cx.send(crate::worker::Command::Files(tag, Request::List(query)));
        }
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
        if self.selected().is_none() {
            self.no_selection_actions(ui, texts);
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

    /// The single-record actions, off while nothing is selected.
    fn no_selection_actions(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        if self.list.rows().is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(false, egui::Button::new(texts.tr("files.action.open")));
            let label = texts.tr("files.action.remove_reference");
            button::add(ui, ActionRole::Destructive, false, label);
        });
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

/// The loaded entries as the grid reads them.
struct Rows<'a> {
    rows: &'a [FileEntryRow],
    texts: &'static Catalog,
}

impl GridRows<FileEntryId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> FileEntryId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (row, texts) = (&self.rows[index], self.texts);
        match column.as_str() {
            "name" => Cell::text(row.name.clone()),
            "association" => Cell::text(record_text(&row.record, texts)),
            "storage" => Cell::text(ownership_text(row.ownership, texts)),
            "location" => Cell::text(match &row.relative_path {
                Some(path) => path.as_str(),
                None => texts.tr("files.location.external"),
            }),
            _ => Cell::status(state_tone(row.state), state_text(row.state, texts)),
        }
    }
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
