//! Legal document numbering (V32, FR-12, FR-13): the sequences, the built-in
//! defaults not yet created, and their owner-only changes. Every example and
//! number is the one the backend wrote.

// <!-- CANON GAP: V32 lists "Document numbering" as one text field; a
// sequence has a kind, client, prefix, suffix, width, reset and counter, so it
// is drawn as a grid with its own editor. -->

use eframe::egui;
use wl_backend_api::{
    BackendError, ClientId, ColumnId, CrmBackend, Cursor, DocumentKind, FieldReason,
    FinanceBackend, FinanceSettingsAdmin, NumberingId, NumberingInput, NumberingState,
    NumberingView, Page, ResetPeriod, RuleViolation,
};

use crate::features::Context;
use crate::features::catalog::worker::Clients;
use crate::forms::flow::failed;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, GridRows};
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::paged::PagedList;
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::widgets::state;
use crate::widgets::status::Tone;
use crate::worker::{Command, RequestTag};

use super::model::{Spec, column_infos, grid_core};
use super::view::{action_row, save_key, state_text};

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    List,
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    Write(Write),
}

/// One owner-only change, at the revision last read.
#[derive(Debug, Clone)]
pub enum Write {
    Define(NumberingInput),
    Update(NumberingId, i64, NumberingInput),
    Archive(NumberingId, i64),
    SetNext {
        id: NumberingId,
        revision: i64,
        period: String,
        next_value: u64,
    },
}

/// What a sequence is selected and keyed by. The backend gives a sequence an
/// identifier once it exists; a built-in default not yet created has none, and
/// is the only default of its document kind (OQ-29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Sequence(NumberingId),
    /// The default of a document kind, which no sequence has replaced yet.
    Default(u8),
}

fn key_of(view: &NumberingView) -> Key {
    match view.id {
        Some(id) => Key::Sequence(id),
        None => Key::Default(match view.kind {
            DocumentKind::Invoice => 0,
            DocumentKind::CreditNote => 1,
        }),
    }
}

/// The columns of the sequences; their widths sum to 748pt, inside the 750pt of
/// the minimum window. The status column holds the longest cell text ("Non
/// ancora creata") and the headers that sort keep room for their arrow.
const COLUMNS: [Spec; 8] = [
    ("document", "settings.numbering.column.document", 72, false),
    ("client", "settings.numbering.column.client", 64, false),
    ("example", "settings.numbering.column.example", 98, false),
    ("reset", "settings.numbering.column.reset", 84, false),
    ("period", "settings.numbering.column.period", 96, false),
    (
        "next_value",
        "settings.numbering.column.next_value",
        100,
        true,
    ),
    ("last", "settings.numbering.column.last", 92, false),
    ("status", "settings.numbering.column.status", 142, false),
];

/// The state of the grid of the sequences.
pub struct SequenceGrid(pub(super) GridCore<Key>);

impl Default for SequenceGrid {
    fn default() -> Self {
        Self(grid_core(&COLUMNS, SelectionMode::Single))
    }
}

/// A sequence with the name of its client.
pub struct Listed {
    pub view: NumberingView,
    pub client: Option<String>,
}

/// What the backend answered.
pub enum Reply {
    List(Vec<Listed>),
    /// Clients as identifier, name and code.
    Clients(Page<(ClientId, String, String)>),
    Written,
}

pub fn handle(
    backend: &(impl FinanceBackend + CrmBackend),
    owner: &impl FinanceSettingsAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::List => {
            let mut rows = Vec::new();
            for view in backend.list_numbering()? {
                let client = view.client.map(|id| backend.name_of(id)).transpose()?;
                rows.push(Listed { view, client });
            }
            Reply::List(rows)
        }
        Request::Clients { search, cursor } => Reply::Clients(backend.search(&search, cursor)?),
        Request::Write(write) => {
            match write {
                Write::Define(input) => owner.define_numbering(&input)?,
                Write::Update(id, revision, input) => {
                    owner.update_numbering(id, revision, &input)?
                }
                Write::Archive(id, revision) => owner.archive_numbering(id, revision)?,
                Write::SetNext {
                    id,
                    revision,
                    period,
                    next_value,
                } => owner.set_next_number(id, revision, &period, next_value)?,
            };
            Reply::Written
        }
    })
}

const LIST: &str = "numbering_list";
const CLIENTS: &str = "numbering_clients";
const WRITE: &str = "numbering_write";

/// The digits of a new sequence; the backend accepts 1 to 12.
const NEW_DIGITS: &str = "4";

/// The fields of the two forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Prefix,
    Digits,
    Next,
}

/// The entries of a sequence: its format, or the next value of its period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    Format {
        /// The sequence changed, at the revision read; none defines one.
        target: Option<(NumberingId, i64)>,
        kind: DocumentKind,
        client: Option<(ClientId, String)>,
        prefix: String,
        suffix: String,
        digits: String,
        reset: ResetPeriod,
    },
    Next {
        id: NumberingId,
        revision: i64,
        kind: DocumentKind,
        client: Option<String>,
        period: String,
        current: u64,
        value: String,
    },
}

pub struct Editor {
    pub form: Form,
    baseline: Form,
    /// The field a refusal belongs to, and why it was refused.
    pub refusal: Option<(Slot, Refusal)>,
    focus: Option<Slot>,
    /// The sequence changed elsewhere (C53).
    pub stale: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Refusal {
    Entry(FieldReason),
    Rule(Failure),
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Retry,
    New,
    Edit(Key),
    SetNext(Key),
    Archive(Key),
    Confirm(bool),
    ChooseClient,
    AllClients,
    Picker(PickerEvent<ClientId>),
    Save,
    Keep,
    Reload,
    Cancel,
}

/// The archive waiting for the C51 confirmation.
struct Archiving {
    write: Write,
    focus_cancel: bool,
}

#[derive(Default)]
pub struct Model {
    pub list: PagedList<Listed>,
    pub(super) core: SequenceGrid,
    pub editor: Option<Editor>,
    pub picker: Picker<ClientId>,
    offered: Vec<(ClientId, String)>,
    archiving: Option<Archiving>,
    pending: Option<RequestTag>,
    pub failure: Option<Failure>,
}

impl Editor {
    fn open(form: Form) -> Self {
        Self {
            baseline: form.clone(),
            form,
            refusal: None,
            focus: None,
            stale: false,
        }
    }

    fn refuse(&mut self, slot: Slot, refusal: Refusal) {
        self.refusal = Some((slot, refusal));
        self.focus = Some(slot);
    }

    /// The write of the entries, or the field that cannot be read.
    fn write(&self) -> Result<Write, (Slot, FieldReason)> {
        match &self.form {
            Form::Format {
                target,
                kind,
                client,
                prefix,
                suffix,
                digits,
                reset,
            } => {
                let input = NumberingInput {
                    kind: *kind,
                    client: client.as_ref().map(|(id, _)| *id),
                    prefix: prefix.clone(),
                    suffix: suffix.clone(),
                    min_digits: whole(digits).map_err(|reason| (Slot::Digits, reason))?,
                    reset: *reset,
                };
                Ok(match *target {
                    Some((id, revision)) => Write::Update(id, revision, input),
                    None => Write::Define(input),
                })
            }
            Form::Next {
                id,
                revision,
                period,
                value,
                ..
            } => Ok(Write::SetNext {
                id: *id,
                revision: *revision,
                period: period.clone(),
                next_value: whole(value).map_err(|reason| (Slot::Next, reason))?,
            }),
        }
    }

    /// The revision of the sequence as now listed.
    fn follow(&mut self, rows: &[Listed]) {
        let (id, revision) = match &mut self.form {
            Form::Format {
                target: Some((id, revision)),
                ..
            } => (*id, revision),
            Form::Next { id, revision, .. } => (*id, revision),
            Form::Format { target: None, .. } => return,
        };
        let found = rows.iter().find(|row| row.view.id == Some(id));
        if let Some(listed) = found.and_then(|row| row.view.revision) {
            *revision = listed;
        }
    }
}

fn whole<T: std::str::FromStr>(text: &str) -> Result<T, FieldReason> {
    match text.trim() {
        "" => Err(FieldReason::Required),
        text => text.parse().map_err(|_| FieldReason::Malformed),
    }
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let result = result.and_then(|reply| match reply {
                    Reply::List(rows) => Ok(Page {
                        rows,
                        next: None,
                        total: None,
                    }),
                    _ => Err(wrong),
                });
                let arrived = result.is_ok();
                if self.list.accept(tag, result) {
                    self.listed(arrived);
                    if let Some(editor) = &mut self.editor {
                        editor.follow(self.list.rows());
                    }
                }
            }
            CLIENTS => {
                let mut found = Vec::new();
                let result = result.and_then(|reply| match reply {
                    Reply::Clients(page) => Ok(Page {
                        rows: page
                            .rows
                            .into_iter()
                            .map(|(id, name, detail)| {
                                found.push((id, name.clone()));
                                Choice { id, name, detail }
                            })
                            .collect(),
                        next: page.next,
                        total: None,
                    }),
                    _ => Err(wrong),
                });
                if self.picker.choices.accept(tag, result) {
                    self.offered.extend(found);
                }
            }
            WRITE => self.apply_write(tag, result),
            _ => {}
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.pending != Some(tag) {
            return;
        }
        self.pending = None;
        let failure = match result {
            Ok(Reply::Written) => {
                self.editor = None;
                self.reload();
                return;
            }
            Ok(_) => Failure::BackendUnavailable,
            Err(failure) => failure,
        };
        let conflict = failure == Failure::Backend(BackendError::Conflict);
        if conflict {
            self.reload();
        }
        let Some(editor) = &mut self.editor else {
            self.failure = Some(failure);
            return;
        };
        let slot = match failure {
            Failure::Backend(BackendError::Rule(
                RuleViolation::SequenceOverlap | RuleViolation::SequenceFormat,
            )) => Some(Slot::Prefix),
            Failure::Backend(BackendError::Rule(RuleViolation::NextValueUsed)) => Some(Slot::Next),
            _ => None,
        };
        match slot {
            Some(slot) => editor.refuse(slot, Refusal::Rule(failure)),
            None if conflict => editor.stale = true,
            None => self.failure = Some(failure),
        }
    }

    /// The list is read again; its selection waits for the rows to arrive.
    pub fn reload(&mut self) {
        self.list.invalidate();
        self.core.0.load_pending();
    }

    /// The grid learns which sequences are loaded: a selection or a cursor on a
    /// sequence that is gone ends with it, and none passes to a neighbour
    /// (FR-06).
    fn listed(&mut self, arrived: bool) {
        if arrived {
            let keys: Vec<Key> = self
                .list
                .rows()
                .iter()
                .map(|row| key_of(&row.view))
                .collect();
            self.core.0.loaded(&keys, None);
        } else {
            self.core.0.load_failed();
        }
    }

    /// A sequence changed elsewhere (a number was issued): the list is read
    /// again. Drops what was read; keeps what was typed and every pending write.
    pub fn refresh(&mut self) {
        self.reload();
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate(&mut self) {
        self.reload();
        self.archiving = None;
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }

    pub fn is_dirty(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| editor.form != editor.baseline)
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn close(&mut self) {
        self.editor = None;
        self.failure = None;
    }

    fn load(&mut self, cx: &mut Context) {
        if self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, false);
            cx.send(Command::Numbering(tag, Request::List));
        }
    }

    fn search(&mut self, cx: &mut Context, more: Option<(RequestTag, Cursor)>) {
        let search = self.picker.search.clone();
        let (tag, cursor) = match more {
            Some((tag, cursor)) => (tag, Some(cursor)),
            None => {
                self.offered.clear();
                let filtered = !search.is_empty();
                (
                    self.picker.choices.refresh(cx.tags, CLIENTS, filtered),
                    None,
                )
            }
        };
        cx.send(Command::Numbering(tag, Request::Clients { search, cursor }));
    }

    fn send(&mut self, write: Write, cx: &mut Context) {
        if self.pending.is_some() {
            return;
        }
        let tag = cx.tags.next(WRITE);
        self.pending = Some(tag);
        self.failure = None;
        cx.send(Command::Numbering(tag, Request::Write(write)));
    }

    pub fn save(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.stale {
            return;
        }
        editor.refusal = None;
        match editor.write() {
            Ok(write) => self.send(write, cx),
            Err((slot, reason)) => editor.refuse(slot, Refusal::Entry(reason)),
        }
    }

    fn by_key(&self, key: Key) -> Option<&Listed> {
        self.list.rows().iter().find(|row| key_of(&row.view) == key)
    }

    /// The selected sequence, if it is loaded.
    fn selected(&self) -> Option<&Listed> {
        let key = self.core.0.selection().ids().next()?;
        self.by_key(*key)
    }

    fn start_format(&mut self, key: Option<Key>) {
        let form = match key.map(|key| self.by_key(key)) {
            None => Form::Format {
                target: None,
                kind: DocumentKind::Invoice,
                client: None,
                prefix: String::new(),
                suffix: String::new(),
                digits: NEW_DIGITS.to_owned(),
                reset: ResetPeriod::Yearly,
            },
            // An archived sequence is read only.
            Some(Some(row)) if row.view.state == NumberingState::Archived => return,
            Some(Some(row)) => {
                let view = &row.view;
                Form::Format {
                    target: view.id.zip(view.revision),
                    kind: view.kind,
                    client: view.client.zip(row.client.clone()),
                    prefix: view.prefix.clone(),
                    suffix: view.suffix.clone(),
                    digits: view.min_digits.to_string(),
                    reset: view.reset,
                }
            }
            Some(None) => return,
        };
        self.failure = None;
        self.editor = Some(Editor::open(form));
    }

    fn start_next(&mut self, key: Key) {
        let Some(row) = self.by_key(key) else {
            return;
        };
        let view = &row.view;
        let (Some(id), Some(revision), Some(counter)) =
            (view.id, view.revision, view.counters.first())
        else {
            return;
        };
        let form = Form::Next {
            id,
            revision,
            kind: view.kind,
            client: row.client.clone(),
            period: counter.period.clone(),
            current: counter.next_value,
            value: String::new(),
        };
        self.failure = None;
        self.editor = Some(Editor::open(form));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Retry => self.reload(),
            Intent::New => self.start_format(None),
            Intent::Edit(key) => self.start_format(Some(key)),
            Intent::SetNext(key) => self.start_next(key),
            Intent::Archive(key) => {
                let sequence = self.by_key(key).map(|row| &row.view);
                if let Some((id, revision)) = sequence.and_then(|v| v.id.zip(v.revision)) {
                    self.archiving = Some(Archiving {
                        write: Write::Archive(id, revision),
                        focus_cancel: true,
                    });
                }
            }
            Intent::Confirm(accepted) => {
                if let Some(archiving) = self.archiving.take()
                    && accepted
                {
                    self.send(archiving.write, cx);
                }
            }
            Intent::ChooseClient => {
                self.picker.open();
                self.search(cx, None);
            }
            Intent::AllClients => self.choose(None),
            Intent::Picker(event) => match event {
                PickerEvent::Search => self.search(cx, None),
                PickerEvent::More => {
                    let more = self.picker.choices.more(cx.tags, CLIENTS);
                    if more.is_some() {
                        self.search(cx, more);
                    }
                }
                PickerEvent::Chosen(id) => {
                    let found = self.offered.iter().find(|(offered, _)| *offered == id);
                    let chosen = found.cloned();
                    self.choose(chosen);
                }
                PickerEvent::Create => {}
            },
            Intent::Save => self.save(cx),
            Intent::Keep => {
                if let Some(editor) = &mut self.editor {
                    editor.stale = false;
                }
            }
            Intent::Reload => {
                self.close();
                self.reload();
            }
            Intent::Cancel => cx.leave_editor(),
        }
    }

    fn choose(&mut self, chosen: Option<(ClientId, String)>) {
        if let Some(Editor {
            form: Form::Format { client, .. },
            ..
        }) = &mut self.editor
        {
            *client = chosen;
        }
    }

    /// Draws the list, or the open form in its place, and acts on it.
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let state = (self.is_dirty(), self.is_saving(), self.failure);
        let mut intent = match &mut self.editor {
            Some(editor) => editor_page(ui, editor, state, texts),
            None => {
                ui.strong(texts.tr("settings.numbering.title"));
                let intent = list_view(ui, self, texts);
                if let Some(failure) = self.failure {
                    failed(ui, failure, texts);
                }
                intent
            }
        };
        let title = texts.tr("settings.numbering.choose_client");
        if let Some(event) = self.picker.show(ui.ctx(), title, None, texts) {
            intent = Some(Intent::Picker(event));
        }
        if let Some(archiving) = &mut self.archiving {
            let body = [texts.tr("settings.numbering.archive_body")];
            let dialog = Confirmation {
                id: "numbering-archive",
                title: texts.tr("settings.numbering.archive_title"),
                consequences: &body,
                accept: texts.tr("settings.numbering.archive_accept"),
                role: ActionRole::Destructive,
            };
            let focus = &mut archiving.focus_cancel;
            if let Some(accepted) = dialog::show(ui.ctx(), &dialog, focus, texts) {
                intent = Some(Intent::Confirm(accepted));
            }
        }
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }
}

fn kind_name(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Invoice => "settings.numbering.kind.invoice",
        DocumentKind::CreditNote => "settings.numbering.kind.credit_note",
    }
}

const RESETS: [(ResetPeriod, &str); 3] = [
    (ResetPeriod::Never, "settings.numbering.reset.never"),
    (ResetPeriod::Yearly, "settings.numbering.reset.yearly"),
    (ResetPeriod::Monthly, "settings.numbering.reset.monthly"),
];

fn reset_name(reset: ResetPeriod) -> &'static str {
    match reset {
        ResetPeriod::Never => RESETS[0].1,
        ResetPeriod::Yearly => RESETS[1].1,
        ResetPeriod::Monthly => RESETS[2].1,
    }
}

/// The counter of a sequence that never resets has no period of its own.
fn period_name(period: &str, texts: &'static Catalog) -> String {
    match period {
        "-" => texts.tr("settings.numbering.period.all").to_owned(),
        period => period.to_owned(),
    }
}

fn state_of(state: NumberingState) -> (Tone, &'static str) {
    match state {
        NumberingState::DefaultNotCreated => {
            (Tone::Neutral, "settings.numbering.state.not_created")
        }
        NumberingState::Active => (Tone::Neutral, "settings.numbering.state.active"),
        NumberingState::Archived => (Tone::Warning, "settings.numbering.state.archived"),
    }
}

fn list_view(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    let selected = model
        .selected()
        .map(|listed| (key_of(&listed.view), listed.view.state));
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("settings.numbering.new")).clicked() {
            intent = Some(Intent::New);
        }
        // The single-record actions are drawn without a selection, disabled.
        let state = selected.map(|(_, state)| state);
        let key = selected.map(|(key, _)| key);
        let edit = egui::Button::new(texts.tr("settings.numbering.edit"));
        let editable = state.is_some_and(|state| state != NumberingState::Archived);
        if ui.add_enabled(editable, edit).clicked() {
            intent = key.map(Intent::Edit);
        }
        let active = state == Some(NumberingState::Active);
        let set_next = egui::Button::new(texts.tr("settings.numbering.set_next"));
        if ui.add_enabled(active, set_next).clicked() {
            intent = key.map(Intent::SetNext);
        }
        let archive = texts.tr("settings.numbering.archive");
        if button::add(ui, ActionRole::Destructive, active, archive).clicked() {
            intent = key.map(Intent::Archive);
        }
    });
    if let Some(panel) = model.list.panel() {
        let action = state::show(ui, panel, None, texts);
        return action.map(|_| Intent::Retry).or(intent);
    }
    table(ui, model, texts).or(intent)
}

/// The loaded sequences as the grid reads them.
struct Rows<'a> {
    rows: &'a [Listed],
    texts: &'static Catalog,
}

impl GridRows<Key> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> Key {
        key_of(&self.rows[index].view)
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (listed, texts) = (&self.rows[index], self.texts);
        let view = &listed.view;
        // Only the current period has a counter; a default has none yet.
        let none = || "—".to_owned();
        let counter = view.counters.first();
        let all = texts.tr("settings.numbering.all_clients");
        match column.as_str() {
            "document" => Cell::text(texts.tr(kind_name(view.kind))),
            "client" => Cell::text(listed.client.clone().unwrap_or_else(|| all.to_owned())),
            "example" => Cell::text(view.example.as_str()),
            "reset" => Cell::text(texts.tr(reset_name(view.reset))),
            "period" => Cell::text(counter.map_or_else(none, |c| period_name(&c.period, texts))),
            "next_value" => Cell::text(counter.map_or_else(none, |c| c.next_value.to_string())),
            "last" => Cell::text(
                counter
                    .and_then(|c| c.last_number.clone())
                    .unwrap_or_else(none),
            ),
            _ => {
                let (tone, status) = state_of(view.state);
                Cell::status(tone, texts.tr(status))
            }
        }
    }
}

/// The sequences on the grid core. Every sequence is read at once, so there is
/// no later page; Enter and a double click edit the format of a sequence.
fn table(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let columns = column_infos(&COLUMNS, texts);
    let rows = Rows {
        rows: model.list.rows(),
        texts,
    };
    let spec = CoreSpec {
        id_salt: "numbering-sequences",
        columns: &columns,
        label: texts.tr("settings.numbering.title"),
        has_more: false,
        loading: false,
        texts,
    };
    let actions = core_view::show(ui, &mut model.core.0, &rows, &spec);
    actions.into_iter().find_map(|action| match action {
        CoreAction::Open(key) => Some(Intent::Edit(key)),
        // A click selects inside the core; nothing is paged.
        CoreAction::Selected(_) | CoreAction::More => None,
    })
}

/// An input with its refusal below it: a field reason, or the sentence of the
/// rule the backend named (C30).
fn input(
    ui: &mut egui::Ui,
    editor_refusal: Option<(Slot, Refusal)>,
    focus: &mut Option<Slot>,
    (slot, label, required): (Slot, &str, bool),
    value: &mut String,
    texts: &'static Catalog,
) {
    let label = if required {
        texts.tr_args("shell.field.required", &[("label", label)])
    } else {
        label.to_owned()
    };
    let caption = form::caption(ui, &label);
    let response = ui
        .add(crate::widgets::form::line(value))
        .labelled_by(caption.id);
    if *focus == Some(slot) {
        *focus = None;
        response.request_focus();
    }
    match editor_refusal.filter(|(refused, _)| *refused == slot) {
        Some((_, Refusal::Entry(reason))) => form::validation(ui, reason, texts),
        Some((_, Refusal::Rule(failure))) => {
            let text = failure.detail(texts).unwrap_or(failure.message(texts));
            let color = ui.visuals().error_fg_color;
            ui.colored_label(color, format!("⚠ {text}"));
        }
        None => {}
    }
    ui.add_space(FIELD_GAP);
}

/// The open form in the fixed frame of `form::editor`: the fields, the failure
/// and the comparison scroll above the bar.
fn editor_page(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    (dirty, saving, failure): (bool, bool, Option<Failure>),
    texts: &'static Catalog,
) -> Option<Intent> {
    let stale = editor.stale;
    let body = |ui: &mut egui::Ui| {
        ui.strong(texts.tr("settings.numbering.title"));
        form_view(ui, editor, failure, texts)
    };
    let bar = |ui: &mut egui::Ui| bar(ui, (dirty, stale, saving), texts);
    let id = egui::Id::new("settings-numbering-editor");
    let (body, bar) = form::editor(ui, id, body, bar);
    bar.or(body)
}

fn form_view(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    failure: Option<Failure>,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    let refusal = editor.refusal;
    let focus = &mut editor.focus;
    let all = texts.tr("settings.numbering.all_clients");
    match &mut editor.form {
        Form::Format {
            target,
            kind,
            client,
            prefix,
            suffix,
            digits,
            reset,
        } => {
            // The kind and the client of a sequence never change.
            let fixed = target.is_some();
            let label = texts.tr("settings.numbering.column.document");
            if fixed {
                form::read_only(ui, label, texts.tr(kind_name(*kind)));
            } else {
                ui.label(label);
                ui.horizontal_wrapped(|ui| {
                    for choice in [DocumentKind::Invoice, DocumentKind::CreditNote] {
                        ui.radio_value(kind, choice, texts.tr(kind_name(choice)));
                    }
                });
            }
            let label = texts.tr("settings.numbering.column.client");
            let name = client.as_ref().map_or(all, |(_, name)| name);
            form::read_only(ui, label, name);
            if !fixed {
                ui.horizontal_wrapped(|ui| {
                    let choose = texts.tr("settings.numbering.choose_client");
                    if ui.button(choose).clicked() {
                        intent = Some(Intent::ChooseClient);
                    }
                    if client.is_some() && ui.button(all).clicked() {
                        intent = Some(Intent::AllClients);
                    }
                });
            }
            for (slot, name, required, value) in [
                (
                    Slot::Prefix,
                    "settings.numbering.field.prefix",
                    false,
                    prefix,
                ),
                (
                    Slot::Digits,
                    "settings.numbering.field.digits",
                    true,
                    digits,
                ),
            ] {
                let label = texts.tr(name);
                input(ui, refusal, focus, (slot, label, required), value, texts);
            }
            let caption = ui.label(texts.tr("settings.numbering.field.suffix"));
            ui.add(crate::widgets::form::line(suffix))
                .labelled_by(caption.id);
            ui.add_space(FIELD_GAP);
            ui.label(texts.tr("settings.numbering.column.reset"));
            ui.horizontal_wrapped(|ui| {
                for (choice, name) in RESETS {
                    ui.radio_value(reset, choice, texts.tr(name));
                }
            });
        }
        Form::Next {
            kind,
            client,
            period,
            current,
            value,
            ..
        } => {
            let label = texts.tr("settings.numbering.column.document");
            form::read_only(ui, label, texts.tr(kind_name(*kind)));
            let label = texts.tr("settings.numbering.column.client");
            form::read_only(ui, label, client.as_deref().unwrap_or(all));
            let label = texts.tr("settings.numbering.column.period");
            form::read_only(ui, label, &period_name(period, texts));
            let label = texts.tr("settings.numbering.column.next_value");
            form::read_only(ui, label, &current.to_string());
            let label = texts.tr("settings.numbering.field.next_value");
            input(ui, refusal, focus, (Slot::Next, label, true), value, texts);
        }
    }
    if let Some(failure) = failure {
        failed(ui, failure, texts);
    }
    if editor.stale {
        intent = conflict::show(ui, &[], texts)
            .and_then(|resolution| match resolution {
                Resolution::KeepDraft => Some(Intent::Keep),
                Resolution::Reload => Some(Intent::Reload),
                Resolution::TakeCurrent(_) => None,
            })
            .or(intent);
    }
    intent
}

/// C31: Save, then Cancel rightmost (AM-13). A sequence changed elsewhere
/// cannot be saved over (C53).
fn bar(
    ui: &mut egui::Ui,
    (dirty, stale, saving): (bool, bool, bool),
    texts: &'static Catalog,
) -> Option<Intent> {
    let shortcut = save_key(ui);
    let chosen = action_row(
        ui,
        |ui| state_text(ui, dirty, saving, texts),
        |ui| {
            let save = texts.tr("settings.numbering.save");
            let save = button::add(ui, ActionRole::Primary, !stale && !saving, save);
            let cancel = ui.button(texts.tr("shell.commit.cancel"));
            let cancel = cancel.clicked().then_some(Intent::Cancel);
            save.clicked().then_some(Intent::Save).or(cancel)
        },
    );
    chosen.or((shortcut && !saving).then_some(Intent::Save))
}

#[cfg(test)]
mod tests {
    use eframe::egui;
    use wl_backend_api::mock::MockBackend;
    use wl_backend_api::*;

    use super::{Model, handle};
    use crate::features::catalog::harness::{Frame, Screen};
    use crate::features::{Context, Feature};
    use crate::worker::Command;

    /// The numbering section on its own.
    #[derive(Default)]
    struct Section(Model);

    impl Feature for Section {
        fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
            self.0.show(ui, cx);
        }

        fn invalidate(&mut self) {
            self.0.invalidate();
        }
    }

    fn id(n: u8) -> NumberingId {
        NumberingId(RecordId::from_bytes([n; 16]))
    }

    fn default_of(kind: DocumentKind, prefix: &str, example: &str) -> NumberingView {
        NumberingView {
            id: None,
            state: NumberingState::DefaultNotCreated,
            kind,
            client: None,
            prefix: prefix.to_owned(),
            suffix: String::new(),
            min_digits: 4,
            reset: ResetPeriod::Yearly,
            counters: Vec::new(),
            example: example.to_owned(),
            revision: None,
        }
    }

    fn active() -> NumberingView {
        NumberingView {
            id: Some(id(1)),
            state: NumberingState::Active,
            counters: vec![NumberCounter {
                period: "2026".to_owned(),
                next_value: 8,
                last_number: Some("2026-0007".to_owned()),
            }],
            revision: Some(3),
            ..default_of(DocumentKind::Invoice, "", "2026-0008")
        }
    }

    struct Desk {
        screen: Screen,
        section: Section,
        backend: MockBackend,
    }

    impl Desk {
        fn new(language: Language, rows: Vec<NumberingView>) -> Self {
            let desk = Self {
                screen: Screen::new(language),
                section: Section::default(),
                backend: MockBackend::new(),
            };
            desk.listing(rows);
            desk
        }

        fn listing(&self, rows: Vec<NumberingView>) {
            let rows: std::result::Result<_, BackendError> = Ok(rows);
            self.backend.queue("list_numbering", rows);
        }

        fn sync(&mut self) -> Frame {
            loop {
                let frame = self.screen.settle(&mut self.section);
                let commands = std::mem::take(&mut self.screen.commands);
                if commands.is_empty() {
                    return frame;
                }
                for command in commands {
                    let Command::Numbering(tag, request) = command else {
                        panic!("only numbering commands");
                    };
                    let reply = handle(&self.backend, &self.backend, request);
                    self.section.0.apply(tag, reply);
                }
            }
        }

        /// Selects the first sequence, as a click on its row does.
        fn select_first(&mut self) -> Frame {
            self.sync();
            let first = self.section.0.list.rows()[0].view.id;
            let key = first.map_or(super::Key::Default(0), super::Key::Sequence);
            self.section
                .0
                .core
                .0
                .select(key)
                .expect("a selectable list");
            self.sync()
        }

        fn press_named(&mut self, name: &str) -> Frame {
            self.sync();
            self.screen.press(&mut self.section, name);
            self.sync()
        }

        fn press(&mut self, context: &'static str) -> Frame {
            let name = self.screen.tr(context);
            self.press_named(&name)
        }

        fn enter(&mut self, name: &str, text: &str) {
            self.sync();
            self.screen.enter(&mut self.section, name, text);
            self.sync();
        }

        fn count(&self, frame: &Frame, context: &'static str) -> usize {
            let word = self.screen.tr(context);
            // The word follows the mark of its tone.
            let marked = |text: &&String| text.ends_with(&word) && !text.contains(", ");
            frame.texts.iter().filter(marked).count()
        }

        fn asked(&self, method: &str) -> Vec<String> {
            let calls = self.backend.calls().into_iter();
            calls
                .filter(|call| call.method == method)
                .map(|call| call.arguments)
                .collect()
        }
    }

    #[test]
    fn default_sequences_are_listed_as_not_yet_created() {
        for language in [Language::It, Language::En] {
            let defaults = vec![
                default_of(DocumentKind::Invoice, "", "2026-0001"),
                default_of(DocumentKind::CreditNote, "NC-", "NC-2026-0001"),
            ];
            let mut desk = Desk::new(language, defaults);
            let frame = desk.sync();
            assert!(
                desk.count(&frame, "settings.numbering.state.not_created") >= 2,
                "{:?}",
                frame.texts
            );
            assert!(frame.shows("NC-2026-0001"), "{:?}", frame.texts);
            assert!(desk.asked("define_numbering").is_empty());
        }
    }

    #[test]
    fn an_overlap_is_shown_at_the_prefix() {
        let mut desk = Desk::new(Language::En, vec![active()]);
        desk.press("settings.numbering.new");
        let prefix = desk.screen.tr("settings.numbering.field.prefix");
        desk.enter(&prefix, "A-");
        let refused = BackendError::Rule(RuleViolation::SequenceOverlap);
        desk.backend
            .queue("define_numbering", Err::<NumberingView, _>(refused));
        let frame = desk.press("settings.numbering.save");
        assert_eq!(frame.focused, prefix);
        assert!(
            frame.shows(&desk.screen.tr("rule.sequence_overlap")),
            "{:?}",
            frame.texts
        );
        let sent = desk.asked("define_numbering");
        assert_eq!(sent.len(), 1, "{sent:?}");
        for part in [
            "kind: Invoice",
            "client: None",
            "prefix: \"A-\"",
            "min_digits: 4",
        ] {
            assert!(sent[0].contains(part), "{sent:?}");
        }
        assert!(desk.section.0.is_dirty());
    }

    #[test]
    fn a_used_next_value_is_shown_at_the_next_value() {
        let mut desk = Desk::new(Language::It, vec![active()]);
        desk.select_first();
        desk.press("settings.numbering.set_next");
        let next = desk.screen.required("settings.numbering.field.next_value");
        desk.enter(&next, "7");
        let refused = BackendError::Rule(RuleViolation::NextValueUsed);
        desk.backend
            .queue("set_next_number", Err::<NumberingView, _>(refused));
        let frame = desk.press("settings.numbering.save");
        assert_eq!(frame.focused, next);
        assert!(
            frame.shows(&desk.screen.tr("rule.next_value_used")),
            "{:?}",
            frame.texts
        );
        let sent = desk.asked("set_next_number");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains(", 3, \"2026\", 7"), "{sent:?}");
    }

    #[test]
    fn archiving_is_confirmed_first() {
        let mut desk = Desk::new(Language::En, vec![active()]);
        desk.select_first();
        desk.press("settings.numbering.archive");
        assert!(desk.asked("archive_numbering").is_empty());
        desk.backend.queue(
            "archive_numbering",
            Ok::<_, BackendError>(NumberingView {
                state: NumberingState::Archived,
                ..active()
            }),
        );
        desk.listing(Vec::new());
        desk.press("settings.numbering.archive_accept");
        assert_eq!(desk.asked("archive_numbering").len(), 1);
        assert_eq!(desk.asked("list_numbering").len(), 2);
    }

    #[test]
    fn refreshing_reads_the_list_again_and_keeps_the_selection_and_the_typed_values() {
        let mut desk = Desk::new(Language::En, vec![active()]);
        desk.select_first();
        let mut commands = Vec::new();
        let mut cx = Context::new(Language::En, &mut desk.screen.tags, &mut commands);
        desk.section
            .0
            .act(super::Intent::Edit(super::Key::Sequence(id(1))), &mut cx);
        let editor = desk.section.0.editor.as_mut().expect("an editor");
        let super::Form::Format { prefix, .. } = &mut editor.form else {
            panic!("a format editor");
        };
        prefix.push_str("X-");

        desk.section.0.refresh();
        assert!(desk.section.0.list.needs_load());
        desk.listing(vec![active()]);
        desk.sync();

        assert_eq!(desk.asked("list_numbering").len(), 2);
        let kept = desk.section.0.core.0.selection();
        assert!(kept.contains(&super::Key::Sequence(id(1))));
        assert!(desk.section.0.is_dirty());
        let editor = desk.section.0.editor.as_ref().expect("the editor stays");
        let super::Form::Format { prefix, .. } = &editor.form else {
            panic!("a format editor");
        };
        assert_eq!(prefix, "X-");
    }

    #[test]
    fn refreshing_drops_the_selection_of_a_row_that_is_gone() {
        let mut desk = Desk::new(Language::En, vec![active()]);
        desk.sync();
        desk.select_first();
        desk.section.0.refresh();
        desk.listing(Vec::new());
        desk.sync();
        assert!(desk.section.0.core.0.selection().is_empty());
    }

    use crate::widgets::grid::view_bar::role_probe::{
        THEMES, assert_destructive, assert_not_destructive, drawn, key,
    };

    impl Desk {
        fn painted(&mut self, dark: bool) -> Vec<eframe::egui::epaint::ClippedShape> {
            let (language, mut commands) = (self.screen.language, Vec::new());
            let (section, tags) = (&mut self.section, &mut self.screen.tags);
            drawn(dark, |ui| {
                let mut cx = Context::new(language, tags, &mut commands);
                section.show(ui, &mut cx);
            })
        }
    }

    #[test]
    fn archiving_a_numbering_is_destructive_and_its_neighbours_are_not() {
        for dark in THEMES {
            let mut desk = Desk::new(Language::En, vec![active()]);
            desk.select_first();
            let shapes = desk.painted(dark);
            let label = |context| desk.screen.tr(context);
            assert_destructive(&shapes, dark, &label("settings.numbering.archive"));
            for neutral in [
                "settings.numbering.new",
                "settings.numbering.edit",
                "settings.numbering.set_next",
            ] {
                assert_not_destructive(&shapes, dark, &label(neutral));
            }
        }
    }

    #[test]
    fn the_archive_dialog_accepts_destructively_and_neither_enter_nor_escape_writes() {
        for dark in THEMES {
            let mut desk = Desk::new(Language::En, vec![active()]);
            desk.select_first();
            desk.press("settings.numbering.archive");
            let cancel = desk.screen.tr("policy.confirm.cancel");
            assert_eq!(desk.sync().focused, cancel);
            let shapes = desk.painted(dark);
            let accept = desk.screen.tr("settings.numbering.archive_accept");
            assert_destructive(&shapes, dark, &accept);
            for pressed in [eframe::egui::Key::Enter, eframe::egui::Key::Escape] {
                desk.screen.frame(&mut desk.section, vec![key(pressed)]);
                desk.sync();
            }
            assert!(desk.asked("archive_numbering").is_empty());
        }
    }
}
