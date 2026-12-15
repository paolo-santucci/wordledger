use wl_backend_api::{
    BusinessBackend, CancelToken, CivilDate, ClientId, CreditNoteId, CreditNotePatch,
    CreditNoteQuery, DocumentStatus, IssueCreditNote, NewCreditNoteDraft, RecordId, VoidDocument,
};

use crate::args::{
    Confirmation, Create, Key, Original, Paging, Revised, Target, Update, Void, civil_date,
    document_status, record_id,
};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(CreditNotes {
    List(List) => CreditNoteList,
    Show(Target) => CreditNoteGet,
    #[command(subcommand)]
    Draft(Drafts),
    Issue(Issue) => CreditNoteIssue,
    Void(Void) => CreditNoteVoid,
});

subcommands!(Drafts {
    Create(Create) => CreditNoteCreateDraft,
    Update(Update) => CreditNoteUpdateDraft,
    Discard(Revised) => CreditNoteDiscardDraft,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    /// draft, issued or void.
    #[arg(long, value_parser = document_status)]
    status: Option<DocumentStatus>,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Issue {
    #[command(flatten)]
    record: Revised,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    issue_on: CivilDate,
    #[command(flatten)]
    original: Original,
    #[command(flatten)]
    key: Key,
    #[command(flatten)]
    confirmation: Confirmation,
}

pub fn run<B: BusinessBackend>(backend: &B, action: CreditNotes) -> Result<Reply, Failure> {
    match action {
        CreditNotes::List(list) => {
            let query = CreditNoteQuery {
                client: list.client.map(ClientId),
                status: list.status,
            };
            Reply::of(&backend.list_credit_notes(&query, &list.page.request())?)
        }
        CreditNotes::Show(target) => Reply::of(&backend.credit_note(CreditNoteId(target.id))?),
        CreditNotes::Draft(action) => drafts(backend, action),
        CreditNotes::Issue(issue) => {
            let request = IssueCreditNote {
                document: issue.original.options(),
                issue_on: issue.issue_on,
            };
            let id = CreditNoteId(issue.record.target.id);
            let revision = issue.record.expected_revision;
            let key = issue.key.key();
            let execution = issue.confirmation.execution();
            let outcome = backend.issue_credit_note(
                id,
                revision,
                &request,
                key.as_ref(),
                execution,
                &CancelToken::default(),
            )?;
            Reply::of(&outcome)
        }
        CreditNotes::Void(void) => {
            let request = VoidDocument {
                voided_on: void.voided_on,
                reason: void.reason,
            };
            let id = CreditNoteId(void.record.target.id);
            let revision = void.record.expected_revision;
            let execution = void.confirmation.execution();
            Reply::of(&backend.void_credit_note(id, revision, &request, execution)?)
        }
    }
}

fn drafts<B: BusinessBackend>(backend: &B, action: Drafts) -> Result<Reply, Failure> {
    match action {
        Drafts::Create(create) => {
            let request: NewCreditNoteDraft =
                create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_credit_note_draft(&request, key.as_ref())?)
        }
        Drafts::Update(update) => {
            let patch: CreditNotePatch =
                update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = CreditNoteId(record.target.id);
            Reply::of(&backend.update_credit_note_draft(id, record.expected_revision, &patch)?)
        }
        Drafts::Discard(record) => {
            let id = CreditNoteId(record.target.id);
            Reply::of(&backend.discard_credit_note_draft(id, record.expected_revision)?)
        }
    }
}
