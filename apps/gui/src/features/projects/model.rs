//! What the projects module has loaded and is editing, and what each intent of
//! the views does. Nothing here draws or calls the backend.

use wl_backend_api::{
    AppliesTo, BackendError, ClientId, FieldError, FieldId, FieldReason, JobRow, Language,
    PageRequest, ProjectId, ProjectQuery, ProjectView, SpecialStatusId, SpecialStatusView,
    WorkStatus,
};
use wl_backend_api::{ColumnId, JobId};

use super::form::{FIELDS, Form};
use super::worker::{ProjectLine, ProjectRecord, Reply, Request};
use crate::features::Context;
use crate::forms::draft::Draft;
use crate::forms::input::Input;
use crate::messages::Failure;
use crate::widgets::conflict::Resolution;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

const LIST: &str = "projects-list";
const RECORD: &str = "projects-record";
const JOBS: &str = "projects-jobs";
const STATUSES: &str = "projects-statuses";
const CHOICES: &str = "projects-choices";
const SAVE: &str = "projects-save";
const CURRENT: &str = "projects-current";
const COMPLETE: &str = "projects-complete";
const ACTION: &str = "projects-action";

/// Id, minimum and default width; the defaults stay within the grid's limit.
type Widths = (&'static str, u16, u16);

const LIST_COLUMNS: [Widths; 5] = [
    ("code", 80, 100),
    ("name", 140, 220),
    ("client", 120, 180),
    ("deadline", 100, 120),
    ("status", 100, 120),
];
const JOB_COLUMNS: [Widths; 4] = [
    ("code", 80, 120),
    ("name", 160, 300),
    ("deadline", 100, 140),
    ("status", 100, 130),
];

pub fn column_id(name: &str) -> ColumnId {
    ColumnId::new(name).expect("a column id of this module")
}

/// The grid state of one list: one record selected at a time.
pub struct ListGrid<I> {
    pub core: GridCore<I>,
    /// A following page is on its way.
    pub loading_more: bool,
}

impl<I: Ord + Clone> ListGrid<I> {
    fn new(columns: &[Widths]) -> Self {
        let columns = columns
            .iter()
            .map(|&(name, min_width, default_width)| ColumnDef {
                id: column_id(name),
                min_width,
                default_width,
            })
            .collect();
        Self {
            core: GridCore::new(columns, SelectionMode::Single).expect("a fixed catalogue"),
            loading_more: false,
        }
    }

    fn select(&mut self, id: I) {
        // A list of one record at a time refuses nothing.
        let _ = self.core.select(id.clone());
        self.core.set_cursor(Some(id));
    }

    /// Follows a reply the list accepted. After a cursor mismatch there is
    /// neither a page nor a failure, and the selection waits for page 1.
    fn follow<T>(&mut self, list: &PagedList<T>, arrived: bool, id: fn(&T) -> I) {
        self.loading_more = false;
        if arrived {
            let ids: Vec<I> = list.rows().iter().map(id).collect();
            self.core.loaded(&ids, list.total());
        } else if list.failure().is_some() {
            self.core.load_failed();
        }
    }

    fn pending(&mut self, more: bool) {
        self.loading_more = more;
        self.core.load_pending();
    }
}

impl Default for ListGrid<ProjectId> {
    fn default() -> Self {
        Self::new(&LIST_COLUMNS)
    }
}

impl Default for ListGrid<JobId> {
    fn default() -> Self {
        Self::new(&JOB_COLUMNS)
    }
}

/// The lifecycle actions a project offers in its status (FR-24).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Actions {
    pub edit: bool,
    pub complete: bool,
    pub reopen: bool,
    pub cancel: bool,
}

impl Actions {
    /// A status this version does not know leaves the record read-only.
    pub fn of(view: &ProjectView) -> Self {
        let status = view.status.value.filter(|_| !view.status.needs_review);
        match status {
            Some(WorkStatus::Open) => Self {
                edit: true,
                complete: true,
                reopen: false,
                cancel: true,
            },
            Some(WorkStatus::Completed) => Self {
                edit: true,
                reopen: true,
                ..Self::default()
            },
            Some(WorkStatus::Cancelled) | None => Self::default(),
        }
    }
}

/// The open project and its jobs.
pub struct Record {
    pub id: ProjectId,
    pub project: Remote<ProjectRecord>,
    pub jobs: PagedList<JobRow>,
    /// The highlighted job stays highlighted while a refresh still has it.
    pub grid: ListGrid<JobId>,
}

impl Record {
    fn new(id: ProjectId) -> Self {
        Self {
            id,
            project: Remote::default(),
            jobs: PagedList::default(),
            grid: ListGrid::default(),
        }
    }

    fn invalidate(&mut self) {
        self.project.invalidate();
        self.jobs.invalidate();
        self.grid.loading_more = false;
    }
}

/// The record a form writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    New,
    Project { id: ProjectId, revision: i64 },
}

/// The record changed elsewhere while it was edited (C53).
#[derive(Default)]
pub struct Conflict {
    pending: Option<RequestTag>,
    /// The record as stored now, and its revision.
    pub current: Option<(Form, i64)>,
    /// The language the current record is written out in.
    language: Option<Language>,
    pub failure: Option<Failure>,
}

pub struct Editor {
    pub target: Target,
    /// What the draft started from.
    pub saved: Form,
    pub draft: Draft<Form>,
    pending: Option<RequestTag>,
    pub conflict: Option<Conflict>,
    /// The field to focus, once.
    pub focus: Option<FieldId>,
    pub client_name: Option<String>,
}

impl Editor {
    fn new(target: Target, saved: Form) -> Self {
        Self {
            target,
            draft: Draft::new(saved.clone()),
            saved,
            pending: None,
            conflict: None,
            focus: Some(FieldId::ProjectName),
            client_name: None,
        }
    }

    /// The fields whose entry would replace a different stored value.
    pub fn differing(&self) -> Vec<FieldId> {
        let Some((current, _)) = self.conflict.as_ref().and_then(|c| c.current.as_ref()) else {
            return Vec::new();
        };
        let merged = self.merged(current);
        let fields = FIELDS.into_iter();
        fields
            .filter(|&field| !merged.same(current, field))
            .collect()
    }

    /// The current record with what the owner changed. A field left alone takes
    /// the current value, so that keeping the draft overwrites nothing else.
    fn merged(&self, current: &Form) -> Form {
        let mut merged = current.clone();
        for field in FIELDS {
            if !self.draft.value().same(&self.saved, field) {
                merged.copy(self.draft.value(), field);
            }
        }
        merged
    }

    fn resolve(&mut self, resolution: Resolution) {
        let Some((current, current_revision)) =
            self.conflict.as_ref().and_then(|c| c.current.clone())
        else {
            return;
        };
        match resolution {
            Resolution::TakeCurrent(index) => {
                if let Some(&field) = self.differing().get(index) {
                    self.draft.value_mut().copy(&current, field);
                }
                return;
            }
            Resolution::KeepDraft => {
                let merged = self.merged(&current);
                self.draft = Draft::new(current.clone());
                *self.draft.value_mut() = merged;
            }
            Resolution::Reload => self.draft = Draft::new(current.clone()),
        }
        self.saved = current;
        if let Target::Project { revision, .. } = &mut self.target {
            *revision = current_revision;
        }
        self.conflict = None;
    }

    /// The write of the draft, unless an entry cannot be read.
    fn submit(&mut self, language: Language) -> Option<Request> {
        let (target, saved) = (self.target, &self.saved);
        let request = self.draft.submit(|form| {
            Ok(match target {
                Target::New => Request::Create(Box::new(form.new_project(language)?)),
                Target::Project { id, revision } => {
                    let patch = form.patch(saved, language)?;
                    Request::Update(id, revision, Box::new(patch))
                }
            })
        });
        if request.is_none() {
            self.focus_error();
        }
        request
    }

    fn focus_error(&mut self) {
        self.focus = self.draft.errors().first().map(|error| error.field);
    }
}

/// The completion date being typed for the open project.
pub struct Completion {
    pub draft: Draft<String>,
    pending: Option<RequestTag>,
    /// Set while the input still has to take the focus.
    pub focus: bool,
}

/// The cancellation waiting for its C51 confirmation.
pub struct Confirm {
    id: ProjectId,
    revision: i64,
    pub name: String,
    pub code: String,
}

/// What the views ask the model to do.
pub enum Intent {
    Filter(Option<WorkStatus>),
    MoreProjects,
    Open(ProjectId),
    CloseRecord,
    Reload,
    New,
    Edit,
    AskComplete,
    Complete,
    CloseCompletion,
    Reopen,
    AskCancel,
    Confirm(bool),
    MoreJobs,
    SelectJob(JobId),
    ChooseClient,
    Pick(PickerEvent<ClientId>),
    ToggleStatus(SpecialStatusId),
    Resolve(Resolution),
    Save,
    Cancel,
}

#[derive(Default)]
pub struct Model {
    pub list: PagedList<ProjectLine>,
    /// The status the list is narrowed to.
    pub filter: Option<WorkStatus>,
    pub grid: ListGrid<ProjectId>,
    pub record: Option<Record>,
    pub editor: Option<Editor>,
    pub completion: Option<Completion>,
    pub confirm: Option<Confirm>,
    /// Set while the confirmation still has to focus Cancel.
    pub focus_confirm: bool,
    pub statuses: Remote<Vec<SpecialStatusView>>,
    pub picker: Picker<ClientId>,
    action: Option<RequestTag>,
    /// Why the last action on the open record failed.
    pub failure: Option<Failure>,
}

impl Model {
    pub fn project(&self) -> Option<&ProjectRecord> {
        self.record.as_ref()?.project.value()
    }

    pub fn actions(&self) -> Actions {
        let project = self.project();
        project.map_or_else(Actions::default, |record| Actions::of(&record.view))
    }

    pub fn is_busy(&self) -> bool {
        self.action.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        let editor = self.editor.as_ref();
        let completion = self.completion.as_ref();
        editor.is_some_and(|editor| editor.draft.is_dirty())
            || completion.is_some_and(|completion| completion.draft.is_dirty())
    }

    pub fn is_saving(&self) -> bool {
        let editor = self.editor.as_ref();
        let completion = self.completion.as_ref();
        editor.is_some_and(|editor| editor.draft.is_saving())
            || completion.is_some_and(|completion| completion.draft.is_saving())
    }

    /// The statuses the form offers: the assignable ones and those the draft or
    /// the stored project already holds.
    pub fn offered_statuses(&self) -> Vec<&SpecialStatusView> {
        let Some(editor) = &self.editor else {
            return Vec::new();
        };
        let held =
            |id| editor.saved.statuses.contains(&id) || editor.draft.value().statuses.contains(&id);
        let assignable = |status: &SpecialStatusView| {
            let applies = status.applies_to.value;
            status.archived_at.is_none()
                && matches!(applies, Some(AppliesTo::Projects | AppliesTo::Both))
        };
        let all = self.statuses.value().into_iter().flatten();
        all.filter(|status| assignable(status) || held(status.id))
            .collect()
    }

    /// Asks for what the current view shows and has not read yet.
    pub fn load(&mut self, cx: &mut Context) {
        self.load_current(cx);
        if (self.record.is_some() || self.editor.is_some()) && self.statuses.needs_load() {
            let tag = self.statuses.begin(cx.tags, STATUSES);
            cx.send(Command::Projects(tag, Request::Statuses));
        }
        let Some(record) = &mut self.record else {
            if self.editor.is_none() && self.list.needs_load() {
                self.search(cx);
            }
            return;
        };
        let id = record.id;
        if record.project.needs_load() {
            let tag = record.project.begin(cx.tags, RECORD);
            cx.send(Command::Projects(tag, Request::Project(id)));
        }
        if record.jobs.needs_load() {
            let tag = record.jobs.refresh(cx.tags, JOBS, false);
            let request = Request::Jobs(id, PageRequest::default());
            cx.send(Command::Projects(tag, request));
        }
    }

    fn query(&self) -> ProjectQuery {
        ProjectQuery {
            client: None,
            status: self.filter,
        }
    }

    fn search(&mut self, cx: &mut Context) {
        self.grid.pending(false);
        let tag = self.list.refresh(cx.tags, LIST, self.filter.is_some());
        let request = Request::List(self.query(), PageRequest::default());
        cx.send(Command::Projects(tag, request));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        use Intent as I;
        match intent {
            I::Filter(status) => {
                self.filter = status;
                self.search(cx);
            }
            I::MoreProjects => self.more_projects(cx),
            I::Open(id) => {
                self.grid.select(id);
                self.open(id);
                self.load(cx);
            }
            I::CloseRecord => self.close_record(),
            I::Reload => self.reload(cx),
            I::New => self.start_new(),
            I::Edit => self.edit_project(cx.language),
            I::AskComplete => self.ask_complete(),
            I::Complete => self.complete(cx),
            I::CloseCompletion => cx.leave_editor(),
            I::Reopen => self.reopen(cx),
            I::AskCancel => self.ask_cancel(),
            I::Confirm(accepted) => self.confirmed(accepted, cx),
            I::MoreJobs => self.more_jobs(cx),
            I::SelectJob(job) => {
                if let Some(record) = &mut self.record {
                    record.grid.select(job);
                }
            }
            I::ChooseClient => {
                self.picker.open();
                self.search_clients(cx);
            }
            I::Pick(event) => self.pick(event, cx),
            I::ToggleStatus(status) => {
                if let Some(editor) = &mut self.editor {
                    editor.draft.value_mut().toggle(status);
                }
            }
            I::Resolve(resolution) => {
                if let Some(editor) = &mut self.editor {
                    editor.resolve(resolution);
                }
            }
            I::Save => self.write(cx),
            I::Cancel => cx.leave_editor(),
        }
    }

    /// Sends what is open once. A conflict has to be resolved first.
    pub fn write(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            self.complete(cx);
            return;
        };
        if let Some(conflict) = &mut editor.conflict {
            // Resolve first; after a failed read, ask for the record again.
            conflict.failure = None;
            return;
        }
        if editor.draft.is_saving() {
            return;
        }
        if editor.target != Target::New && !editor.draft.is_dirty() {
            cx.leave_editor();
            return;
        }
        if let Some(request) = editor.submit(cx.language) {
            let tag = cx.tags.next(SAVE);
            editor.pending = Some(tag);
            cx.send(Command::Projects(tag, request));
        }
    }

    pub fn discard_drafts(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.draft.discard();
            editor.conflict = None;
        }
        self.completion = None;
    }

    pub fn close_forms(&mut self) {
        self.editor = None;
        self.completion = None;
        self.picker = Picker::default();
    }

    fn open(&mut self, id: ProjectId) {
        self.record = Some(Record::new(id));
        self.completion = None;
        self.failure = None;
        self.action = None;
    }

    fn close_record(&mut self) {
        self.grid.core.reveal_cursor_on_return();
        self.record = None;
        self.completion = None;
        self.failure = None;
        self.action = None;
    }

    fn reload(&mut self, cx: &mut Context) {
        self.failure = None;
        if self.statuses.failure().is_some() {
            self.statuses.invalidate();
        }
        match &mut self.record {
            Some(record) => record.invalidate(),
            None => self.list.invalidate(),
        }
        self.load(cx);
    }

    fn more_projects(&mut self, cx: &mut Context) {
        let query = self.query();
        if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
            self.grid.pending(true);
            cx.send(Command::Projects(tag, Request::List(query, after(cursor))));
        }
    }

    fn more_jobs(&mut self, cx: &mut Context) {
        let Some(record) = &mut self.record else {
            return;
        };
        if let Some((tag, cursor)) = record.jobs.more(cx.tags, JOBS) {
            record.grid.pending(true);
            let request = Request::Jobs(record.id, after(cursor));
            cx.send(Command::Projects(tag, request));
        }
    }

    pub fn start_new(&mut self) {
        self.edit(Target::New, Form::default());
    }

    fn edit(&mut self, target: Target, form: Form) {
        self.failure = None;
        self.completion = None;
        // Definitions may have changed since they were read.
        self.statuses.invalidate();
        self.editor = Some(Editor::new(target, form));
    }

    fn edit_project(&mut self, language: Language) {
        if !self.actions().edit {
            return;
        }
        let Some(record) = self.project() else {
            return;
        };
        let target = Target::Project {
            id: record.view.id,
            revision: record.view.revision,
        };
        let form = Form::stored(&record.view, language);
        let client_name = record.client_name.clone();
        self.edit(target, form);
        if let Some(editor) = &mut self.editor {
            editor.client_name = Some(client_name);
        }
    }

    fn ask_complete(&mut self) {
        if self.actions().complete && self.completion.is_none() {
            self.failure = None;
            self.completion = Some(Completion {
                draft: Draft::new(String::new()),
                pending: None,
                focus: true,
            });
        }
    }

    /// The revision is the one of the record on screen, so that a retry after
    /// a conflict is made against what was read again.
    fn complete(&mut self, cx: &mut Context) {
        if !self.actions().complete || self.is_busy() {
            return;
        }
        let Some(project) = self.record.as_ref().and_then(|r| r.project.value()) else {
            return;
        };
        let (id, revision) = (project.view.id, project.view.revision);
        let Some(completion) = &mut self.completion else {
            return;
        };
        let language = cx.language;
        let request = completion.draft.submit(|text| {
            completion_date(language, text).map(|at| Request::Complete(id, revision, at))
        });
        match request {
            Some(request) => {
                let tag = cx.tags.next(COMPLETE);
                completion.pending = Some(tag);
                cx.send(Command::Projects(tag, request));
            }
            None => completion.focus = !completion.draft.errors().is_empty(),
        }
    }

    /// One action at a time.
    fn run(&mut self, request: Request, cx: &mut Context) {
        if self.action.is_some() {
            return;
        }
        let tag = cx.tags.next(ACTION);
        self.action = Some(tag);
        self.failure = None;
        cx.send(Command::Projects(tag, request));
    }

    fn reopen(&mut self, cx: &mut Context) {
        if !self.actions().reopen {
            return;
        }
        if let Some(record) = self.project() {
            let request = Request::Reopen(record.view.id, record.view.revision);
            self.run(request, cx);
        }
    }

    fn ask_cancel(&mut self) {
        if !self.actions().cancel || self.is_busy() {
            return;
        }
        let Some(record) = self.project() else {
            return;
        };
        self.confirm = Some(Confirm {
            id: record.view.id,
            revision: record.view.revision,
            name: record.view.name.clone(),
            code: record.view.code.clone(),
        });
        self.focus_confirm = true;
    }

    fn confirmed(&mut self, accepted: bool, cx: &mut Context) {
        if let Some(confirm) = self.confirm.take()
            && accepted
        {
            self.run(Request::Cancel(confirm.id, confirm.revision), cx);
        }
    }

    fn search_clients(&mut self, cx: &mut Context) {
        let search = self.picker.search.trim().to_owned();
        let tag = self
            .picker
            .choices
            .refresh(cx.tags, CHOICES, !search.is_empty());
        let request = Request::Clients {
            search,
            cursor: None,
        };
        cx.send(Command::Projects(tag, request));
    }

    fn pick(&mut self, event: PickerEvent<ClientId>, cx: &mut Context) {
        match event {
            PickerEvent::Search => self.search_clients(cx),
            PickerEvent::More => match self.picker.choices.more(cx.tags, CHOICES) {
                Some((tag, cursor)) => {
                    let request = Request::Clients {
                        search: self.picker.search.trim().to_owned(),
                        cursor: Some(cursor),
                    };
                    cx.send(Command::Projects(tag, request));
                }
                None => self.search_clients(cx),
            },
            PickerEvent::Create => {}
            PickerEvent::Chosen(id) => {
                let chosen = self.picker.choices.rows().iter().find(|c| c.id == id);
                let name = chosen.map(|choice| choice.name.clone());
                if let Some(editor) = &mut self.editor {
                    editor.draft.value_mut().client = Some(id);
                    editor.client_name = name;
                }
            }
        }
    }

    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                let result = expect(result, projects_of);
                let arrived = result.is_ok();
                if self.list.accept(tag, result) {
                    self.grid.follow(&self.list, arrived, |line| line.row.id);
                }
            }
            RECORD => {
                if let Some(record) = &mut self.record {
                    record.project.accept(tag, expect(result, record_of));
                }
            }
            JOBS => {
                if let Some(record) = &mut self.record {
                    let result = expect(result, jobs_of);
                    let arrived = result.is_ok();
                    if record.jobs.accept(tag, result) {
                        record.grid.follow(&record.jobs, arrived, |job| job.id);
                    }
                }
            }
            STATUSES => {
                self.statuses.accept(tag, expect(result, statuses_of));
            }
            CHOICES => {
                self.picker.choices.accept(tag, expect(result, choices_of));
            }
            SAVE => self.saved(tag, result),
            CURRENT => self.current(tag, result),
            COMPLETE => self.completed(tag, result),
            ACTION => self.acted(tag, result),
            _ => {}
        }
    }

    fn saved(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = self.editor.as_mut().filter(|e| e.pending == Some(tag)) else {
            return;
        };
        editor.pending = None;
        match result {
            Ok(reply) => {
                editor.draft.save_succeeded();
                self.editor = None;
                self.list.invalidate();
                if let Reply::Saved(view) = &reply
                    && self.record.as_ref().is_none_or(|r| r.id != view.id)
                {
                    self.open(view.id);
                }
                if let Some(record) = &mut self.record {
                    record.invalidate();
                }
            }
            Err(failure) => {
                let error = backend_error(failure);
                editor.draft.save_failed(error);
                editor.focus_error();
                if error == BackendError::Conflict && editor.target != Target::New {
                    // `load` asks for the record to compare with.
                    editor.conflict = Some(Conflict::default());
                }
            }
        }
    }

    /// Reads the record a conflict compares with.
    fn load_current(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let (Target::Project { id, .. }, Some(conflict)) = (editor.target, &mut editor.conflict)
        else {
            return;
        };
        if conflict.pending.is_some() || conflict.current.is_some() || conflict.failure.is_some() {
            return;
        }
        let tag = cx.tags.next(CURRENT);
        conflict.pending = Some(tag);
        conflict.language = Some(cx.language);
        cx.send(Command::Projects(tag, Request::Project(id)));
    }

    fn current(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(conflict) = self.editor.as_mut().and_then(|e| e.conflict.as_mut()) else {
            return;
        };
        if conflict.pending != Some(tag) {
            return;
        }
        conflict.pending = None;
        let language = conflict.language.unwrap_or(Language::It);
        match expect(result, record_of) {
            Ok(record) => {
                let form = Form::stored(&record.view, language);
                conflict.current = Some((form, record.view.revision));
            }
            Err(failure) => conflict.failure = Some(failure),
        }
    }

    fn completed(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(completion) = self.completion.as_mut().filter(|c| c.pending == Some(tag)) else {
            return;
        };
        completion.pending = None;
        let stale = match result {
            Ok(_) => {
                self.completion = None;
                self.list.invalidate();
                true
            }
            Err(failure) => {
                let error = backend_error(failure);
                completion.draft.save_failed(error);
                completion.focus = true;
                matches!(error, BackendError::Conflict | BackendError::Rule(_))
            }
        };
        if stale && let Some(record) = &mut self.record {
            record.invalidate();
        }
    }

    fn acted(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.action != Some(tag) {
            return;
        }
        self.action = None;
        self.failure = result.err();
        self.list.invalidate();
        if let Some(record) = &mut self.record {
            record.invalidate();
        }
    }

    pub fn invalidate_reads(&mut self) {
        self.list.invalidate();
        if let Some(record) = &mut self.record {
            record.invalidate();
        }
        self.statuses.invalidate();
        self.picker = Picker::default();
        self.confirm = None;
        self.action = None;
        self.failure = None;
        if let Some(editor) = &mut self.editor {
            editor.pending = None;
            editor.conflict = None;
            editor.draft.save_failed(BackendError::Cancelled);
        }
        if let Some(completion) = &mut self.completion {
            completion.pending = None;
            completion.draft.save_failed(BackendError::Cancelled);
        }
    }
}

/// The completion date is required and read in the regional format.
fn completion_date(
    language: Language,
    text: &str,
) -> Result<wl_backend_api::CivilDateTime, Vec<FieldError>> {
    let field = FieldId::ProjectCompletedAt;
    let mut input = Input::new(language);
    let at = input.date_time(field, text);
    input.finish(())?;
    at.ok_or_else(|| {
        vec![FieldError {
            field,
            reason: FieldReason::Required,
        }]
    })
}

fn after(cursor: wl_backend_api::Cursor) -> PageRequest {
    PageRequest {
        cursor: Some(cursor),
        ..PageRequest::default()
    }
}

fn backend_error(failure: Failure) -> BackendError {
    match failure {
        Failure::Backend(error) => error,
        Failure::BackendUnavailable => BackendError::Storage,
    }
}

/// The wanted value of a reply; a reply of another kind counts as a failure.
fn expect<T>(result: Result<Reply, Failure>, wanted: fn(Reply) -> Option<T>) -> Result<T, Failure> {
    result.and_then(|reply| wanted(reply).ok_or(Failure::BackendUnavailable))
}

fn projects_of(reply: Reply) -> Option<wl_backend_api::Page<ProjectLine>> {
    match reply {
        Reply::Projects(page) => Some(page),
        _ => None,
    }
}

fn record_of(reply: Reply) -> Option<ProjectRecord> {
    match reply {
        Reply::Project(record) => Some(*record),
        _ => None,
    }
}

fn jobs_of(reply: Reply) -> Option<wl_backend_api::Page<JobRow>> {
    match reply {
        Reply::Jobs(page) => Some(page),
        _ => None,
    }
}

fn statuses_of(reply: Reply) -> Option<Vec<SpecialStatusView>> {
    match reply {
        Reply::Statuses(statuses) => Some(statuses),
        _ => None,
    }
}

fn choices_of(reply: Reply) -> Option<wl_backend_api::Page<Choice<ClientId>>> {
    let Reply::Clients(page) = reply else {
        return None;
    };
    let choice = |(id, name, code)| Choice {
        id,
        name,
        detail: code,
    };
    Some(wl_backend_api::Page {
        rows: page.rows.into_iter().map(choice).collect(),
        next: page.next,
        total: None,
    })
}
