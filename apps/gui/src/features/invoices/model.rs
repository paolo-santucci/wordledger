//! What the invoices module has loaded. Views return intents; the model turns
//! them into tagged reads and applies only the latest replies.

use wl_backend_api::{
    ClientId, DocumentStatus, DocumentType, InvoiceDateField, InvoiceId, InvoiceQuery, InvoiceRow,
    JobId, Language, LegacyInvoiceId, RecordId, RecordKind, SearchText,
};

use super::editor::{CURRENCY, Editor, JOBS, PICKER, SAVE};
use super::grid::{self, BulkAsk, ExportAsk, SETTLE};
use super::operation::{ACTION, Action, CHOICES, COMMIT, Kind, Operation, TODAY};
use super::worker::{Record, Reply, Request, Target};
use crate::features::Context;
use crate::features::documents::stages::Evidence;
use crate::features::documents::{self, ReviewIntent};
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::grid::model::GridModel;
use crate::widgets::grid::view::{ExportScope, GridAction};
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::PickerEvent;
use crate::worker::{Command, RequestTag};

const LIST: &str = "invoices_list";
const RECORD: &str = "invoices_record";

/// The invoice grid: the typed query, the layout, the selection and the footer.
pub type Grid = GridModel<InvoiceQuery, RecordId>;

/// The invoice whose record is open, with the client its row named.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub target: Target,
    pub client: String,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Open(usize),
    /// Opens one record by its identifier, listed or not (a search hit).
    OpenRecord(Target),
    More,
    Retry,
    Status(Option<DocumentStatus>),
    Overdue(bool),
    /// Searches the text typed in the search field; empty clears the search.
    Search,
    /// Which date the range of the chip filters.
    DateField(InvoiceDateField),
    ClearFilters,
    Back,
    New,
    Edit,
    Review,
    Void,
    Discard,
    DecideDiscard(bool),
    Correct,
    ChooseClient,
    Picker(PickerEvent<ClientId>),
    ToggleJob(JobId),
    MoreJobs,
    RetryJobs,
    AddComponent,
    RemoveComponent(usize),
    Save,
    /// The preview of the draft shown.
    Preview,
    /// Opens the archived original in its application, through the archive.
    OpenDocument,
    /// Exports the archived original, through the archive.
    ExportDocument,
    /// A payment of this invoice, started in the payments module.
    RecordPayment,
    /// A credit note of this invoice, started in the credit notes module.
    CreditNote,
    /// A choice of the document of the issue review.
    Document(ReviewIntent),
    /// Asks for the plan of an issue or a void.
    Plan,
    /// Confirms the plan shown.
    Commit,
    /// Leaves the editor, the review or the dialog.
    Close,
    /// After a conflict, keeps the entries.
    Keep,
    /// After a conflict, takes the record as it is now.
    Reload,
}

pub struct Model {
    pub grid: Grid,
    pub list: PagedList<InvoiceRow>,
    /// The text of the search field, searched on Enter.
    pub search_text: String,
    /// The context of the message that says why the search or the dates were
    /// refused.
    pub refused: Option<&'static str>,
    pub date_field: InvoiceDateField,
    /// The export the user asked for, until the shell takes it.
    pub export_asked: Option<ExportAsk>,
    /// The bulk action the user asked for, until the batch module takes it.
    pub bulk_asked: Option<BulkAsk>,
    pub shown: Option<Shown>,
    pub record: Remote<Record>,
    pub editor: Option<Editor>,
    pub operation: Option<Operation>,
    pub action: Action,
    /// What the last issue left of its document; it is read, never edited.
    pub issued: Option<(InvoiceId, Evidence)>,
    language: Option<Language>,
}

impl Default for Model {
    fn default() -> Self {
        let grid = Grid::new(grid::catalogue(), InvoiceQuery::default())
            .expect("the invoice column catalogue is valid");
        Self {
            grid,
            list: PagedList::default(),
            search_text: String::new(),
            refused: None,
            date_field: InvoiceDateField::IssueOn,
            export_asked: None,
            bulk_asked: None,
            shown: None,
            record: Remote::default(),
            editor: None,
            operation: None,
            action: Action::default(),
            issued: None,
            language: None,
        }
    }
}

/// An amount with nothing left in it, whatever its decimal places.
fn is_zero(amount: &str) -> bool {
    amount.bytes().all(|byte| byte == b'0' || byte == b'.')
}

fn target_of(row: &InvoiceRow) -> Target {
    match row.id.kind {
        RecordKind::LegacyInvoice => Target::Legacy(LegacyInvoiceId(row.id.id)),
        _ => Target::Invoice(InvoiceId(row.id.id)),
    }
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    /// A stale tag, or a reply of another kind of request, changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                let page = result.and_then(|reply| match reply {
                    Reply::Page(page) => Ok(page),
                    _ => Err(Failure::BackendUnavailable),
                });
                if self.list.accept(tag, page) {
                    self.counted();
                }
            }
            RECORD => {
                let record = result.and_then(|reply| match reply {
                    Reply::Record(record) => Ok(record),
                    _ => Err(Failure::BackendUnavailable),
                });
                if self.record.accept(tag, record) {
                    self.rebase_draft();
                }
            }
            SAVE => self.apply_save(tag, result),
            PICKER => self.apply_choices(tag, result),
            CURRENCY => self.apply_currency(tag, result),
            JOBS => self.apply_jobs(tag, result),
            TODAY => self.apply_today(tag, result),
            COMMIT => self.apply_commit(tag, result),
            CHOICES => self.apply_document_choices(tag, result),
            ACTION => self.apply_action(tag, result),
            _ => {}
        }
    }

    /// Asks for what the current view has not loaded.
    pub(super) fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        if let Some(shown) = &self.shown
            && self.record.needs_load()
        {
            let target = shown.target;
            let tag = self.record.begin(cx.tags, RECORD);
            cx.send(Command::Invoices(tag, Request::Record(target)));
        }
        if let Some(editor) = &mut self.editor {
            editor.load(cx);
        } else if let Some(operation) = &mut self.operation {
            if operation.today.needs_load() {
                let tag = operation.today.begin(cx.tags, TODAY);
                cx.send(Command::Invoices(tag, Request::Today));
            }
            if matches!(operation.kind, Kind::Issue(_)) && operation.review.choices.needs_load() {
                let tag = operation.review.choices.begin(cx.tags, CHOICES);
                let request = documents::worker::Request::Choices(DocumentType::Invoice);
                cx.send(Command::Documents(tag, request));
            }
        } else if self.shown.is_none() && self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, self.is_filtered());
            let query = self.grid.query().clone();
            cx.send(Command::Invoices(
                tag,
                Request::List {
                    query,
                    cursor: None,
                },
            ));
        }
    }

    /// Whether a filter, a search or a date range narrows the list.
    pub fn is_filtered(&self) -> bool {
        let query = self.grid.query();
        query.status.is_some()
            || query.overdue_only
            || query.client.is_some()
            || query.search.is_some()
            || query.date.is_some()
    }

    /// The footer counts what the backend counted, never the loaded rows.
    fn counted(&mut self) {
        match self.list.failure() {
            Some(_) => self.grid.load_failed(),
            None => self.grid.loaded(self.list.rows().len(), self.list.total()),
        }
    }

    /// The invoice the selection names, when it names exactly one loaded row.
    pub fn single_selected(&self) -> Option<usize> {
        let mut ids = self.grid.selection().ids();
        let (first, rest) = (ids.next()?, ids.next());
        let named = |row: &InvoiceRow| row.id.id == *first;
        let index = self.list.rows().iter().position(named);
        index.filter(|_| rest.is_none())
    }

    /// Another filter is another list; the selection keeps its ids.
    fn refilter(&mut self, change: impl FnOnce(&mut InvoiceQuery)) {
        if self.grid.edit_filters(change).is_some() {
            self.list.invalidate();
        }
    }

    fn search(&mut self) {
        let text = self.search_text.trim().to_owned();
        let found = if text.is_empty() {
            Ok(None)
        } else {
            SearchText::new(&text).map(Some)
        };
        match found {
            Ok(search) => {
                self.refused = None;
                self.refilter(|query| query.search = search);
            }
            Err(_) => self.refused = Some("invoices.search.invalid"),
        }
    }

    fn set_date_field(&mut self, field: InvoiceDateField) {
        self.date_field = field;
        self.refilter(|query| {
            if let Some(range) = &mut query.date {
                range.field = field;
            }
        });
    }

    /// The dates typed in the chip; `None` clears the range.
    fn set_range(&mut self, typed: Option<(String, String)>, language: Language) {
        let (from, to) = typed.unwrap_or_default();
        match grid::parse_range(self.date_field, language, &from, &to) {
            Ok(range) => {
                self.refused = None;
                self.refilter(|query| query.date = range);
            }
            Err(refusal) => self.refused = Some(refusal.context()),
        }
    }

    fn clear_filters(&mut self) {
        self.search_text.clear();
        self.refused = None;
        self.refilter(|query| {
            query.status = None;
            query.overdue_only = false;
            query.client = None;
            query.search = None;
            query.date = None;
        });
    }

    /// What the grid asked for: a new query, a row to open, a page, a bulk
    /// action or an export.
    pub fn grid_act(&mut self, action: GridAction<InvoiceQuery, RecordId>, cx: &mut Context) {
        match action {
            GridAction::Query(_) => self.list.invalidate(),
            GridAction::Open(id) => {
                let named = |row: &InvoiceRow| row.id.id == id;
                if let Some(index) = self.list.rows().iter().position(named) {
                    self.act(Intent::Open(index), cx);
                }
            }
            GridAction::More => self.act(Intent::More, cx),
            GridAction::DateRange(typed) => self.set_range(typed, cx.language),
            GridAction::Export(scope) => self.export(scope),
            GridAction::Bulk(SETTLE) => self.settle(cx),
            GridAction::Bulk(_) => {}
        }
    }

    fn export(&mut self, scope: ExportScope) {
        self.export_asked = match scope {
            ExportScope::Selected => {
                let ids: Vec<RecordId> = self.grid.selection().ids().copied().collect();
                Some(ExportAsk::Records(ids))
            }
            ExportScope::AllMatches(scope) if self.grid.is_current_scope(&scope) => {
                let query = self.grid.query().clone();
                Some(ExportAsk::AllMatches { query, scope })
            }
            ExportScope::AllMatches(_) => None,
        };
    }

    /// The selected invoices are settled in the batch of payments.
    fn settle(&mut self, cx: &mut Context) {
        let ids = self.settleable();
        if ids.is_empty() {
            return;
        }
        self.bulk_asked = Some(BulkAsk::Settle(ids));
        cx.navigate(Route::Batch);
    }

    /// The selected invoices, when every one is loaded, issued and still has
    /// an amount to pay; none otherwise.
    pub fn settleable(&self) -> Vec<InvoiceId> {
        let chosen = self.grid.selection();
        let rows = self.list.rows().iter();
        let selected: Vec<&InvoiceRow> = rows.filter(|row| chosen.contains(&row.id.id)).collect();
        let open = |row: &&InvoiceRow| {
            row.id.kind == RecordKind::Invoice
                && row.status == DocumentStatus::Issued
                && row
                    .outstanding
                    .as_ref()
                    .is_some_and(|due| !is_zero(&due.amount))
        };
        if selected.len() != chosen.len() || !selected.iter().all(open) {
            return Vec::new();
        }
        selected.iter().map(|row| InvoiceId(row.id.id)).collect()
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Open(index) => {
                if let Some(row) = self.list.rows().get(index) {
                    let shown = Shown {
                        target: target_of(row),
                        client: row.client_name.clone(),
                    };
                    self.show_record(shown);
                }
            }
            Intent::OpenRecord(target) => self.open_record(target),
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    let request = Request::List {
                        query: self.grid.query().clone(),
                        cursor: Some(cursor),
                    };
                    cx.send(Command::Invoices(tag, request));
                }
            }
            Intent::New => self.new_draft(),
            Intent::Edit => self.edit_draft(),
            Intent::Review | Intent::Void => self.start(&intent),
            Intent::Preview | Intent::OpenDocument | Intent::ExportDocument => {
                self.ask_document(&intent, cx);
            }
            Intent::RecordPayment | Intent::CreditNote => self.start_flow(&intent, cx),
            Intent::Discard | Intent::DecideDiscard(_) | Intent::Correct => {
                self.action_intent(intent, cx);
            }
            Intent::Retry if self.shown.is_some() => self.record.invalidate(),
            Intent::Retry => self.list.invalidate(),
            Intent::Status(status) => self.refilter(|query| query.status = status),
            Intent::Overdue(only) => self.refilter(|query| query.overdue_only = only),
            Intent::Search => self.search(),
            Intent::DateField(field) => self.set_date_field(field),
            Intent::ClearFilters => self.clear_filters(),
            Intent::Back => {
                self.shown = None;
                self.issued = None;
                self.action = Action::default();
                self.record.invalidate();
            }
            _ if self.editor.is_some() => self.draft_intent(intent, cx),
            _ => self.operation_intent(intent, cx),
        }
    }

    /// A record named by its identifier, listed or not. Whatever was open over
    /// the list is left: the V43 guard was asked before. The client is named
    /// by its row, when one is loaded, and by the snapshot of an issued one.
    fn open_record(&mut self, target: Target) {
        let mut rows = self.list.rows().iter();
        let row = rows.find(|row| target_of(row) == target);
        let client = row.map(|row| row.client_name.clone()).unwrap_or_default();
        self.editor = None;
        // A review left behind may have a commit in flight, whose reply is
        // then dropped: the list is read again.
        if self.operation.take().is_some() {
            self.list.invalidate();
        }
        self.issued = None;
        self.show_record(Shown { target, client });
    }

    /// Opens a record, read again.
    pub(super) fn show_record(&mut self, shown: Shown) {
        self.shown = Some(shown);
        self.action = Action::default();
        self.record.invalidate();
    }

    pub(super) fn drop_reads(&mut self) {
        self.grid.selection_mut().clear();
        self.list.invalidate();
        self.record.invalidate();
        self.action = Action::default();
        if let Some(editor) = &mut self.editor {
            editor.invalidate();
        }
        if let Some(operation) = &mut self.operation {
            operation.invalidate();
        }
    }
}
