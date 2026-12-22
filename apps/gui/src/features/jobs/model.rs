//! What the jobs module has loaded and is editing. Views return intents; the
//! model turns them into tagged requests and applies only the latest replies.

use wl_backend_api::{
    BackendError, ClientId, ContactId, Cursor, FieldId, FieldReason, ItemPreview, JobId, Language,
    Membership, ProjectId, RecordId, SpecialStatusId, WorkStatus,
};

use super::editors::Editors;
use super::form::JobForm;
use super::grid::Browse;
use super::worker::{Listed, Record, Refs, Reply, Request, Write};
use crate::features::Context;
use crate::forms::input::Input;
use crate::forms::pricing_editor::{Item, PricingEditor};
use crate::forms::records::{DraftId, OpenRefusal, SaveOutcome};
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::conflict::Resolution;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::widgets::state::Panel as ListState;
use crate::worker::{Command, RequestTag};

const LIST: &str = "jobs_list";
const RECORD: &str = "jobs_record";
const REFS: &str = "jobs_refs";
const UNITS: &str = "jobs_units";
const CURRENCY: &str = "jobs_currency";
const PICKER: &str = "jobs_picker";
const PREVIEW: &str = "jobs_preview";
const WRITE: &str = "jobs_write";
const ACTION: &str = "jobs_action";
const CURRENT: &str = "jobs_current";

/// What the module shows: the list (V01), a job read (V02) or an open editor
/// (V03, V04). Open editors stay open behind the other two.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Front {
    #[default]
    List,
    Record,
    Editor,
}

/// Why something asked for did not happen, said beside the list or the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Twelve editors hold unsaved changes: nothing is closed to make room (C50).
    EditorsFull,
    /// The list can be exported only once the export exists.
    ExportUnavailable,
}

/// The review open over a record.
pub enum Panel {
    Complete {
        at: String,
        error: Option<FieldReason>,
        focus: bool,
    },
    /// V109: the proposed membership, with the name of its project.
    Reassign {
        to: Membership,
        project: String,
        focus: bool,
    },
    /// C51.
    Cancel { focus: bool },
}

/// Why the picker is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Filter,
    Client,
    Project,
    Contact,
    /// The project a job is moved to.
    Move,
}

#[derive(Debug, Clone)]
pub enum Intent {
    /// The grid asked for page 1 of the query it now holds.
    Requery,
    /// The dates typed in the range chip; `None` clears the range.
    Dates(Option<(String, String)>),
    Search,
    ClearSearch,
    Export,
    Open(JobId),
    More,
    Retry,
    Status(Option<WorkStatus>),
    AllClients,
    New,
    Back,
    Edit,
    Choose(Pick),
    Picker(PickerEvent<RecordId>),
    ClearProject,
    ClearContact,
    ChangePricing,
    ToggleStatus(SpecialStatusId),
    Save,
    CancelEdit,
    Resolve(Resolution),
    /// To the files of the job in the Files module.
    OpenFolder,
    AskComplete,
    AskReassign,
    AskCancel,
    ProposeIndependent,
    ApplyComplete,
    ApplyReassign,
    ConfirmCancel(bool),
    ClosePanel,
    Reopen,
}

#[derive(Default)]
pub struct Model {
    pub browse: Browse,
    pub list: PagedList<Listed>,
    pub front: Front,
    pub notice: Option<Notice>,
    /// The job whose record is shown.
    pub shown: Option<JobId>,
    pub record: Remote<Box<Record>>,
    pub refs: Remote<Box<Refs>>,
    pub editors: Editors,
    pub pricing: PricingEditor,
    pub panel: Option<Panel>,
    pub picker: Picker<RecordId>,
    pub pick: Option<Pick>,
    /// Why the last lifecycle action failed.
    pub failure: Option<Failure>,
    /// The currency of the client of a new job.
    currency: Remote<String>,
    action: Option<RequestTag>,
    language: Option<Language>,
    /// The editor the price, the currency and the picker belong to.
    owner: Option<DraftId>,
}

/// A reply of the wrong kind is a failure of the worker, never data.
fn expect<T>(
    result: Result<Reply, Failure>,
    pick: impl FnOnce(Reply) -> Option<T>,
) -> Result<T, Failure> {
    pick(result?).ok_or(Failure::BackendUnavailable)
}

fn record_of(result: Result<Reply, Failure>) -> Result<Box<Record>, Failure> {
    expect(result, |reply| match reply {
        Reply::Record(record) => Some(record),
        _ => None,
    })
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    pub fn is_acting(&self) -> bool {
        self.action.is_some()
    }

    /// What is drawn: an editor or record that is gone leaves the list.
    pub(super) fn front_shown(&self) -> Front {
        match self.front {
            Front::Editor if self.editors.active().is_some() => Front::Editor,
            Front::Record if self.shown.is_some() => Front::Record,
            _ => Front::List,
        }
    }

    /// The form of the editor in front.
    pub fn active_form(&self) -> Option<&JobForm> {
        self.editors.active().map(|open| open.draft().value())
    }

    /// The currency the open form is priced in.
    pub fn currency(&self) -> Option<&str> {
        match &self.active_form()?.saved {
            Some(saved) => Some(&saved.pricing.currency),
            None => self.currency.value().map(String::as_str),
        }
    }

    /// Asks for page 1 of the query the grid holds. The footer has no count
    /// while it is on its way: it never states the count of another query.
    fn restart_list(&mut self) {
        self.list.invalidate();
        self.browse.grid.load_failed();
    }

    /// Esc on the list: empties the search and, if one was applied, asks for
    /// the list without it. Says whether there was anything to clear.
    pub(super) fn clear_local_search(&mut self) -> bool {
        let typed = !self.browse.search.is_empty() || self.browse.search_refused;
        let applied = self.browse.clear_search();
        if applied {
            self.restart_list();
        }
        typed || applied
    }

    /// What the footer says follows what was loaded, never what was asked.
    fn sync_footer(&mut self) {
        let loaded = self.list.rows().len();
        match self.list.panel() {
            Some(ListState::Loading) => {}
            Some(ListState::Error(_)) => self.browse.grid.load_failed(),
            _ => self.browse.grid.loaded(loaded, self.list.total()),
        }
    }

    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                let page = expect(result, |reply| match reply {
                    Reply::Page(page) => Some(page),
                    _ => None,
                });
                if self.list.accept(tag, page) {
                    self.sync_footer();
                }
            }
            RECORD => {
                self.record.accept(tag, record_of(result));
            }
            REFS => {
                let refs = expect(result, |reply| match reply {
                    Reply::Refs(refs) => Some(refs),
                    _ => None,
                });
                self.refs.accept(tag, refs);
            }
            UNITS => {
                let units = expect(result, |reply| match reply {
                    Reply::Units(units) => Some(*units),
                    _ => None,
                });
                self.pricing.choices.accept(tag, units);
            }
            CURRENCY => {
                let currency = expect(result, |reply| match reply {
                    Reply::Currency(currency) => Some(currency),
                    _ => None,
                });
                self.currency.accept(tag, currency);
            }
            PICKER => self.apply_choices(tag, result),
            PREVIEW => {
                let preview = expect(result, |reply| match reply {
                    Reply::Preview(view) => Some(*view),
                    _ => None,
                });
                self.pricing.accept_preview(tag, preview);
            }
            WRITE => self.apply_write(tag, result),
            ACTION => self.apply_action(tag, result),
            CURRENT => self.apply_current(tag, result),
            _ => {}
        }
    }

    /// Only the client search is the backend's; projects and contacts are
    /// narrowed by name here.
    fn apply_choices(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let search = match self.pick {
            Some(Pick::Project | Pick::Move | Pick::Contact) => self.picker.search.to_lowercase(),
            _ => String::new(),
        };
        let page = expect(result, |reply| match reply {
            Reply::Choices(mut page) => {
                page.rows
                    .retain(|(_, name, _)| name.to_lowercase().contains(&search));
                Some(wl_backend_api::Page {
                    rows: page
                        .rows
                        .into_iter()
                        .map(|(id, name, detail)| Choice { id, name, detail })
                        .collect(),
                    next: page.next,
                    total: None,
                })
            }
            _ => None,
        });
        self.picker.choices.accept(tag, page);
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let saved = expect(result, |reply| match reply {
            Reply::Saved(id) => Some(id),
            _ => None,
        });
        let Some((draft, outcome)) = self.editors.reply(tag, saved.map(drop)) else {
            return;
        };
        // A conflict is read again by `load`; a refusal stays in the editor.
        if let (SaveOutcome::Saved, Ok(job)) = (outcome, saved) {
            self.saved(draft, job);
        }
    }

    /// The editor of a saved job closes, unless something was typed meanwhile:
    /// that stays, to be saved against the revision it will meet.
    fn saved(&mut self, draft: DraftId, job: JobId) {
        self.restart_list();
        let typed_meanwhile = self
            .editors
            .get_mut(draft)
            .is_some_and(|open| open.draft().is_dirty());
        if typed_meanwhile {
            return;
        }
        let in_front = self.front == Front::Editor && self.editors.active_id() == Some(draft);
        self.editors.close(draft);
        if in_front {
            self.show_job(job);
        } else {
            self.settle_front();
        }
    }

    fn apply_action(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.action != Some(tag) {
            return;
        }
        self.action = None;
        self.failure = result.err();
        match self.failure {
            None => self.panel = None,
            Some(Failure::Backend(BackendError::Validation(refused))) => {
                if let Some(Panel::Complete { error, .. }) = &mut self.panel {
                    *error = Some(refused.reason);
                }
                return;
            }
            // The review stays open over the record read again.
            Some(Failure::Backend(BackendError::Conflict)) => {}
            Some(_) => return,
        }
        self.record.invalidate();
        self.restart_list();
    }

    /// The job as it is now, read for the editor in conflict that asked.
    fn apply_current(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let read = record_of(result).map(|record| (record.job.revision, self.form_of(&record)));
        self.editors.compared(tag, read);
    }

    fn form_of(&self, record: &Record) -> JobForm {
        let choices = self.pricing.choices.value();
        let ratios = choices.map_or(&[][..], |choices| &choices.ratios);
        JobForm::of(record, ratios, self.language())
    }

    fn show_job(&mut self, id: JobId) {
        self.shown = Some(id);
        self.front = Front::Record;
        self.record.invalidate();
        self.panel = None;
        self.failure = None;
        self.action = None;
    }

    /// Back to what is still there once the editor in front is gone.
    pub(super) fn settle_front(&mut self) {
        if self.front == Front::Editor && self.editors.active_id().is_none() {
            self.front = if self.shown.is_some() {
                Front::Record
            } else {
                Front::List
            };
        }
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate_reads(&mut self) {
        self.restart_list();
        self.record.invalidate();
        self.refs.invalidate();
        self.pricing.invalidate();
        self.currency.invalidate();
        self.picker = Picker::default();
        self.panel = None;
        self.action = None;
        self.failure = None;
    }

    /// The dataset was replaced: the selection names jobs of another one.
    pub fn dataset_changed(&mut self) {
        self.browse.grid.selection_mut().clear();
        self.editors.dataset_changed();
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        self.follow_editor();
        let refs = self.refs.value().map(|refs| &**refs);
        self.editors.refresh_differences(cx.texts, refs);
        if self.front == Front::List {
            if self.list.needs_load() {
                let filtered = self.browse.is_filtered();
                let tag = self.list.refresh(cx.tags, LIST, filtered);
                self.send_list(tag, None, cx);
            }
        } else {
            self.load_references(cx);
        }
        if let Some(id) = self.shown
            && self.record.needs_load()
        {
            let tag = self.record.begin(cx.tags, RECORD);
            cx.send(Command::Jobs(tag, Request::Record(id)));
        }
        for (tag, job) in self.editors.reads(cx.tags, CURRENT) {
            cx.send(Command::Jobs(tag, Request::Record(JobId(job))));
        }
        self.load_price(cx);
    }

    /// The price, the currency and the picker are those of the editor in
    /// front: another editor starts from none of them.
    fn follow_editor(&mut self) {
        let active = self.editors.active_id();
        if self.owner == active {
            return;
        }
        self.owner = active;
        self.pricing = PricingEditor::default();
        self.currency.invalidate();
        self.picker = Picker::default();
        self.pick = None;
    }

    fn load_references(&mut self, cx: &mut Context) {
        if self.refs.needs_load() {
            let tag = self.refs.begin(cx.tags, REFS);
            cx.send(Command::Jobs(tag, Request::Refs));
        }
        if self.pricing.choices.needs_load() {
            let tag = self.pricing.choices.begin(cx.tags, UNITS);
            cx.send(Command::Jobs(tag, Request::Units));
        }
    }

    /// The client currency of a new job and the preview of its price.
    fn load_price(&mut self, cx: &mut Context) {
        if self.front != Front::Editor {
            return;
        }
        let active = self.editors.active();
        let Some(form) = active.map(|open| open.draft().value()) else {
            return;
        };
        let Some((client, _)) = form.client else {
            return;
        };
        if form.saved.is_none() && self.currency.needs_load() {
            let tag = self.currency.begin(cx.tags, CURRENCY);
            cx.send(Command::Jobs(tag, Request::Currency(client)));
        }
        let currency = match &form.saved {
            Some(saved) => Some(&saved.pricing.currency),
            None => self.currency.value(),
        };
        let Some(currency) = currency.filter(|_| form.prices()) else {
            return;
        };
        let item = Item {
            client,
            currency,
            service: form.service,
        };
        let request =
            self.pricing
                .preview_request(cx.tags, PREVIEW, item, &form.pricing, cx.language);
        if let Some((tag, request)) = request {
            let request: ItemPreview = request;
            cx.send(Command::Jobs(tag, Request::Preview(Box::new(request))));
        }
    }

    fn send_list(&self, tag: RequestTag, cursor: Option<Cursor>, cx: &mut Context) {
        let query = self.browse.query().clone();
        cx.send(Command::Jobs(tag, Request::List { query, cursor }));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Requery => self.restart_list(),
            Intent::Dates(typed) => {
                if self.browse.set_dates(cx.language, typed) {
                    self.restart_list();
                }
            }
            Intent::Search => {
                if self.browse.apply_search() {
                    self.restart_list();
                }
            }
            Intent::ClearSearch => {
                if self.browse.clear_search() {
                    self.restart_list();
                }
            }
            Intent::Export => self.notice = Some(Notice::ExportUnavailable),
            Intent::Open(id) => self.show_job(id),
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.send_list(tag, Some(cursor), cx);
                }
            }
            Intent::Retry => self.retry(),
            Intent::Status(status) => {
                if self.browse.set_status(status) {
                    self.restart_list();
                }
            }
            Intent::AllClients => {
                if self.browse.set_client(None) {
                    self.restart_list();
                }
            }
            Intent::New => self.start_new(),
            Intent::Back => {
                self.shown = None;
                self.front = Front::List;
                self.panel = None;
                self.failure = None;
                self.action = None;
            }
            Intent::Edit => self.edit_shown(),
            Intent::Choose(pick) => self.choose(pick, cx),
            Intent::Picker(event) => self.picked(event, cx),
            Intent::ClearProject => {
                if let Some(form) = self.form_mut() {
                    form.project = None;
                }
            }
            Intent::ClearContact => {
                if let Some(form) = self.form_mut() {
                    form.contact = None;
                }
            }
            Intent::ChangePricing => {
                if let Some(form) = self.form_mut() {
                    form.reprice = true;
                }
            }
            Intent::ToggleStatus(status) => {
                if let Some(form) = self.form_mut() {
                    form.toggle(status);
                }
            }
            Intent::Save => {
                if let Some(draft) = self.editors.active_id() {
                    self.save_draft(draft, cx);
                }
            }
            Intent::CancelEdit => cx.leave_editor(),
            Intent::OpenFolder => cx.navigate(Route::Files),
            Intent::Resolve(resolution) => {
                let refs = self.refs.value().map(|refs| &**refs);
                if let Some(draft) = self.editors.active_id() {
                    self.editors.resolve(draft, resolution, cx.texts, refs);
                }
            }
            Intent::AskComplete => self.ask(Panel::Complete {
                at: String::new(),
                error: None,
                focus: true,
            }),
            Intent::AskReassign => self.ask_reassign(),
            Intent::AskCancel => self.ask(Panel::Cancel { focus: true }),
            Intent::ProposeIndependent => {
                if let Some(Panel::Reassign { to, .. }) = &mut self.panel {
                    *to = Membership::Independent;
                }
            }
            Intent::ApplyComplete => self.complete(cx),
            Intent::ApplyReassign => {
                if let Some(Panel::Reassign { to, .. }) = &self.panel {
                    let to = *to;
                    self.run(cx, |id, revision| Write::Reassign(id, revision, to));
                }
            }
            Intent::ConfirmCancel(accepted) => {
                self.panel = None;
                if accepted {
                    self.run(cx, Write::Cancel);
                }
            }
            Intent::ClosePanel => {
                self.panel = None;
                self.failure = None;
            }
            Intent::Reopen => self.run(cx, Write::Reopen),
        }
    }

    fn retry(&mut self) {
        self.failure = None;
        self.refs.invalidate();
        self.editors.retry_reads();
        match self.front {
            Front::List => self.restart_list(),
            Front::Record | Front::Editor => {
                if self.shown.is_some() {
                    self.record.invalidate();
                }
            }
        }
    }

    /// Sends the write of one editor; unreadable input sends none.
    pub fn save_draft(&mut self, draft: DraftId, cx: &mut Context) {
        let sent = self.editors.submit(draft, cx.language, cx.tags, WRITE);
        if let Some((tag, write)) = sent {
            cx.send(Command::Jobs(tag, Request::Write(write)));
        }
    }

    pub(super) fn start_new(&mut self) {
        let title = crate::i18n::catalog(self.language()).tr("jobs.form.new");
        self.start(None, title.to_owned(), JobForm::default());
    }

    /// Opens an editor, or shows the one already open for the same job.
    fn start(&mut self, job: Option<(RecordId, i64)>, title: String, form: JobForm) {
        self.panel = None;
        self.failure = None;
        // Status definitions may have changed since they were read.
        self.refs.invalidate();
        match self.editors.open(job, title, form) {
            Ok(_) => {
                self.front = Front::Editor;
                self.notice = None;
            }
            Err(OpenRefusal::Full) => self.notice = Some(Notice::EditorsFull),
        }
    }

    fn edit_shown(&mut self) {
        let Some(record) = self.record.value() else {
            return;
        };
        let job = (record.job.id.0, record.job.revision);
        let (title, form) = (record.job.code.clone(), self.form_of(record));
        self.start(Some(job), title, form);
    }

    fn form_mut(&mut self) -> Option<&mut JobForm> {
        let open = self.editors.active_mut()?;
        Some(open.draft_mut().value_mut())
    }

    fn ask(&mut self, panel: Panel) {
        if !self.is_acting() {
            self.panel = Some(panel);
            self.failure = None;
        }
    }

    /// The review starts at the current membership.
    fn ask_reassign(&mut self) {
        let Some(record) = self.record.value() else {
            return;
        };
        let to = membership_of(record);
        let project = record.project.clone().unwrap_or_default();
        self.ask(Panel::Reassign {
            to,
            project,
            focus: true,
        });
    }

    fn complete(&mut self, cx: &mut Context) {
        let Some(Panel::Complete { at, error, .. }) = &mut self.panel else {
            return;
        };
        let mut input = Input::new(cx.language);
        let read = input.date_time(FieldId::JobCompletedAt, at);
        *error = match (input.finish(read), at.trim().is_empty()) {
            (_, true) => Some(FieldReason::Required),
            (Err(_), _) => Some(FieldReason::Malformed),
            (Ok(Some(at)), _) => {
                self.run(cx, |id, revision| Write::Complete(id, revision, at));
                return;
            }
            (Ok(None), _) => Some(FieldReason::Required),
        };
    }

    /// Sends one lifecycle write about the shown record.
    fn run(&mut self, cx: &mut Context, write: impl FnOnce(JobId, i64) -> Write) {
        if self.is_acting() {
            return;
        }
        let Some(record) = self.record.value() else {
            return;
        };
        let write = write(record.job.id, record.job.revision);
        let tag = cx.tags.next(ACTION);
        self.action = Some(tag);
        self.failure = None;
        cx.send(Command::Jobs(tag, Request::Write(write)));
    }

    /// The client of the records the picker lists.
    fn client(&self) -> Option<ClientId> {
        match self.pick {
            Some(Pick::Move) => self.record.value().map(|record| record.job.client),
            _ => {
                let form = self.active_form()?;
                form.client.as_ref().map(|(id, _)| *id)
            }
        }
    }

    fn choose(&mut self, pick: Pick, cx: &mut Context) {
        self.pick = Some(pick);
        if matches!(pick, Pick::Project | Pick::Contact) && self.client().is_none() {
            return;
        }
        self.picker.open();
        self.search(cx);
    }

    fn picker_request(&self, cursor: Option<Cursor>) -> Option<Request> {
        let search = self.picker.search.clone();
        Some(match self.pick? {
            Pick::Filter | Pick::Client => Request::Clients { search, cursor },
            Pick::Project | Pick::Move => Request::Projects {
                client: self.client()?,
                cursor,
            },
            Pick::Contact => Request::Contacts {
                client: self.client()?,
                cursor,
            },
        })
    }

    fn search(&mut self, cx: &mut Context) {
        if let Some(request) = self.picker_request(None) {
            let filtered = !self.picker.search.is_empty();
            let tag = self.picker.choices.refresh(cx.tags, PICKER, filtered);
            cx.send(Command::Jobs(tag, request));
        }
    }

    fn picked(&mut self, event: PickerEvent<RecordId>, cx: &mut Context) {
        match event {
            PickerEvent::Search => self.search(cx),
            PickerEvent::More => {
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, PICKER)
                    && let Some(request) = self.picker_request(Some(cursor))
                {
                    cx.send(Command::Jobs(tag, request));
                }
            }
            // Each record is created in its own module.
            PickerEvent::Create => {}
            PickerEvent::Chosen(id) => self.chosen(id),
        }
    }

    fn chosen(&mut self, id: RecordId) {
        let found = self.picker.choices.rows().iter().find(|row| row.id == id);
        let name = found.map(|row| row.name.clone()).unwrap_or_default();
        match self.pick {
            Some(Pick::Filter) => {
                if self.browse.set_client(Some((ClientId(id), name))) {
                    self.restart_list();
                }
            }
            Some(Pick::Client) => self.choose_client(ClientId(id), name),
            Some(Pick::Project) => {
                if let Some(form) = self.form_mut() {
                    form.project = Some((ProjectId(id), name));
                }
            }
            Some(Pick::Contact) => {
                if let Some(form) = self.form_mut() {
                    form.contact = Some((ContactId(id), name));
                }
            }
            Some(Pick::Move) => {
                if let Some(Panel::Reassign { to, project, .. }) = &mut self.panel {
                    *to = Membership::Project(ProjectId(id));
                    *project = name;
                }
            }
            None => {}
        }
    }

    /// Another client drops the project and contact of the previous one.
    fn choose_client(&mut self, id: ClientId, name: String) {
        let Some(form) = self.form_mut() else {
            return;
        };
        if form.client.as_ref().is_some_and(|(old, _)| *old == id) {
            return;
        }
        form.client = Some((id, name));
        form.project = None;
        form.contact = None;
        self.currency.invalidate();
    }
}

pub fn membership_of(record: &Record) -> Membership {
    let project = record.job.project;
    project.map_or(Membership::Independent, Membership::Project)
}
