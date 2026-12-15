//! What the invoices module has loaded. Views return intents; the model turns
//! them into tagged reads and applies only the latest replies.

use wl_backend_api::{
    ClientId, DocumentStatus, DocumentType, InvoiceId, InvoiceQuery, InvoiceRow, JobId, Language,
    LegacyInvoiceId, RecordKind,
};

use super::editor::{CURRENCY, Editor, JOBS, PICKER, SAVE};
use super::operation::{ACTION, Action, CHOICES, COMMIT, Kind, Operation, TODAY};
use super::worker::{Record, Reply, Request, Target};
use crate::features::Context;
use crate::features::documents::stages::Evidence;
use crate::features::documents::{self, Ask, ReviewIntent};
use crate::messages::Failure;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::PickerEvent;
use crate::worker::{Command, RequestTag};

const LIST: &str = "invoices_list";
const RECORD: &str = "invoices_record";

/// What narrows the list.
#[derive(Default)]
pub struct Filter {
    pub status: Option<DocumentStatus>,
    pub overdue_only: bool,
}

/// The invoice whose record is open, with the client its row named.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub target: Target,
    pub client: String,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Select(usize),
    Open(usize),
    More,
    Retry,
    Status(Option<DocumentStatus>),
    Overdue(bool),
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
    /// The archive of the document the invoice was issued with.
    Archive,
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

#[derive(Default)]
pub struct Model {
    pub filter: Filter,
    pub list: PagedList<InvoiceRow>,
    pub selected: Option<usize>,
    pub shown: Option<Shown>,
    pub record: Remote<Record>,
    pub editor: Option<Editor>,
    pub operation: Option<Operation>,
    pub action: Action,
    /// What the last issue left of its document; it is read, never edited.
    pub issued: Option<(InvoiceId, Evidence)>,
    /// The document view the shell opens in its module.
    pub document_asked: Option<Ask>,
    language: Option<Language>,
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
                self.list.accept(tag, page);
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
            let filtered = self.filter.status.is_some() || self.filter.overdue_only;
            let tag = self.list.refresh(cx.tags, LIST, filtered);
            let query = self.query();
            cx.send(Command::Invoices(
                tag,
                Request::List {
                    query,
                    cursor: None,
                },
            ));
        }
    }

    fn query(&self) -> InvoiceQuery {
        InvoiceQuery {
            client: None,
            status: self.filter.status,
            overdue_only: self.filter.overdue_only,
        }
    }

    /// Another filter is another list.
    fn narrow(&mut self) {
        self.selected = None;
        self.list.invalidate();
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Select(index) => self.selected = Some(index),
            Intent::Open(index) => {
                if let Some(row) = self.list.rows().get(index) {
                    let shown = Shown {
                        target: target_of(row),
                        client: row.client_name.clone(),
                    };
                    self.selected = Some(index);
                    self.show_record(shown);
                }
            }
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    let request = Request::List {
                        query: self.query(),
                        cursor: Some(cursor),
                    };
                    cx.send(Command::Invoices(tag, request));
                }
            }
            Intent::New => self.new_draft(),
            Intent::Edit => self.edit_draft(),
            Intent::Review | Intent::Void => self.start(&intent),
            Intent::Preview | Intent::Archive => self.ask_document(&intent, cx),
            Intent::Discard | Intent::DecideDiscard(_) | Intent::Correct => {
                self.action_intent(intent, cx);
            }
            Intent::Retry if self.shown.is_some() => self.record.invalidate(),
            Intent::Retry => self.list.invalidate(),
            Intent::Status(status) => {
                self.filter.status = status;
                self.narrow();
            }
            Intent::Overdue(only) => {
                self.filter.overdue_only = only;
                self.narrow();
            }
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

    /// Opens a record, read again.
    pub(super) fn show_record(&mut self, shown: Shown) {
        self.shown = Some(shown);
        self.action = Action::default();
        self.record.invalidate();
    }

    pub(super) fn drop_reads(&mut self) {
        self.selected = None;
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
