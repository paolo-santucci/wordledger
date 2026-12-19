//! The document calls, run off the drawing thread. An issue renders, validates
//! and archives, which can take long, so it runs here with the reads of the
//! archive and the exports, and not on the thread of the records.

use std::path::PathBuf;

use wl_backend_api::{
    BusinessBackend, CancelToken, CreditNoteId, DesktopAction, DesktopOutcome, DocumentBackend,
    DocumentQuery, DocumentSettingsAdmin, DocumentType, Execution, IdempotencyKey, InvoiceId,
    IssueCreditNote, IssueInvoice, IssuedDocument, Language, Outcome, Page, PageRequest,
    Regenerate, RenditionId, RenditionRow, RenditionView, SaveWhat, TemplateBackend, TemplateQuery,
    UserChosenPath,
};

use super::options::TemplateChoice;
use super::stages::{Evidence, Issued};
use crate::features::{credit_notes, invoices};
use crate::messages::Failure;
use wl_backend_api::RecordRef;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    /// A dry run or the confirmation of the issue of an invoice.
    IssueInvoice {
        id: InvoiceId,
        revision: i64,
        issue: Box<IssueInvoice>,
        key: IdempotencyKey,
        execution: Execution,
    },
    /// With the invoice of the note, to explain a refusal.
    IssueCreditNote {
        id: CreditNoteId,
        revision: i64,
        invoice: InvoiceId,
        issue: Box<IssueCreditNote>,
        key: IdempotencyKey,
        execution: Execution,
    },
    /// The published versions that fit a type of document.
    Choices(DocumentType),
    /// The renditions of a record, newest first.
    Renditions(RecordRef),
    Rendition(RenditionId),
    Open(RenditionId, DesktopAction),
    /// The path was typed by the owner.
    Save {
        id: RenditionId,
        what: SaveWhat,
        target: PathBuf,
    },
    Regenerate {
        id: RenditionId,
        language: Language,
        key: IdempotencyKey,
    },
}

/// Whether a source bundle holds everything it needs. Fonts never count: the
/// documents use the fonts of the compiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub complete: bool,
    /// Resources left out because their licence forbids redistributing them.
    pub omitted: Vec<String>,
}

/// What the backend answered.
pub enum Reply {
    Invoices(invoices::worker::Reply),
    CreditNotes(credit_notes::worker::Reply),
    Choices(Vec<TemplateChoice>),
    Renditions(Page<RenditionRow>),
    Rendition(Box<RenditionView>),
    Opened(DesktopOutcome),
    Saved {
        what: SaveWhat,
        /// Read before a bundle is written, so that a gap is told.
        bundle: Option<Bundle>,
    },
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Regenerated(Box<RenditionView>),
}

/// What the backend stored of an issue: the validation is read from the
/// rendition it belongs to.
fn evidence(
    library: &impl DocumentBackend,
    number: Option<String>,
    document: IssuedDocument,
) -> Evidence {
    let rendition = library.document_get(document.rendition.id);
    Evidence::Issued(Box::new(Issued {
        number,
        document,
        rendition: rendition.map_err(Failure::from),
    }))
}

fn issue_invoice(
    business: &impl BusinessBackend,
    library: &impl DocumentBackend,
    (id, revision): (InvoiceId, i64),
    issue: &IssueInvoice,
    key: &IdempotencyKey,
    execution: Execution,
) -> Result<invoices::worker::Reply, Failure> {
    use invoices::worker::Reply;
    let done = business.issue_invoice(
        id,
        revision,
        issue,
        Some(key),
        execution,
        &CancelToken::default(),
    )?;
    Ok(match done {
        Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
        Outcome::Applied(detail) => match detail.original {
            Some(document) => {
                let found = evidence(library, detail.number, document);
                Reply::Issued(detail.id, Box::new(found))
            }
            None => Reply::Saved(detail.id),
        },
    })
}

fn issue_credit_note(
    business: &impl BusinessBackend,
    library: &impl DocumentBackend,
    (id, revision, invoice): (CreditNoteId, i64, InvoiceId),
    issue: &IssueCreditNote,
    key: &IdempotencyKey,
    execution: Execution,
) -> Result<credit_notes::worker::Reply, Failure> {
    use credit_notes::worker::Reply;
    let done = business.issue_credit_note(
        id,
        revision,
        issue,
        Some(key),
        execution,
        &CancelToken::default(),
    );
    let reply = done.map(|done| match done {
        Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
        Outcome::Applied(view) => {
            let (id, revision) = (CreditNoteId(view.row.id.id), view.row.revision);
            match view.original {
                Some(document) => {
                    let found = evidence(library, view.number, document);
                    Reply::Issued(id, revision, Box::new(found))
                }
                None => Reply::Saved(id, revision),
            }
        }
    });
    credit_notes::worker::explained(business, invoice, reply)
}

fn choices(
    library: &impl TemplateBackend,
    doc_type: DocumentType,
) -> Result<Vec<TemplateChoice>, Failure> {
    let query = TemplateQuery {
        doc_type: Some(doc_type),
        page: PageRequest::default(),
    };
    let page = library.template_list(&query)?;
    let found = page.rows.into_iter().filter_map(|row| {
        let latest = row.latest_published?;
        Some(TemplateChoice {
            version: latest.version,
            name: row.name,
            version_no: latest.version_no,
        })
    });
    Ok(found.collect())
}

/// A bundle is written by the backend; what it leaves out is read first, so
/// that the owner is told.
fn save(
    library: &impl DocumentBackend,
    admin: &impl DocumentSettingsAdmin,
    (id, what): (RenditionId, SaveWhat),
    target: PathBuf,
) -> Result<Reply, Failure> {
    let bundle = match what {
        SaveWhat::Bundle => {
            let file = library.document_export_bundle(id)?;
            Some(Bundle {
                complete: file.complete,
                omitted: file.omitted,
            })
        }
        SaveWhat::Pdf => None,
    };
    admin.document_save_as(id, what, &UserChosenPath::new(target))?;
    Ok(Reply::Saved { what, bundle })
}

/// The business calls are here for issuing, which renders and can take long.
pub fn handle<L>(
    business: &impl BusinessBackend,
    library: &L,
    request: Request,
) -> Result<Reply, Failure>
where
    L: DocumentBackend + DocumentSettingsAdmin + TemplateBackend,
{
    Ok(match request {
        Request::IssueInvoice {
            id,
            revision,
            issue,
            key,
            execution,
        } => Reply::Invoices(issue_invoice(
            business,
            library,
            (id, revision),
            &issue,
            &key,
            execution,
        )?),
        Request::IssueCreditNote {
            id,
            revision,
            invoice,
            issue,
            key,
            execution,
        } => Reply::CreditNotes(issue_credit_note(
            business,
            library,
            (id, revision, invoice),
            &issue,
            &key,
            execution,
        )?),
        Request::Choices(doc_type) => Reply::Choices(choices(library, doc_type)?),
        Request::Renditions(record) => {
            let query = DocumentQuery {
                record: Some(record),
                ..DocumentQuery::default()
            };
            Reply::Renditions(library.document_list(&query)?)
        }
        Request::Rendition(id) => Reply::Rendition(Box::new(library.document_get(id)?)),
        Request::Open(id, action) => Reply::Opened(library.document_open(id, action)?),
        Request::Save { id, what, target } => save(library, library, (id, what), target)?,
        Request::Regenerate { id, language, key } => {
            let options = Regenerate {
                language: Some(language),
                ..Regenerate::default()
            };
            let made = library.document_regenerate(id, &options, &key, &CancelToken::default())?;
            Reply::Regenerated(Box::new(made))
        }
    })
}
