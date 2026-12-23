//! What the clients module has loaded and is editing, and what each intent of
//! the views does. Nothing here draws or calls the backend.

use wl_backend_api::{
    ArchivedFilter, BackendError, ClientId, ClientQuery, ClientRow, ClientView, ContactId,
    ContactQuery, ContactView, FieldId, HistoryEntryId, HistoryEntryView, HistoryKind,
    HistoryPatch, HistoryQuery, Language, PageRequest, PartyKind,
};

use super::form::{CLIENT_FIELDS, CONTACT_FIELDS, Channels, Form, HISTORY_FIELDS};
use super::grid::ListGrid;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::draft::Draft;
use crate::messages::Failure;
use crate::widgets::conflict::Resolution;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::widgets::undo;
use crate::worker::{Command, RequestTag};

const LIST: &str = "clients-list";
const RECORD: &str = "clients-record";
const CONTACTS: &str = "clients-contacts";
const HISTORY: &str = "clients-history";
const CHOICES: &str = "clients-choices";
const SAVE: &str = "clients-save";
const CURRENT: &str = "clients-current";
const ACTION: &str = "clients-action";

/// What the list is narrowed to.
#[derive(Default)]
pub struct Filter {
    pub search: String,
    pub kind: Option<PartyKind>,
    pub archived: ArchivedFilter,
}

/// The open client, its contacts and its history.
pub struct Record {
    pub id: ClientId,
    pub client: Remote<ClientView>,
    pub contacts: PagedList<ContactView>,
    pub history: PagedList<HistoryEntryView>,
    pub contacts_grid: ListGrid<ContactId>,
    pub history_grid: ListGrid<HistoryEntryId>,
}

impl Record {
    fn new(id: ClientId) -> Self {
        Self {
            id,
            client: Remote::default(),
            contacts: PagedList::default(),
            history: PagedList::default(),
            contacts_grid: ListGrid::default(),
            history_grid: ListGrid::default(),
        }
    }

    fn invalidate(&mut self) {
        self.client.invalidate();
        self.contacts.invalidate();
        self.history.invalidate();
    }

    pub fn contact_view(&self, id: ContactId) -> Option<&ContactView> {
        self.contacts.rows().iter().find(|contact| contact.id == id)
    }

    pub fn entry_view(&self, id: HistoryEntryId) -> Option<&HistoryEntryView> {
        self.history.rows().iter().find(|entry| entry.id == id)
    }
}

/// The record a form writes.
#[derive(Debug, Clone, Copy)]
pub enum Target {
    NewClient,
    Client {
        id: ClientId,
        revision: i64,
    },
    NewContact {
        client: ClientId,
    },
    Contact {
        id: ContactId,
        revision: i64,
    },
    NewEntry {
        client: ClientId,
    },
    Entry {
        client: ClientId,
        id: HistoryEntryId,
        revision: i64,
    },
}

impl Target {
    pub fn is_new(self) -> bool {
        matches!(
            self,
            Self::NewClient | Self::NewContact { .. } | Self::NewEntry { .. }
        )
    }

    pub fn fields(self) -> &'static [FieldId] {
        match self {
            Self::NewClient | Self::Client { .. } => &CLIENT_FIELDS,
            Self::NewContact { .. } | Self::Contact { .. } => &CONTACT_FIELDS,
            Self::NewEntry { .. } | Self::Entry { .. } => &HISTORY_FIELDS,
        }
    }

    fn at(self, current: i64) -> Self {
        match self {
            Self::Client { id, .. } => Self::Client {
                id,
                revision: current,
            },
            Self::Contact { id, .. } => Self::Contact {
                id,
                revision: current,
            },
            Self::Entry { client, id, .. } => Self::Entry {
                client,
                id,
                revision: current,
            },
            new => new,
        }
    }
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
    /// The name of the chosen PM contact.
    pub pm_name: Option<String>,
}

impl Editor {
    fn new(target: Target, saved: Form) -> Self {
        let focus = target
            .fields()
            .iter()
            .copied()
            .find(|field| !matches!(field, FieldId::ClientKind | FieldId::HistoryKind));
        Self {
            target,
            draft: Draft::new(saved.clone()),
            saved,
            pending: None,
            conflict: None,
            focus,
            pm_name: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self
            .draft
            .value()
            .is_same_as(&self.saved, self.target.fields())
    }

    /// The fields whose entry would replace a different stored value.
    pub fn differing(&self) -> Vec<FieldId> {
        let Some((current, _)) = self.conflict.as_ref().and_then(|c| c.current.as_ref()) else {
            return Vec::new();
        };
        let merged = self.merged(current);
        let fields = self.target.fields().iter().copied();
        fields
            .filter(|&field| !merged.same(current, field))
            .collect()
    }

    /// The current record with what the owner changed. A field left alone takes
    /// the current value, so that keeping the draft overwrites nothing else.
    fn merged(&self, current: &Form) -> Form {
        let mut merged = current.clone();
        for &field in self.target.fields() {
            if !self.draft.value().same(&self.saved, field) {
                merged.copy(self.draft.value(), field);
            }
        }
        merged
    }

    pub fn resolve(&mut self, resolution: Resolution) {
        let Some((current, revision)) = self.conflict.as_ref().and_then(|c| c.current.clone())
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
        self.target = self.target.at(revision);
        self.conflict = None;
    }

    /// The write of the draft, unless an entry cannot be read.
    fn submit(&mut self, language: Language) -> Option<Request> {
        let (target, saved) = (self.target, &self.saved);
        let request = self.draft.submit(|form| {
            Ok(match target {
                Target::NewClient => Request::Create(Box::new(form.new_client(language)?)),
                Target::Client { id, revision } => {
                    let patch = form.client_patch(saved, language)?;
                    Request::Update(id, revision, Box::new(patch))
                }
                Target::NewContact { client } => {
                    Request::CreateContact(Box::new(form.new_contact(client)))
                }
                Target::Contact { id, revision } => {
                    let patch = Box::new(form.contact_patch(saved));
                    Request::UpdateContact(id, revision, patch)
                }
                Target::NewEntry { client } => {
                    Request::CreateHistory(Box::new(form.new_history(client, language)?))
                }
                Target::Entry { id, revision, .. } => {
                    let patch = form.history_patch(saved, language)?;
                    Request::UpdateHistory(id, revision, Box::new(patch))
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

/// An action waiting for its C51 confirmation.
pub enum Confirm {
    Convert {
        id: ClientId,
        revision: i64,
        name: String,
        code: String,
    },
}

/// An archive the toast can undo (UI-CANON-0.8 AM-15): the backend
/// unarchives at the revision the record has then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Archived {
    Client(ClientId),
    Contact(ClientId, ContactId),
}

impl Confirm {
    fn request(&self) -> Request {
        match *self {
            Self::Convert { id, revision, .. } => Request::Convert(id, revision),
        }
    }
}

/// What the views ask the model to do.
pub enum Intent {
    Search,
    MoreClients,
    ClearFilters,
    Select(ClientId),
    Open(ClientId),
    CloseRecord,
    Reload,
    NewClient(PartyKind),
    EditClient,
    AskConvert,
    ArchiveClient,
    UnarchiveClient,
    Confirm(bool),
    MoreContacts,
    SelectContact(ContactId),
    NewContact,
    EditContact(ContactId),
    ArchiveContact(ContactId),
    UnarchiveContact(ContactId),
    Undo(undo::Event),
    MoreHistory,
    SelectEntry(HistoryEntryId),
    NewHistory(HistoryKind),
    EditHistory(HistoryEntryId),
    ToggleDone(HistoryEntryId),
    AddChannel(Channels),
    SetPrimary(Channels, usize),
    RemoveChannel(Channels, usize),
    ChoosePm,
    Pick(PickerEvent<ContactId>),
    ClearPm,
    Resolve(Resolution),
    Save,
    Cancel,
}

#[derive(Default)]
pub struct Model {
    pub list: PagedList<ClientRow>,
    pub filter: Filter,
    pub grid: ListGrid<ClientId>,
    pub record: Option<Record>,
    pub editor: Option<Editor>,
    pub confirm: Option<Confirm>,
    /// Set while the confirmation still has to focus Cancel.
    pub focus_confirm: bool,
    pub picker: Picker<ContactId>,
    /// The archive in flight, with the words of its toast.
    archiving: Option<(String, Archived)>,
    /// The archive that the owner can still undo.
    pub undo: Option<undo::Toast<Archived>>,
    action: Option<RequestTag>,
    /// Why the last action on the open record failed.
    pub failure: Option<Failure>,
}

impl Model {
    pub fn client(&self) -> Option<&ClientView> {
        self.record.as_ref()?.client.value()
    }

    pub fn is_busy(&self) -> bool {
        self.action.is_some()
    }

    /// Asks for what the current view shows and has not read yet.
    pub fn load(&mut self, cx: &mut Context) {
        self.load_current(cx);
        let Some(record) = &mut self.record else {
            if self.editor.is_none() && self.list.needs_load() {
                self.search(cx);
            }
            return;
        };
        let client = record.id;
        if record.client.needs_load() {
            let tag = record.client.begin(cx.tags, RECORD);
            cx.send(Command::Clients(tag, Request::Client(client)));
        }
        if record.contacts.needs_load() {
            let tag = record.contacts.refresh(cx.tags, CONTACTS, false);
            let request = Request::Contacts(contacts_query(client), PageRequest::default());
            cx.send(Command::Clients(tag, request));
        }
        if record.history.needs_load() {
            let tag = record.history.refresh(cx.tags, HISTORY, false);
            let request = Request::History(history_query(client), PageRequest::default());
            cx.send(Command::Clients(tag, request));
        }
    }

    fn query(&self) -> ClientQuery {
        let search = self.filter.search.trim();
        ClientQuery {
            kind: self.filter.kind,
            archived: self.filter.archived,
            search: (!search.is_empty()).then(|| search.to_owned()),
        }
    }

    fn search(&mut self, cx: &mut Context) {
        let query = self.query();
        let filtered = query != ClientQuery::default();
        self.grid.load_pending();
        let tag = self.list.refresh(cx.tags, LIST, filtered);
        let request = Request::List(query, PageRequest::default());
        cx.send(Command::Clients(tag, request));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        use Intent as I;
        match intent {
            I::Search => self.search(cx),
            I::MoreClients => {
                let query = self.query();
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    cx.send(Command::Clients(tag, Request::List(query, after(cursor))));
                }
            }
            I::ClearFilters => {
                self.filter = Filter::default();
                self.search(cx);
            }
            I::Select(id) => choose(&mut self.grid, id),
            I::Open(id) => {
                self.undo = None;
                self.open(id);
                self.load(cx);
            }
            I::CloseRecord => {
                self.undo = None;
                self.record = None;
                self.grid.reveal_cursor_on_return();
                self.failure = None;
                self.action = None;
            }
            I::Reload => {
                self.failure = None;
                match &mut self.record {
                    Some(record) => record.invalidate(),
                    None => self.list.invalidate(),
                }
                self.load(cx);
            }
            I::NewClient(kind) => self.start_new(kind),
            I::EditClient => self.edit_client(cx.language),
            I::AskConvert => self.ask(|client| Confirm::Convert {
                id: client.id,
                revision: client.revision,
                name: client.name.clone(),
                code: client.code.clone(),
            }),
            I::ArchiveClient => {
                if let Some(client) = self.client() {
                    let request = Request::Archive(client.id, client.revision);
                    let (name, archived) = (client.name.clone(), Archived::Client(client.id));
                    self.archive(name, archived, request, cx);
                }
            }
            I::UnarchiveClient => {
                if let Some(client) = self.client() {
                    let request = Request::Unarchive(client.id, client.revision);
                    self.run(request, cx);
                }
            }
            I::Confirm(accepted) => {
                if let Some(confirm) = self.confirm.take()
                    && accepted
                {
                    self.run(confirm.request(), cx);
                }
            }
            I::MoreContacts => self.more_contacts(cx),
            I::SelectContact(id) => {
                if let Some(record) = &mut self.record {
                    choose(&mut record.contacts_grid, id);
                }
            }
            I::NewContact => {
                if let Some(client) = self.client().map(|client| client.id) {
                    self.edit(Target::NewContact { client }, Form::default());
                }
            }
            I::EditContact(id) => self.edit_contact(id),
            I::ArchiveContact(id) => {
                if let Some(contact) = self.contact(id) {
                    let client = contact.client;
                    let request = Request::ArchiveContact(id, contact.revision);
                    let name = contact.name.clone();
                    self.archive(name, Archived::Contact(client, id), request, cx);
                }
            }
            I::Undo(event) => {
                let Some(toast) = self.undo.take() else {
                    return;
                };
                // Undo acts on the record it was shown for, at its revision now.
                let (client, intent) = match toast.action {
                    Archived::Client(client) => (client, I::UnarchiveClient),
                    Archived::Contact(client, id) => (client, I::UnarchiveContact(id)),
                };
                let open = self.client().map(|view| view.id);
                if event == undo::Event::Undo && open == Some(client) {
                    self.act(intent, cx);
                }
            }
            I::UnarchiveContact(id) => {
                if let Some(contact) = self.contact(id) {
                    let request = Request::UnarchiveContact(id, contact.revision);
                    self.run(request, cx);
                }
            }
            I::MoreHistory => self.more_history(cx),
            I::SelectEntry(id) => {
                if let Some(record) = &mut self.record {
                    choose(&mut record.history_grid, id);
                }
            }
            I::NewHistory(kind) => {
                if let Some(client) = self.client().map(|client| client.id) {
                    let form = Form::default().with(FieldId::HistoryKind, history_code(kind));
                    self.edit(Target::NewEntry { client }, form);
                }
            }
            I::EditHistory(id) => self.edit_history(id, cx.language),
            I::ToggleDone(id) => self.toggle_done(id, cx),
            I::AddChannel(list) => self.change(|form| form.add_channel(list)),
            I::SetPrimary(list, index) => self.change(|form| form.set_primary(list, index)),
            I::RemoveChannel(list, index) => {
                self.change(|form| form.remove_channel(list, index));
            }
            I::ChoosePm => {
                self.picker.open();
                self.search_contacts(cx);
            }
            I::Pick(event) => self.pick(event, cx),
            I::ClearPm => {
                self.change(|form| form.text_mut(FieldId::ClientPmContact).clear());
                if let Some(editor) = &mut self.editor {
                    editor.pm_name = None;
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

    /// Sends the draft once. A conflict has to be resolved first.
    pub fn write(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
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
        if !editor.target.is_new() && !editor.is_dirty() {
            cx.leave_editor();
            return;
        }
        if let Some(request) = editor.submit(cx.language) {
            let tag = cx.tags.next(SAVE);
            editor.pending = Some(tag);
            cx.send(Command::Clients(tag, request));
        }
    }

    /// Opens the empty form of New, as the button and Ctrl+N do.
    pub fn start_new(&mut self, kind: PartyKind) {
        let form = Form::default().with(FieldId::ClientKind, kind_code(kind));
        self.edit(Target::NewClient, form);
    }

    fn open(&mut self, id: ClientId) {
        self.record = Some(Record::new(id));
        self.failure = None;
        self.action = None;
    }

    fn edit(&mut self, target: Target, form: Form) {
        self.failure = None;
        self.editor = Some(Editor::new(target, form));
    }

    /// A record holding a code this version does not know is read-only.
    fn edit_client(&mut self, language: Language) {
        let Some(client) = self.client().filter(|client| !needs_review(client)) else {
            return;
        };
        let target = Target::Client {
            id: client.id,
            revision: client.revision,
        };
        let form = Form::client(client, language);
        let pm_name = client
            .pm_contact
            .and_then(|id| self.contact(id).map(|contact| contact.name.clone()));
        self.edit(target, form);
        if let Some(editor) = &mut self.editor {
            editor.pm_name = pm_name;
        }
    }

    fn contact(&self, id: ContactId) -> Option<&ContactView> {
        self.record.as_ref()?.contact_view(id)
    }

    fn entry(&self, id: HistoryEntryId) -> Option<&HistoryEntryView> {
        self.record.as_ref()?.entry_view(id)
    }

    fn edit_contact(&mut self, id: ContactId) {
        let Some(contact) = self.contact(id) else {
            return;
        };
        let target = Target::Contact {
            id,
            revision: contact.revision,
        };
        let form = Form::contact(contact);
        self.edit(target, form);
    }

    fn edit_history(&mut self, id: HistoryEntryId, language: Language) {
        let Some(entry) = self.entry(id).filter(|entry| !entry.kind.needs_review) else {
            return;
        };
        let target = Target::Entry {
            client: entry.client,
            id,
            revision: entry.revision,
        };
        let form = Form::history(entry, language);
        self.edit(target, form);
    }

    fn ask(&mut self, confirm: impl FnOnce(&ClientView) -> Confirm) {
        if let Some(client) = self.client() {
            self.confirm = Some(confirm(client));
            self.focus_confirm = true;
        }
    }

    /// Archives at once; the toast of a successful archive offers Undo.
    fn archive(&mut self, name: String, archived: Archived, request: Request, cx: &mut Context) {
        if self.action.is_some() {
            return;
        }
        self.undo = None;
        let text = cx.texts.tr_args("shell.undo.archived", &[("name", &name)]);
        self.archiving = Some((text, archived));
        self.run(request, cx);
    }

    /// One action at a time.
    fn run(&mut self, request: Request, cx: &mut Context) {
        if self.action.is_some() {
            return;
        }
        let tag = cx.tags.next(ACTION);
        self.action = Some(tag);
        self.failure = None;
        cx.send(Command::Clients(tag, request));
    }

    fn toggle_done(&mut self, id: HistoryEntryId, cx: &mut Context) {
        let Some(entry) = self.entry(id) else {
            return;
        };
        let patch = HistoryPatch {
            done: Some(entry.done_at.is_none()),
            ..HistoryPatch::default()
        };
        let request = Request::UpdateHistory(id, entry.revision, Box::new(patch));
        self.run(request, cx);
    }

    fn change(&mut self, change: impl FnOnce(&mut Form)) {
        if let Some(editor) = &mut self.editor {
            change(editor.draft.value_mut());
        }
    }

    fn more_contacts(&mut self, cx: &mut Context) {
        let Some(record) = &mut self.record else {
            return;
        };
        if let Some((tag, cursor)) = record.contacts.more(cx.tags, CONTACTS) {
            let request = Request::Contacts(contacts_query(record.id), after(cursor));
            cx.send(Command::Clients(tag, request));
        }
    }

    fn more_history(&mut self, cx: &mut Context) {
        let Some(record) = &mut self.record else {
            return;
        };
        if let Some((tag, cursor)) = record.history.more(cx.tags, HISTORY) {
            let request = Request::History(history_query(record.id), after(cursor));
            cx.send(Command::Clients(tag, request));
        }
    }

    /// The query of the picker: the active contacts of the edited client.
    fn choices_query(&self) -> Option<ContactQuery> {
        match self.editor.as_ref()?.target {
            Target::Client { id, .. } => Some(ContactQuery {
                client: id,
                archived: ArchivedFilter::Active,
            }),
            _ => None,
        }
    }

    fn search_contacts(&mut self, cx: &mut Context) {
        if let Some(query) = self.choices_query() {
            let filtered = !self.picker.search.is_empty();
            let tag = self.picker.choices.refresh(cx.tags, CHOICES, filtered);
            let request = Request::Choices(query, PageRequest::default());
            cx.send(Command::Clients(tag, request));
        }
    }

    fn pick(&mut self, event: PickerEvent<ContactId>, cx: &mut Context) {
        match event {
            PickerEvent::Search => self.search_contacts(cx),
            PickerEvent::More => {
                let Some(query) = self.choices_query() else {
                    return;
                };
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, CHOICES) {
                    cx.send(Command::Clients(
                        tag,
                        Request::Choices(query, after(cursor)),
                    ));
                } else {
                    self.search_contacts(cx);
                }
            }
            PickerEvent::Create => {}
            PickerEvent::Chosen(id) => {
                let chosen = self.picker.choices.rows().iter().find(|c| c.id == id);
                let name = chosen.map(|choice| choice.name.clone());
                self.change(|form| {
                    *form.text_mut(FieldId::ClientPmContact) = id.0.to_string();
                });
                if let Some(editor) = &mut self.editor {
                    editor.pm_name = name;
                }
            }
        }
    }

    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                if self.list.accept(tag, page_of_clients(result)) {
                    self.grid.follow(&self.list, |client| client.id);
                }
            }
            RECORD => {
                if let Some(record) = &mut self.record {
                    record.client.accept(tag, client_of(result));
                }
            }
            CONTACTS => {
                if let Some(record) = &mut self.record
                    && record.contacts.accept(tag, page_of_contacts(result))
                {
                    record
                        .contacts_grid
                        .follow(&record.contacts, |contact| contact.id);
                }
            }
            HISTORY => {
                if let Some(record) = &mut self.record
                    && record.history.accept(tag, page_of_history(result))
                {
                    record
                        .history_grid
                        .follow(&record.history, |entry| entry.id);
                }
            }
            CHOICES => {
                let search = self.picker.search.to_lowercase();
                let page = page_of_contacts(result).map(|page| choices(page, &search));
                self.picker.choices.accept(tag, page);
            }
            SAVE => self.saved(tag, result),
            CURRENT => self.current(tag, result),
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
                if let Reply::Client(view) = &reply
                    && self.record.as_ref().is_none_or(|r| r.id != view.id)
                {
                    self.open(view.id);
                }
                if let Some(record) = &mut self.record {
                    record.invalidate();
                }
            }
            Err(failure) => {
                let error = match failure {
                    Failure::Backend(error) => error,
                    Failure::BackendUnavailable => BackendError::Storage,
                };
                editor.draft.save_failed(error);
                editor.focus_error();
                if error == BackendError::Conflict && !editor.target.is_new() {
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
        let target = editor.target;
        let Some(conflict) = &mut editor.conflict else {
            return;
        };
        if conflict.pending.is_some() || conflict.current.is_some() || conflict.failure.is_some() {
            return;
        }
        let request = match target {
            Target::Client { id, .. } => Request::Client(id),
            Target::Contact { id, .. } => Request::Contact(id),
            Target::Entry { client, id, .. } => Request::HistoryEntry(client, id),
            Target::NewClient | Target::NewContact { .. } | Target::NewEntry { .. } => return,
        };
        let tag = cx.tags.next(CURRENT);
        conflict.pending = Some(tag);
        conflict.language = Some(cx.language);
        cx.send(Command::Clients(tag, request));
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
        match result {
            Ok(Reply::Client(view)) => {
                conflict.current = Some((Form::client(&view, language), view.revision));
            }
            Ok(Reply::Contact(view)) => {
                conflict.current = Some((Form::contact(&view), view.revision));
            }
            Ok(Reply::Entry(view)) => {
                conflict.current = Some((Form::history(&view, language), view.revision));
            }
            Ok(_) => conflict.failure = Some(Failure::BackendUnavailable),
            Err(failure) => conflict.failure = Some(failure),
        }
    }

    fn acted(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.action != Some(tag) {
            return;
        }
        self.action = None;
        let archived = self.archiving.take();
        if result.is_ok()
            && let Some((text, archived)) = archived
        {
            self.undo = Some(undo::Toast::new(text, archived));
        }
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
        self.picker = Picker::default();
        self.confirm = None;
        self.action = None;
        self.archiving = None;
        self.undo = None;
        self.failure = None;
        if let Some(editor) = &mut self.editor {
            editor.pending = None;
            editor.conflict = None;
            editor.draft.save_failed(BackendError::Cancelled);
        }
    }
}

/// The grid is single-select, which refuses nothing.
fn choose<I: Ord + Clone>(grid: &mut ListGrid<I>, id: I) {
    grid.set_cursor(Some(id.clone()));
    let _ = grid.select(id);
}

fn after(cursor: wl_backend_api::Cursor) -> PageRequest {
    PageRequest {
        cursor: Some(cursor),
        ..PageRequest::default()
    }
}

/// Archived contacts stay listed, to be read and unarchived.
fn contacts_query(client: ClientId) -> ContactQuery {
    ContactQuery {
        client,
        archived: ArchivedFilter::All,
    }
}

fn history_query(client: ClientId) -> HistoryQuery {
    HistoryQuery {
        client,
        open_follow_ups_only: false,
    }
}

pub fn needs_review(client: &ClientView) -> bool {
    client.kind.needs_review
        || client.locale.as_ref().is_some_and(|c| c.needs_review)
        || client
            .invoice_period
            .as_ref()
            .is_some_and(|c| c.needs_review)
        || client
            .minimum_fee
            .as_ref()
            .is_some_and(|f| f.scope.needs_review)
}

pub fn kind_code(kind: PartyKind) -> &'static str {
    match kind {
        PartyKind::Client => "client",
        PartyKind::Prospect => "prospect",
    }
}

fn history_code(kind: HistoryKind) -> &'static str {
    match kind {
        HistoryKind::Note => "note",
        HistoryKind::FollowUp => "follow_up",
    }
}

/// The contract has no contact search, so the picker narrows each page by name.
fn choices(
    page: wl_backend_api::Page<ContactView>,
    search: &str,
) -> wl_backend_api::Page<Choice<ContactId>> {
    let choice = |contact: ContactView| {
        let primary = contact.emails.iter().find(|email| email.primary);
        let detail = primary.map(|email| email.value.clone()).or(contact.role);
        Choice {
            id: contact.id,
            detail: detail.unwrap_or_default(),
            name: contact.name,
        }
    };
    let rows = page.rows.into_iter();
    let found = rows.filter(|contact| contact.name.to_lowercase().contains(search));
    wl_backend_api::Page {
        rows: found.map(choice).collect(),
        next: page.next,
        total: None,
    }
}

type Listed<T> = Result<wl_backend_api::Page<T>, Failure>;

fn page_of_clients(result: Result<Reply, Failure>) -> Listed<ClientRow> {
    match result? {
        Reply::Clients(page) => Ok(page),
        _ => Err(Failure::BackendUnavailable),
    }
}

fn page_of_contacts(result: Result<Reply, Failure>) -> Listed<ContactView> {
    match result? {
        Reply::Contacts(page) => Ok(page),
        _ => Err(Failure::BackendUnavailable),
    }
}

fn page_of_history(result: Result<Reply, Failure>) -> Listed<HistoryEntryView> {
    match result? {
        Reply::History(page) => Ok(page),
        _ => Err(Failure::BackendUnavailable),
    }
}

fn client_of(result: Result<Reply, Failure>) -> Result<ClientView, Failure> {
    match result? {
        Reply::Client(view) => Ok(*view),
        _ => Err(Failure::BackendUnavailable),
    }
}
