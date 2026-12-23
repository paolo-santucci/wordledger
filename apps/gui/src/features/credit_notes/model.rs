//! What the credit notes module has loaded and what is typed. Views return
//! intents; the model turns them into tagged requests and applies only the
//! latest replies.

use wl_backend_api::{
    BackendError, ClientId, ColumnId, CreditLineInput, CreditNoteId, CreditNotePatch, CreditScope,
    CreditScopeView, DocumentStatus, DocumentType, FieldError, FieldId, FieldReason,
    IdempotencyKey, InvoiceDetail, InvoiceId, InvoiceLineId, Language, NewCreditNoteDraft, Patch,
};

use super::flow::Flow;
use super::worker::{Line, Offered, Record, Reply, Request, Why};
use crate::features::Context;
use crate::features::documents::stages::Evidence;
use crate::features::documents::{self, ArchiveStep, Ask, ReviewIntent};
use crate::features::handoff::{CreditStart, Handoff};
use crate::features::refunds::RefundStart;
use crate::forms::input::Input;
use crate::forms::key::new_key;
use crate::forms::pricing_editor::localized;
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

const LIST: &str = "credit_notes_list";
const RECORD: &str = "credit_notes_record";
const TODAY: &str = "credit_notes_today";
const PICKER: &str = "credit_notes_picker";
const INVOICE: &str = "credit_notes_invoice";
const SAVE: &str = "credit_notes_save";
const COMMIT: &str = "credit_notes_commit";
const CHOICES: &str = "credit_notes_choices";
const DISCARD: &str = "credit_notes_discard";

/// The list columns (V21): id, minimum and default width. The defaults sum to
/// the 750pt that the minimum window shows without scrolling sideways.
pub const COLUMNS: [(&str, u16, u16); 7] = [
    ("number", 80, 96),
    ("invoice", 80, 96),
    ("client", 112, 150),
    ("issue_on", 80, 96),
    ("total", 80, 100),
    ("remaining", 80, 100),
    ("status", 96, 112),
];

fn list_grid() -> GridCore<CreditNoteId> {
    let columns = COLUMNS.map(|(id, min_width, default_width)| ColumnDef {
        id: ColumnId::new(id).expect("a fixed column id"),
        min_width,
        default_width,
    });
    GridCore::new(columns.to_vec(), SelectionMode::Single).expect("a fixed catalogue")
}

/// What the owner types for a draft. An empty amount credits nothing of its
/// line, and empty notes keep those stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftEntries {
    pub invoice: Option<InvoiceId>,
    pub by_line: bool,
    pub amounts: Vec<(InvoiceLineId, String)>,
    pub notes: String,
}

impl DraftEntries {
    pub fn amount(&self, line: InvoiceLineId) -> &str {
        let found = self.amounts.iter().find(|(id, _)| *id == line);
        found.map_or("", |(_, text)| text)
    }

    pub fn set_amount(&mut self, line: InvoiceLineId, text: String) {
        match self.amounts.iter().position(|(id, _)| *id == line) {
            Some(at) if text.is_empty() => {
                self.amounts.remove(at);
            }
            Some(at) => self.amounts[at].1 = text,
            None if text.is_empty() => {}
            None => self.amounts.push((line, text)),
        }
    }

    fn scope(&self, language: Language) -> Result<CreditScope, Vec<FieldError>> {
        if !self.by_line {
            return Ok(CreditScope::Remainder);
        }
        let mut input = Input::new(language);
        let lines: Vec<CreditLineInput> = self
            .amounts
            .iter()
            .filter_map(|(invoice_line, text)| {
                let amount = input.decimal(FieldId::CreditNoteLines, text)?;
                Some(CreditLineInput {
                    invoice_line: *invoice_line,
                    amount,
                })
            })
            .collect();
        input.finish(())?;
        if lines.is_empty() {
            return Err(vec![FieldError {
                field: FieldId::CreditNoteLines,
                reason: FieldReason::Required,
            }]);
        }
        Ok(CreditScope::Lines(lines))
    }

    fn notes(&self) -> Option<String> {
        Some(self.notes.trim().to_owned()).filter(|notes| !notes.is_empty())
    }
}

/// The draft editor (V22).
pub struct Editor {
    /// The stored draft and its revision.
    pub note: Option<(CreditNoteId, i64)>,
    /// Kept until the draft is stored, so that a retry cannot create two.
    key: IdempotencyKey,
    pub entries: DraftEntries,
    baseline: DraftEntries,
    pub invoice: Remote<Box<InvoiceDetail>>,
    pub picker: Picker<InvoiceId>,
    pending: Option<(RequestTag, DraftEntries)>,
    /// The review opens when the save succeeds.
    then_review: bool,
    pub errors: Vec<FieldError>,
    pub failure: Option<Failure>,
    pub why: Option<Why>,
    pub stale: bool,
    pub focus: Option<FieldId>,
    /// The discard confirmation is open; set when its focus is still to place.
    pub discarding: Option<bool>,
    discard_sent: Option<RequestTag>,
}

impl Editor {
    fn new() -> Self {
        Self {
            note: None,
            key: new_key(),
            entries: DraftEntries::default(),
            baseline: DraftEntries::default(),
            invoice: Remote::default(),
            picker: Picker::default(),
            pending: None,
            then_review: false,
            errors: Vec::new(),
            failure: None,
            why: None,
            stale: false,
            focus: None,
            discarding: None,
            discard_sent: None,
        }
    }

    /// The editor of a stored draft. Its notes are not returned by the backend.
    fn of(record: &Record, language: Language) -> Self {
        let view = &record.view;
        let by_line = view.scope == CreditScopeView::Lines;
        let lines = view.lines.iter().filter(|_| by_line);
        let entries = DraftEntries {
            invoice: Some(record.invoice.id),
            by_line,
            amounts: lines
                .map(|line| {
                    let amount = localized(language, &line.amount.amount);
                    (line.invoice_line, amount)
                })
                .collect(),
            notes: String::new(),
        };
        Self {
            note: Some((CreditNoteId(view.row.id.id), view.row.revision)),
            baseline: entries.clone(),
            entries,
            ..Self::new()
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.entries != self.baseline
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some() || self.discard_sent.is_some()
    }

    pub fn error(&self, field: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    fn refused(&mut self, errors: Vec<FieldError>) {
        self.focus = errors.first().map(|error| error.field);
        self.errors = errors;
    }
}

/// What an operation names of the record read.
#[derive(Clone, Copy)]
struct Target {
    revision: i64,
    invoice: InvoiceId,
    client: ClientId,
}

/// An issue or a void of the credit note shown.
pub struct Operation {
    /// The key of an issue, which names one commit; a void takes none.
    pub key: Option<IdempotencyKey>,
    pub id: CreditNoteId,
    /// Known once the record is read.
    target: Option<Target>,
    pub flow: Flow,
    /// The void dialog gives the focus to Cancel when it opens.
    pub opening: bool,
}

impl Operation {
    fn new(id: CreditNoteId, key: Option<IdempotencyKey>) -> Self {
        Self {
            key,
            id,
            target: None,
            flow: Flow::default(),
            opening: true,
        }
    }

    fn aim(&mut self, record: &Record) {
        self.target = Some(Target {
            revision: record.view.row.revision,
            invoice: record.invoice.id,
            client: record.view.row.client,
        });
    }

    pub fn is_issue(&self) -> bool {
        self.key.is_some()
    }
}

#[derive(Debug, Clone)]
pub enum Intent {
    Select(CreditNoteId),
    Open(CreditNoteId),
    More,
    Retry,
    Status(Option<DocumentStatus>),
    Back,
    New,
    ChooseInvoice,
    Picker(PickerEvent<InvoiceId>),
    Save,
    /// Saves what changed, then opens the review.
    Review,
    Discard,
    DecideDiscard(bool),
    Void,
    /// Records a refund of the credit note shown.
    RecordRefund,
    /// The preview of the document of the note under review.
    Preview,
    /// The archive of the document the note was issued with.
    Archive,
    /// A choice of the document of the issue review.
    Document(ReviewIntent),
    /// Asks for the plan of an issue or a void.
    Plan,
    /// Confirms the plan shown.
    Commit,
    /// Leaves the editor, the review or the void dialog.
    Close,
    /// After a conflict, keeps the entries.
    Keep,
    /// After a conflict, drops them.
    Reload,
}

pub struct Model {
    pub status: Option<DocumentStatus>,
    pub list: PagedList<Line>,
    /// Selection and cursor of the list, by id.
    pub grid: GridCore<CreditNoteId>,
    /// A following page is on its way.
    pub paging: bool,
    pub shown: Option<CreditNoteId>,
    pub record: Remote<Box<Record>>,
    pub editor: Option<Editor>,
    pub operation: Option<Operation>,
    /// What the last issue left of its document; it is read, never edited.
    pub issued: Option<(CreditNoteId, Evidence)>,
    /// Every invoice offered so far, for the request of the chosen one.
    offered: Vec<InvoiceId>,
    language: Option<Language>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            status: None,
            list: PagedList::default(),
            grid: list_grid(),
            paging: false,
            shown: None,
            record: Remote::default(),
            editor: None,
            operation: None,
            issued: None,
            offered: Vec::new(),
            language: None,
        }
    }
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    /// A stale tag, or a reply of another kind of request, changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        const OTHER: Failure = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let page = result.and_then(|reply| match reply {
                    Reply::Page(page) => Ok(page),
                    _ => Err(OTHER),
                });
                let arrived = page.is_ok();
                if self.list.accept(tag, page) {
                    self.paged(arrived);
                }
            }
            RECORD => {
                let record = result.and_then(|reply| match reply {
                    Reply::Record(record) => Ok(record),
                    _ => Err(OTHER),
                });
                if self.record.accept(tag, record) {
                    self.arrived();
                }
            }
            TODAY => {
                let today = result.and_then(|reply| match reply {
                    Reply::Today(today) => Ok(today),
                    _ => Err(OTHER),
                });
                let language = self.language();
                if let Some(operation) = &mut self.operation {
                    operation.flow.date_today(tag, today, language);
                }
            }
            PICKER => self.apply_choices(tag, result),
            INVOICE => {
                let invoice = result.and_then(|reply| match reply {
                    Reply::Invoice(invoice) => Ok(invoice),
                    _ => Err(OTHER),
                });
                if let Some(editor) = &mut self.editor {
                    editor.invoice.accept(tag, invoice);
                }
            }
            SAVE => self.apply_save(tag, result),
            DISCARD => self.apply_discard(tag, result),
            COMMIT => self.apply_commit(tag, result),
            CHOICES => {
                let choices = result.and_then(|reply| match reply {
                    Reply::Choices(choices) => Ok(choices),
                    _ => Err(OTHER),
                });
                if let Some(operation) = &mut self.operation {
                    operation.flow.review.choices.accept(tag, choices);
                }
            }
            _ => {}
        }
    }

    /// Ids that a page no longer holds leave the selection (FR-06); a failed
    /// page keeps the rows, so also the selection.
    fn paged(&mut self, arrived: bool) {
        self.paging = false;
        if arrived {
            let rows = self.list.rows().iter();
            let ids: Vec<_> = rows.map(|line| CreditNoteId(line.row.id.id)).collect();
            self.grid.loaded(&ids, self.list.total());
        } else if self.list.failure().is_some() {
            self.grid.load_failed();
        }
    }

    /// The one selected credit note.
    pub fn selected(&self) -> Option<CreditNoteId> {
        self.grid.selection().ids().next().copied()
    }

    /// A new draft of one issued invoice (FR-40). The invoice is read by
    /// `Self::load`; nothing is stored or issued here.
    pub fn start_for(&mut self, start: CreditStart) {
        self.operation = None;
        self.close_record();
        let mut editor = Editor::new();
        editor.entries.invoice = Some(start.invoice);
        editor.baseline = editor.entries.clone();
        self.editor = Some(editor);
    }

    /// What `Feature::receive` does here.
    pub(super) fn accept(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::New => self.editor = Some(Editor::new()),
            Handoff::CreditNote(start) => self.start_for(start),
            _ => debug_assert!(false, "unexpected hand-off for credit notes"),
        }
    }

    /// A draft opens in the editor (V21); a plan is asked at the revision read.
    fn arrived(&mut self) {
        let language = self.language();
        let Some(record) = self.record.value() else {
            return;
        };
        let row = &record.view.row;
        if let Some(operation) = &mut self.operation {
            operation.aim(record);
        } else if let Some(editor) = &mut self.editor {
            // Read again after a conflict: the entries stay.
            editor.note = Some((CreditNoteId(row.id.id), row.revision));
        } else if row.status == DocumentStatus::Draft {
            self.editor = Some(Editor::of(record, language));
        }
    }

    fn apply_choices(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let offered = &mut self.offered;
        let page = result.and_then(|reply| match reply {
            Reply::Invoices(page) => Ok(wl_backend_api::Page {
                rows: page
                    .rows
                    .into_iter()
                    .map(|found: Offered| {
                        offered.push(found.id);
                        Choice {
                            id: found.id,
                            name: found.name,
                            detail: found.client,
                        }
                    })
                    .collect(),
                next: page.next,
                total: None,
            }),
            _ => Err(Failure::BackendUnavailable),
        });
        editor.picker.choices.accept(tag, page);
    }

    fn apply_save(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some((_, sent)) = editor.pending.take_if(|(pending, _)| *pending == tag) else {
            return;
        };
        match result {
            Ok(Reply::Saved(id, revision)) => {
                editor.note = Some((id, revision));
                editor.baseline = sent;
                self.list.invalidate();
                self.shown = Some(id);
                self.record.invalidate();
                if std::mem::take(&mut editor.then_review) {
                    self.editor = None;
                    self.operation = Some(Operation::new(id, Some(new_key())));
                }
            }
            Ok(Reply::Refused(failure, why)) => {
                editor.failure = Some(failure);
                editor.why = Some(why);
            }
            Ok(_) => editor.failure = Some(Failure::BackendUnavailable),
            Err(Failure::Backend(BackendError::Conflict)) => {
                editor.stale = true;
                self.record.invalidate();
            }
            Err(failure) => {
                if let Failure::Backend(BackendError::Validation(refused)) = failure {
                    editor.refused(vec![refused]);
                }
                editor.failure = Some(failure);
            }
        }
    }

    fn apply_discard(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.discard_sent.take_if(|sent| *sent == tag).is_none() {
            return;
        }
        match result {
            Ok(Reply::Discarded) => {
                self.editor = None;
                self.close_record();
                self.list.invalidate();
            }
            Ok(_) => editor.failure = Some(Failure::BackendUnavailable),
            Err(failure) => editor.failure = Some(failure),
        }
    }

    fn apply_commit(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(operation) = &mut self.operation else {
            return;
        };
        let Some(asked) = operation.flow.answered(tag) else {
            return;
        };
        let (failure, why) = match (result, asked) {
            (Ok(Reply::Planned(plan)), Some(entries)) => {
                operation.flow.planned(entries, plan);
                return;
            }
            (Ok(Reply::Saved(..)), None) => {
                self.operation = None;
                self.record.invalidate();
                self.list.invalidate();
                return;
            }
            (Ok(Reply::Issued(id, _, evidence)), None) => {
                self.operation = None;
                self.issued = Some((id, *evidence));
                self.record.invalidate();
                self.list.invalidate();
                return;
            }
            (Ok(Reply::Refused(failure, why)), _) => (failure, Some(why)),
            (Ok(_), _) => (Failure::BackendUnavailable, None),
            (Err(failure), _) => (failure, None),
        };
        // The validation has its own panel, and nothing was numbered.
        if operation.is_issue() && operation.flow.review.refused(failure) {
            return;
        }
        if operation.flow.refused(failure, why) {
            self.record.invalidate();
            self.list.invalidate();
        }
    }

    /// Asks for what the current view has not loaded.
    pub(super) fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        if let Some(operation) = &mut self.operation
            && operation.flow.today.needs_load()
        {
            let tag = operation.flow.today.begin(cx.tags, TODAY);
            cx.send(Command::CreditNotes(tag, Request::Today));
        }
        if let Some(operation) = &mut self.operation
            && operation.is_issue()
            && operation.flow.review.choices.needs_load()
        {
            let tag = operation.flow.review.choices.begin(cx.tags, CHOICES);
            let request = documents::worker::Request::Choices(DocumentType::CreditNote);
            cx.send(Command::Documents(tag, request));
        }
        // A new draft whose invoice was dropped by an invalidation reads it again.
        if self.shown.is_none()
            && let Some(editor) = &mut self.editor
            && let Some(invoice) = editor.entries.invoice
            && editor.invoice.needs_load()
        {
            let tag = editor.invoice.begin(cx.tags, INVOICE);
            cx.send(Command::CreditNotes(tag, Request::Invoice(invoice)));
        }
        if let Some(id) = self.shown {
            if self.record.needs_load() {
                let tag = self.record.begin(cx.tags, RECORD);
                cx.send(Command::CreditNotes(tag, Request::Record(id)));
            }
        } else if self.editor.is_none() && self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, self.status.is_some());
            self.grid.load_pending();
            self.paging = false;
            let status = self.status;
            let request = Request::List {
                status,
                cursor: None,
            };
            cx.send(Command::CreditNotes(tag, request));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Select(id) => {
                // A single selection refuses nothing.
                let _ = self.grid.select(id);
            }
            Intent::Open(id) => {
                let _ = self.grid.select(id);
                self.grid.set_cursor(Some(id));
                self.shown = Some(id);
                self.record.invalidate();
            }
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.grid.load_pending();
                    self.paging = true;
                    let request = Request::List {
                        status: self.status,
                        cursor: Some(cursor),
                    };
                    cx.send(Command::CreditNotes(tag, request));
                }
            }
            Intent::Retry if self.shown.is_some() => self.record.invalidate(),
            Intent::Retry => self.list.invalidate(),
            Intent::Status(status) => {
                self.status = status;
                self.grid.clear_selection();
                self.grid.set_cursor(None);
                self.list.invalidate();
            }
            Intent::Back => {
                self.issued = None;
                self.close_record();
            }
            Intent::New => self.editor = Some(Editor::new()),
            Intent::ChooseInvoice => {
                if let Some(editor) = &mut self.editor {
                    editor.picker.open();
                    self.picked(PickerEvent::Search, cx);
                }
            }
            Intent::Picker(event) => self.picked(event, cx),
            Intent::Save => self.save_draft(false, cx),
            Intent::Review => self.review(cx),
            Intent::Discard => {
                if let Some(editor) = &mut self.editor {
                    editor.discarding = Some(true);
                }
            }
            Intent::DecideDiscard(accept) => self.discard_draft(accept, cx),
            Intent::Void => self.start_void(),
            Intent::RecordRefund => self.ask_refund(cx),
            Intent::Preview | Intent::Archive => self.ask_document(&intent, cx),
            Intent::Document(intent) => self.document_intent(intent, cx),
            Intent::Plan => self.send(false, cx),
            Intent::Commit => self.send(true, cx),
            Intent::Close if self.operation.is_some() => {
                // A draft under review goes back to its editor.
                self.operation = None;
                self.record.invalidate();
            }
            Intent::Close => cx.leave_editor(),
            Intent::Keep => {
                if let Some(operation) = &mut self.operation {
                    operation.flow.stale = false;
                }
                if let Some(editor) = &mut self.editor {
                    editor.stale = false;
                    editor.failure = None;
                }
            }
            Intent::Reload => {
                if let Some(operation) = &mut self.operation {
                    operation.flow = Flow::default();
                }
                if self.editor.as_ref().is_some_and(|editor| editor.stale) {
                    self.editor = None;
                    self.record.invalidate();
                }
            }
        }
    }

    /// The invoice of the draft: that of the record read, or the chosen one.
    pub fn editor_invoice(&self) -> Option<&InvoiceDetail> {
        let chosen = self.editor.as_ref()?.entries.invoice?;
        let read = self.record.value().map(|record| &record.invoice);
        let asked = self.editor.as_ref()?.invoice.value().map(Box::as_ref);
        [asked, read]
            .into_iter()
            .flatten()
            .find(|invoice| invoice.id == chosen)
    }

    fn ask_refund(&mut self, cx: &mut Context) {
        if let Some(record) = self.record.value() {
            let start = RefundStart {
                client: record.view.row.client,
                client_name: record.client.clone(),
                note: record.view.row.clone(),
            };
            cx.start(Route::Refunds, Handoff::Refund(start));
        }
    }

    pub(super) fn close_record(&mut self) {
        self.shown = None;
        self.record.invalidate();
        // Back in the list the cursor row is in view again (FR-13).
        self.grid.reveal_cursor_on_return();
    }

    fn picked(&mut self, event: PickerEvent<InvoiceId>, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let search = editor.picker.search.clone();
        let asked = match event {
            PickerEvent::Search => {
                let filtered = !search.is_empty();
                let tag = editor.picker.choices.refresh(cx.tags, PICKER, filtered);
                Some((tag, None))
            }
            PickerEvent::More => {
                let more = editor.picker.choices.more(cx.tags, PICKER);
                more.map(|(tag, cursor)| (tag, Some(cursor)))
            }
            PickerEvent::Create => None,
            PickerEvent::Chosen(invoice) => {
                if self.offered.contains(&invoice) && editor.entries.invoice != Some(invoice) {
                    editor.entries.invoice = Some(invoice);
                    editor.entries.amounts.clear();
                    let tag = editor.invoice.begin(cx.tags, INVOICE);
                    cx.send(Command::CreditNotes(tag, Request::Invoice(invoice)));
                }
                None
            }
        };
        if let Some((tag, cursor)) = asked {
            let request = Request::Invoices { search, cursor };
            cx.send(Command::CreditNotes(tag, request));
        }
    }

    /// Sends the draft as typed; unreadable input sends nothing.
    pub(super) fn save_draft(&mut self, then_review: bool, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.is_pending() || editor.stale {
            return;
        }
        editor.errors.clear();
        editor.failure = None;
        editor.why = None;
        let scope = editor.entries.scope(cx.language);
        let (Some(invoice), Ok(scope)) = (editor.entries.invoice, scope.clone()) else {
            let mut errors = scope.err().unwrap_or_default();
            if editor.entries.invoice.is_none() {
                errors.insert(
                    0,
                    FieldError {
                        field: FieldId::CreditNoteInvoice,
                        reason: FieldReason::Required,
                    },
                );
            }
            editor.refused(errors);
            return;
        };
        let notes = editor.entries.notes();
        let request = match editor.note {
            Some((id, revision)) => {
                let patch = CreditNotePatch {
                    scope: Some(scope),
                    notes: notes.map_or(Patch::Keep, Patch::Set),
                };
                Request::Update(id, revision, invoice, Box::new(patch))
            }
            None => {
                let draft = NewCreditNoteDraft {
                    invoice,
                    scope,
                    notes,
                };
                Request::Create(Box::new(draft), editor.key.clone())
            }
        };
        let tag = cx.tags.next(SAVE);
        editor.pending = Some((tag, editor.entries.clone()));
        editor.then_review = then_review;
        cx.send(Command::CreditNotes(tag, request));
    }

    /// The review reads the stored draft, so what changed is saved first.
    fn review(&mut self, cx: &mut Context) {
        let Some(editor) = &self.editor else {
            return;
        };
        match editor.note {
            Some((id, _)) if !editor.is_dirty() && !editor.stale => {
                self.editor = None;
                let mut operation = Operation::new(id, Some(new_key()));
                // The stored draft may already be the one read.
                let read = self.record.value();
                match read.filter(|record| record.view.row.id.id == id.0) {
                    Some(record) => operation.aim(record),
                    None => self.record.invalidate(),
                }
                self.shown = Some(id);
                self.operation = Some(operation);
            }
            _ => self.save_draft(true, cx),
        }
    }

    fn discard_draft(&mut self, accept: bool, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.discarding = None;
        if let Some((id, revision)) = editor.note
            && accept
            && !editor.is_pending()
        {
            let tag = cx.tags.next(DISCARD);
            editor.discard_sent = Some(tag);
            cx.send(Command::CreditNotes(tag, Request::Discard(id, revision)));
        }
    }

    fn start_void(&mut self) {
        let Some(record) = self.record.value() else {
            return;
        };
        let mut operation = Operation::new(CreditNoteId(record.view.row.id.id), None);
        operation.aim(record);
        self.operation = Some(operation);
    }

    /// A dry run, or the confirmation of the plan now shown.
    pub(super) fn send(&mut self, confirm: bool, cx: &mut Context) {
        let Some(operation) = &mut self.operation else {
            return;
        };
        let (Some(target), Some(execution)) = (operation.target, operation.flow.execution(confirm))
        else {
            return;
        };
        let Target {
            revision,
            invoice,
            client,
        } = target;
        let id = operation.id;
        let entries = &operation.flow.entries;
        // An issue runs on the library lane; a void on the thread of the records.
        let request = match &operation.key {
            Some(key) => entries.issue(cx.language).map(|issue| {
                Command::Documents(
                    cx.tags.next(COMMIT),
                    documents::worker::Request::IssueCreditNote {
                        id,
                        revision,
                        invoice,
                        issue: Box::new(issue),
                        key: key.clone(),
                        execution,
                    },
                )
            }),
            None => entries.void(cx.language).map(|void| {
                let request = Request::Void(id, revision, (client, invoice), void, execution);
                Command::CreditNotes(cx.tags.next(COMMIT), request)
            }),
        };
        match request {
            Ok(command) => {
                let (Command::Documents(tag, _) | Command::CreditNotes(tag, _)) = &command else {
                    return;
                };
                operation.flow.sent(*tag, confirm);
                cx.send(command);
            }
            Err(errors) => operation.flow.unreadable(errors),
        }
    }

    fn document_intent(&mut self, intent: ReviewIntent, cx: &mut Context) {
        let Some(operation) = &mut self.operation else {
            return;
        };
        match intent {
            ReviewIntent::Retry => self.send(true, cx),
            ReviewIntent::ChooseOrdinary => operation.flow.review.ordinary_open = true,
            ReviewIntent::CancelOrdinary => operation.flow.review.ordinary_open = false,
            ReviewIntent::ConfirmOrdinary => {
                // Another payload under the old key would be refused (AD-12).
                operation.flow.entries.document.ordinary = true;
                operation.flow.review.ordinary_confirmed();
                operation.key = Some(new_key());
                self.send(false, cx);
            }
        }
    }

    /// The preview of the note under review, or the archive of the document it
    /// was issued with, in the documents module.
    fn ask_document(&mut self, intent: &Intent, cx: &mut Context) {
        let Some(record) = self.record.value() else {
            return;
        };
        let reference = record.view.row.id.clone();
        let ask = match (intent, &record.view.original) {
            (Intent::Archive, Some(issued)) => Ask::Archive {
                record: reference,
                issued: Some(issued.clone()),
                then: ArchiveStep::Show,
            },
            (Intent::Preview, _) => Ask::Preview {
                record: reference,
                doc_type: DocumentType::CreditNote,
                language: cx.language,
            },
            _ => return,
        };
        cx.start(Route::Documents, Handoff::Document(ask));
    }

    pub(super) fn drop_reads(&mut self) {
        self.list.invalidate();
        self.record.invalidate();
        if let Some(operation) = &mut self.operation {
            operation.target = None;
            operation.flow.invalidate();
        }
        if let Some(editor) = &mut self.editor {
            editor.picker = Picker::default();
            editor.discard_sent = None;
            if editor.pending.take().is_some() {
                editor.failure = Some(Failure::BackendUnavailable);
            }
            editor.invoice.invalidate();
        }
    }
}
