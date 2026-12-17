use wl_backend_api::{
    BackendError, BillableQuery, BusinessBackend, CalculateInvoice, CancelToken, CivilDate,
    ClientId, InvoiceDraftPatch, InvoiceId, InvoiceQuery, IssueInvoice, LegacyInvoiceId,
    NewInvoiceDraft, ProjectId, RateInput, RecordId, VoidDocument,
};

use crate::args::{
    Confirmation, Create, InputFile, Key, Original, Paging, Revised, Target, Update, Void,
    civil_date, document_status, record_id,
};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Invoices {
    List(List) => InvoiceList,
    Show(Target) => InvoiceGet,
    /// Jobs that can be put on an invoice.
    Billable(Billable) => InvoiceBillableJobs,
    /// Compute totals without storing them.
    Calculate(InputFile) => InvoiceCalculate,
    #[command(subcommand)]
    Draft(Drafts),
    /// Start a draft that replaces a void invoice.
    Correct(Correct) => InvoiceCorrect,
    Issue(Issue) => InvoiceIssue,
    Void(Void) => InvoiceVoid,
});

subcommands!(Drafts {
    Create(Create) => InvoiceCreateDraft,
    Update(Update) => InvoiceUpdateDraft,
    Discard(Revised) => InvoiceDiscardDraft,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    /// draft, issued or void.
    #[arg(long, value_parser = document_status)]
    status: Option<wl_backend_api::DocumentStatus>,
    #[arg(long)]
    overdue: bool,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Billable {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    #[arg(long, value_parser = record_id)]
    project: Option<RecordId>,
    /// Also the jobs that cannot be billed, with the reason.
    #[arg(long)]
    all: bool,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Correct {
    #[command(flatten)]
    record: Revised,
    #[command(flatten)]
    key: Key,
}

#[derive(Debug, clap::Args)]
pub struct Issue {
    #[command(flatten)]
    record: Revised,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    issue_on: CivilDate,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    due_on: Option<CivilDate>,
    /// Base-currency units per one unit of the invoice currency.
    #[arg(long, requires = "rate_on")]
    rate: Option<String>,
    #[arg(long, value_name = "DATE", value_parser = civil_date, requires = "rate")]
    rate_on: Option<CivilDate>,
    #[command(flatten)]
    original: Original,
    #[command(flatten)]
    key: Key,
    #[command(flatten)]
    confirmation: Confirmation,
}

impl Issue {
    fn request(&self) -> IssueInvoice {
        // clap guarantees that the rate and its date come together.
        let rate = self.rate.clone().zip(self.rate_on);
        IssueInvoice {
            document: self.original.options(),
            issue_on: self.issue_on,
            due_on: self.due_on,
            rate: rate.map(|(rate, rate_on)| RateInput {
                rate,
                rate_on,
                catalogue_rate: None,
            }),
        }
    }
}

pub fn run<B: BusinessBackend>(backend: &B, action: Invoices) -> Result<Reply, Failure> {
    match action {
        Invoices::List(list) => {
            let query = InvoiceQuery {
                client: list.client.map(ClientId),
                status: list.status,
                overdue_only: list.overdue,
                ..Default::default()
            };
            Reply::of(&backend.list_invoices(&query, &list.page.request())?)
        }
        Invoices::Show(target) => show(backend, target.id),
        Invoices::Billable(billable) => {
            let query = BillableQuery {
                client: billable.client.map(ClientId),
                project: billable.project.map(ProjectId),
                currency: None,
                include_excluded: billable.all,
            };
            Reply::of(&backend.billable_jobs(&query, &billable.page.request())?)
        }
        Invoices::Calculate(input) => {
            let request: CalculateInvoice = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.calculate_invoice(&request)?)
        }
        Invoices::Draft(action) => drafts(backend, action),
        Invoices::Correct(correct) => {
            let record = correct.record;
            let id = InvoiceId(record.target.id);
            let key = correct.key.key();
            Reply::of(&backend.correct_invoice(id, record.expected_revision, key.as_ref())?)
        }
        Invoices::Issue(issue) => {
            let request = issue.request();
            let id = InvoiceId(issue.record.target.id);
            let revision = issue.record.expected_revision;
            let key = issue.key.key();
            let execution = issue.confirmation.execution();
            Reply::of(&backend.issue_invoice(
                id,
                revision,
                &request,
                key.as_ref(),
                execution,
                &CancelToken::default(),
            )?)
        }
        Invoices::Void(void) => {
            let request = VoidDocument {
                voided_on: void.voided_on,
                reason: void.reason,
            };
            let id = InvoiceId(void.record.target.id);
            let revision = void.record.expected_revision;
            let execution = void.confirmation.execution();
            Reply::of(&backend.void_invoice(id, revision, &request, execution)?)
        }
    }
}

/// An invoice of before M4 is listed with the others and read by its own
/// operation.
fn show<B: BusinessBackend>(backend: &B, id: RecordId) -> Result<Reply, Failure> {
    match backend.invoice(InvoiceId(id)) {
        Err(BackendError::NotFound) => Reply::of(&backend.legacy_invoice(LegacyInvoiceId(id))?),
        found => Reply::of(&found?),
    }
}

fn drafts<B: BusinessBackend>(backend: &B, action: Drafts) -> Result<Reply, Failure> {
    match action {
        Drafts::Create(create) => {
            let request: NewInvoiceDraft =
                create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_invoice_draft(&request, key.as_ref())?)
        }
        Drafts::Update(update) => {
            let patch: InvoiceDraftPatch =
                update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = InvoiceId(record.target.id);
            Reply::of(&backend.update_invoice_draft(id, record.expected_revision, &patch)?)
        }
        Drafts::Discard(record) => {
            let id = InvoiceId(record.target.id);
            Reply::of(&backend.discard_invoice_draft(id, record.expected_revision)?)
        }
    }
}
