//! What the settings module has loaded and is editing.

use wl_backend_api::{
    AppliesTo, ArchivedFilter, BackendError, FieldError, FieldId, FieldReason, Language,
    NewSpecialStatus, Page, RuleViolation, SpecialStatusId, SpecialStatusPatch, SpecialStatusView,
    StatusColour, WorkflowMode, WorkflowView,
};

use super::worker::{Reply, Request, Write};
use super::{base_currency, documents, folders, issuer, numbering, preferences};
use crate::features::Context;
use crate::features::catalog::editing::{EditIntent, Editing, Finished, Form, Target, refused};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::ColumnInfo;
use crate::widgets::paged::{PagedList, Remote};
use crate::worker::{Command, RequestTag};
use std::hash::Hash;
use wl_backend_api::ColumnId;

const WORKFLOW: &str = "settings_workflow";
const LIST: &str = "settings_statuses";
const CURRENT: &str = "settings_current";
const MODE_WRITE: &str = "settings_mode_write";
const WRITE: &str = "settings_status_write";

/// The closed set of colours, each with the message that names it.
pub const COLOURS: [(StatusColour, &str); 6] = [
    (StatusColour::Amber, "settings.colour.amber"),
    (StatusColour::Blue, "settings.colour.blue"),
    (StatusColour::Green, "settings.colour.green"),
    (StatusColour::Red, "settings.colour.red"),
    (StatusColour::Violet, "settings.colour.violet"),
    (StatusColour::Grey, "settings.colour.grey"),
];

pub const APPLIES_TO: [(AppliesTo, &str); 3] = [
    (AppliesTo::Jobs, "settings.applies.jobs"),
    (AppliesTo::Projects, "settings.applies.projects"),
    (AppliesTo::Both, "settings.applies.both"),
];

/// The message of `value` in one of the tables above.
pub fn context_of<T: PartialEq>(table: &[(T, &'static str)], value: Option<T>) -> &'static str {
    let found = table
        .iter()
        .find(|(listed, _)| Some(listed) == value.as_ref());
    found.map_or("settings.value.unrecognised", |(_, context)| context)
}

/// A column of a settings list: its id, the context of its title, its width and
/// whether it holds numbers.
pub(super) type Spec = (&'static str, &'static str, u16, bool);

/// Narrowest a column of a settings list is resized to.
const MIN_WIDTH: u16 = 64;

/// The grid state of a settings list; the widths of `columns` sum to at most
/// the 750pt that the minimum window shows.
pub(super) fn grid_core<I: Ord + Clone + Hash>(
    columns: &[Spec],
    mode: SelectionMode,
) -> GridCore<I> {
    let defs = columns.iter().map(|(id, _, width, _)| ColumnDef {
        id: column(id),
        min_width: MIN_WIDTH,
        default_width: *width,
    });
    GridCore::new(defs.collect(), mode).expect("the columns of a settings list fit")
}

pub(super) fn column_infos(columns: &[Spec], texts: &'static Catalog) -> Vec<ColumnInfo> {
    let infos = columns.iter().map(|(id, context, _, numeric)| ColumnInfo {
        id: column(id),
        title: texts.tr(context).to_owned(),
        numeric: *numeric,
    });
    infos.collect()
}

fn column(id: &str) -> ColumnId {
    ColumnId::new(id).expect("a valid column id")
}

/// The columns of the special statuses.
pub(super) const STATUS_COLUMNS: [Spec; 4] = [
    ("name", "field.special_status.name", 220, false),
    ("colour", "field.special_status.colour", 120, false),
    ("applies_to", "field.special_status.applies_to", 180, false),
    ("status", "catalog.column.status", 120, false),
];

/// The state of the grid of the special statuses, keyed by status.
pub struct StatusGrid(pub(super) GridCore<SpecialStatusId>);

impl Default for StatusGrid {
    fn default() -> Self {
        Self(grid_core(&STATUS_COLUMNS, SelectionMode::Single))
    }
}

/// The entries of one special status. An unrecognised stored code is no choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusForm {
    pub name: String,
    pub colour: Option<StatusColour>,
    pub applies_to: Option<AppliesTo>,
}

impl Default for StatusForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            colour: None,
            applies_to: Some(AppliesTo::Both),
        }
    }
}

impl From<&SpecialStatusView> for StatusForm {
    fn from(status: &SpecialStatusView) -> Self {
        Self {
            name: status.name.clone(),
            colour: status.colour.value,
            applies_to: status.applies_to.value,
        }
    }
}

impl Form for StatusForm {
    type Write = Write;

    fn write(&self, target: Option<Target>, _: Language) -> Result<Write, Vec<FieldError>> {
        match (self.name.trim().is_empty(), self.colour, self.applies_to) {
            (false, Some(colour), Some(applies_to)) => {
                Ok(write_of(self.name.clone(), colour, applies_to, target))
            }
            (blank, colour, applies_to) => Err([
                (blank, FieldId::SpecialStatusName),
                (colour.is_none(), FieldId::SpecialStatusColour),
                (applies_to.is_none(), FieldId::SpecialStatusAppliesTo),
            ]
            .into_iter()
            .filter(|(missing, _)| *missing)
            .map(|(_, field)| refused(field, FieldReason::Required))
            .collect()),
        }
    }

    /// Only archiving is confirmed, and it is asked for directly.
    fn confirms(_: &Write) -> bool {
        false
    }

    /// Choices are listed by the message that names them.
    fn entries(&self) -> Vec<(FieldId, String)> {
        vec![
            (FieldId::SpecialStatusName, self.name.clone()),
            (
                FieldId::SpecialStatusColour,
                context_of(&COLOURS, self.colour).to_owned(),
            ),
            (
                FieldId::SpecialStatusAppliesTo,
                context_of(&APPLIES_TO, self.applies_to).to_owned(),
            ),
        ]
    }

    fn take(&mut self, current: &Self, field: FieldId) {
        match field {
            FieldId::SpecialStatusName => self.name.clone_from(&current.name),
            FieldId::SpecialStatusColour => self.colour = current.colour,
            FieldId::SpecialStatusAppliesTo => self.applies_to = current.applies_to,
            _ => {}
        }
    }
}

fn write_of(
    name: String,
    colour: StatusColour,
    applies_to: AppliesTo,
    target: Option<Target>,
) -> Write {
    match target {
        Some(Target { id, revision }) => {
            let patch = SpecialStatusPatch {
                name: Some(name),
                colour: Some(colour),
                applies_to: Some(applies_to),
            };
            Write::Update(SpecialStatusId(id), revision, patch)
        }
        None => Write::Create(NewSpecialStatus {
            name,
            colour,
            applies_to,
        }),
    }
}

/// The V75 draft: nothing changes until it is applied.
pub struct ModeReview {
    pub selected: WorkflowMode,
    /// The committed mode as last read.
    current: WorkflowMode,
    pending: Option<RequestTag>,
    pub failure: Option<Failure>,
    /// Cancel takes the focus when the review opens.
    pub focus_cancel: bool,
}

impl ModeReview {
    pub fn is_dirty(&self) -> bool {
        self.selected != self.current
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn current(&self) -> WorkflowMode {
        self.current
    }
}

#[derive(Debug, Clone)]
pub enum Intent {
    ChangeMode,
    ApplyMode,
    CancelMode,
    Filter(ArchivedFilter),
    New,
    Edit(SpecialStatusId),
    Archive(SpecialStatusId),
    Retry,
    OpenPreferences,
    ClosePreferences,
    Editor(EditIntent),
}

#[derive(Default)]
pub struct Model {
    pub numbering: numbering::Model,
    pub base_currency: base_currency::Model,
    pub folders: folders::Model,
    pub issuer: issuer::Model,
    pub documents: documents::Model,
    pub preferences: preferences::Preferences,
    pub page: super::Page,
    /// The page just changed: its entry or its Back takes the focus once.
    pub focus_page: bool,
    pub workflow: Remote<WorkflowView>,
    pub review: Option<ModeReview>,
    pub filter: ArchivedFilter,
    pub list: PagedList<SpecialStatusView>,
    pub(super) core: StatusGrid,
    pub edit: Editing<StatusForm>,
    current: Remote<SpecialStatusView>,
    wanted: Option<SpecialStatusId>,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        // A reply of the wrong kind is a failure of the worker, never data.
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            WORKFLOW => {
                let result = result.and_then(|reply| match reply {
                    Reply::Workflow(view) => Ok(view),
                    _ => Err(wrong),
                });
                if self.workflow.accept(tag, result) {
                    self.follow_mode();
                }
            }
            LIST => {
                let result = result.and_then(|reply| match reply {
                    Reply::Statuses(rows) => Ok(Page {
                        rows,
                        next: None,
                        total: None,
                    }),
                    _ => Err(wrong),
                });
                let arrived = result.is_ok();
                if self.list.accept(tag, result) {
                    self.listed(arrived);
                }
            }
            MODE_WRITE => {
                let result = result.and_then(|reply| match reply {
                    Reply::ModeSet => Ok(()),
                    _ => Err(wrong),
                });
                self.apply_mode_write(tag, result);
            }
            WRITE => self.apply_write(tag, result.map(drop)),
            CURRENT => self.apply_current(tag, result),
            _ => {}
        }
    }

    /// The committed mode, if it is one this version knows.
    pub fn committed(&self) -> Option<WorkflowMode> {
        self.workflow.value()?.mode.value
    }

    /// The open review keeps its selection over a mode read again.
    fn follow_mode(&mut self) {
        let committed = self.committed();
        if let (Some(review), Some(mode)) = (&mut self.review, committed) {
            review.current = mode;
        }
    }

    /// Apply needs the counts of a committed mode that differs from the draft.
    pub fn can_apply(&self) -> bool {
        let Some(review) = &self.review else {
            return false;
        };
        let differs = self.committed().is_some_and(|mode| mode != review.selected);
        differs && !review.is_saving()
    }

    fn apply_mode_write(&mut self, tag: RequestTag, result: Result<(), Failure>) {
        let Some(review) = &mut self.review else {
            return;
        };
        if review.pending != Some(tag) {
            return;
        }
        review.pending = None;
        match result {
            Ok(()) => {
                self.review = None;
                self.workflow.invalidate();
                // The mode shares the revision of the business settings.
                self.base_currency.reload();
            }
            Err(failure) => {
                review.failure = Some(failure);
                if failure == Failure::Backend(BackendError::Conflict) {
                    self.workflow.invalidate();
                }
            }
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<(), Failure>) {
        match self.edit.finished(tag, result.map_err(beside_field)) {
            Finished::Stale => {}
            Finished::Done => self.reload_list(),
            Finished::Conflict(target) => {
                self.wanted = Some(SpecialStatusId(target.id));
                self.current.invalidate();
            }
            Finished::Failed => {
                if self.edit.open.is_none() {
                    self.reload_list();
                }
            }
        }
    }

    fn apply_current(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Current(status) => Ok(status),
            _ => Err(Failure::BackendUnavailable),
        });
        if !self.current.accept(tag, result) {
            return;
        }
        self.wanted = None;
        // Saving again meets the conflict again, which reads the record again.
        self.edit.failure = self.current.failure().or(self.edit.failure);
        if let Some(status) = self.current.value() {
            let target = target_of(status);
            self.edit.compare(target, status.into());
        }
    }

    /// The grid learns which statuses are loaded: a selection or a cursor on a
    /// status that is gone ends with it (FR-06).
    fn listed(&mut self, arrived: bool) {
        if arrived {
            let ids: Vec<SpecialStatusId> = self.list.rows().iter().map(|row| row.id).collect();
            self.core.0.loaded(&ids, None);
        } else {
            self.core.0.load_failed();
        }
    }

    /// The list is read again; its selection waits for the rows to arrive.
    fn reload_list(&mut self) {
        self.list.invalidate();
        self.core.0.load_pending();
    }

    /// The selected status, if it is loaded.
    pub(super) fn selected(&self) -> Option<&SpecialStatusView> {
        let id = self.core.0.selection().ids().next()?;
        self.list.rows().iter().find(|row| row.id == *id)
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate_all(&mut self) {
        if let Some(tag) = self.review.as_ref().and_then(|review| review.pending) {
            self.apply_mode_write(tag, Err(Failure::BackendUnavailable));
        }
        self.workflow.invalidate();
        self.reload_list();
        self.edit.invalidate();
        self.current.invalidate();
        self.numbering.invalidate();
        self.base_currency.invalidate();
        self.folders.invalidate();
        self.issuer.invalidate();
        self.documents.invalidate();
        self.preferences.invalidate();
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        if self.workflow.needs_load() {
            let tag = self.workflow.begin(cx.tags, WORKFLOW);
            cx.send(Command::Settings(tag, Request::Workflow));
        }
        if self.list.needs_load() {
            let filtered = self.filter != ArchivedFilter::Active;
            let tag = self.list.refresh(cx.tags, LIST, filtered);
            cx.send(Command::Settings(tag, Request::Statuses(self.filter)));
        }
        if let Some(id) = self.wanted
            && self.current.needs_load()
        {
            let tag = self.current.begin(cx.tags, CURRENT);
            cx.send(Command::Settings(tag, Request::Current(id)));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::ChangeMode => self.open_review(),
            Intent::ApplyMode => self.send_mode(cx),
            Intent::CancelMode => cx.leave_editor(),
            Intent::Filter(filter) => {
                self.filter = filter;
                self.reload_list();
            }
            Intent::New => self.edit.start(None, StatusForm::default()),
            Intent::Edit(id) => {
                if let Some(status) = self.active(id) {
                    let (target, form) = (target_of(status), status.into());
                    self.edit.start(Some(target), form);
                }
            }
            Intent::Archive(id) => {
                if let Some(status) = self.active(id) {
                    let write = Write::Archive(status.id, status.revision);
                    self.edit.ask(write);
                }
            }
            Intent::Retry => {
                self.workflow.invalidate();
                self.reload_list();
            }
            Intent::OpenPreferences => self.turn_to(super::Page::Preferences),
            Intent::ClosePreferences => self.turn_to(super::Page::Overview),
            Intent::Editor(intent) => {
                if let Some((tag, write)) = self.edit.act(intent, cx, WRITE) {
                    cx.send(Command::Settings(tag, Request::Write(write)));
                }
            }
        }
    }

    fn turn_to(&mut self, page: super::Page) {
        self.page = page;
        self.focus_page = true;
    }

    /// An archived status is read only.
    fn active(&self, id: SpecialStatusId) -> Option<&SpecialStatusView> {
        let status = self.list.rows().iter().find(|row| row.id == id)?;
        status.archived_at.is_none().then_some(status)
    }

    fn open_review(&mut self) {
        if let Some(current) = self.committed() {
            self.review = Some(ModeReview {
                selected: current,
                current,
                pending: None,
                failure: None,
                focus_cancel: true,
            });
        }
    }

    fn send_mode(&mut self, cx: &mut Context) {
        if !self.can_apply() {
            return;
        }
        let (Some(review), Some(view)) = (&mut self.review, self.workflow.value()) else {
            return;
        };
        let tag = cx.tags.next(MODE_WRITE);
        review.pending = Some(tag);
        review.failure = None;
        let request = Request::SetMode {
            mode: review.selected,
            revision: view.revision,
        };
        cx.send(Command::Settings(tag, request));
    }
}

fn target_of(status: &SpecialStatusView) -> Target {
    Target {
        id: status.id.0,
        revision: status.revision,
    }
}

/// A name already in use is shown beside the name (V137, EC-33).
fn beside_field(failure: Failure) -> Failure {
    match failure {
        Failure::Backend(BackendError::Rule(RuleViolation::DuplicateName)) => Failure::from(
            BackendError::Validation(refused(FieldId::SpecialStatusName, FieldReason::Duplicate)),
        ),
        other => other,
    }
}
