//! One request per operation that succeeds and one that is refused. The owner
//! prepares the records a request names, so both are valid apart from what the
//! refusal is about.

use std::{
    cell::{Cell, OnceCell},
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use wl_backend_api::{
    AccountQuery, AdjustmentKind, AllocationInput, AppliesTo, Backend, BackendError,
    BatchSelection, BillableQuery, BusinessBackend, BusinessSettingsAdmin, CalculateInvoice,
    CashAmounts, CashQuery, CashView, CatalogQuery, CivilDate, CivilDateTime, ClientId,
    ClientPatch, ClientQuery, ClientView, ContactPatch, ContactQuery, ConversionTarget, CopyPrices,
    CreditNoteId, CreditNotePatch, CreditNoteQuery, CreditNoteView, CreditScope, CrmBackend,
    DocumentKind, DocumentTarget, ExchangeRateView, Execution, ExportFormat, ExportRequest,
    FieldError, FieldId, FieldReason, FinanceBackend, FinanceSettingsAdmin, HistoryKind,
    HistoryPatch, HistoryQuery, IdempotencyKey, InvoiceBatchRequest, InvoiceDetail,
    InvoiceDraftPatch, InvoiceId, InvoiceQuery, IssueCreditNote, IssueInvoice, ItemPreview,
    ItemPricing, JobId, JobPatch, JobQuery, JobView, Membership, NewAdjustment, NewCashMovement,
    NewCashMovementDraft, NewClient, NewContact, NewCreditNoteDraft, NewExchangeRate,
    NewHistoryEntry, NewInvoiceDraft, NewJob, NewPrice, NewProject, NewQuote, NewService,
    NewServiceGroup, NewSpecialStatus, NewUnit, NewUnitRatio, NumberingId, NumberingInput,
    OperationId, Outcome, PageRequest, PartyKind, Patch, PathRejection, PaymentBatchItem,
    PaymentBatchRequest, PaymentId, PriceKey, PricePatch, PriceQuery, PricingBackend, PricingMode,
    ProjectPatch, ProjectQuery, ProjectView, QuoteBackend, QuoteDecision, QuoteItemInput,
    QuotePatch, QuoteQuery, QuoteView, RateChoice, RateKey, RateOverride, RateQuery, RecordId,
    RefundId, ReportKind, RequestProblem, ResetPeriod, Result, Reversal, RevisionRule,
    RuleViolation, ServiceGroupId, ServiceGroupPatch, ServiceId, ServicePatch, ServiceQuery,
    SettlementProposal, SpecialStatusPatch, StatusColour, SummaryQuery, UnitId, UnitKind,
    UnitPatch, UnitRatioPatch, UserConfirmed, ValuationQuery, VoidDocument, WorkBackend,
    WorkflowMode,
};
use wl_backend_api::{
    Associate, AssociateMode, BulkRename, CancelToken, DefaultChoice, DefaultScope,
    DocumentBackend, DocumentQuery, DocumentSettingsAdmin, DocumentType, FileAdmin, FileBackend,
    FileEntryView, FileQuery, FileResolution, FolderKind, FolderSettingsAdmin, FolderTemplateInput,
    GenerateDocument, IncidentQuery, Language, LegacyKind, LocalizedText, ParamValues, PdfFormat,
    PreviewRequest, PreviewSource, RecordKind, RecordRef, Regenerate, RenditionId, RescanScope,
    SaveWhat, TemplateAdmin, TemplateBackend, TemplateId, TemplateQuery, TemplateVersionId,
    TemplateVersionView, UserChosenPath, VirtualPath,
};
use wl_backend_local::GuiBackend;

mod backup;
mod calendar;
mod crm;
mod documents;
mod files;
mod finance;
mod knowledge;
mod migration;
mod pricing;
mod proposals;
mod quotes;
mod search;
mod templates;
mod time;
mod transfer;
mod work;

use calendar::calendar;
use crm::{clients, relations};
use documents::documents;
use files::files;
use finance::{batches, cash, credit_notes, invoices, numbering, rates, reports, settlements};
use knowledge::knowledge;
use migration::migration;
use pricing::{catalogue, prices, settings, units};
use quotes::quotes;
use search::search;
use templates::templates;
use time::time;
use transfer::transfer;
use work::{jobs, projects};

/// Added to a revision, gives one that no caller has read, even after the
/// success sample advanced the record.
const NEVER_READ: i64 = 100;

type Run<B> = Box<dyn FnOnce(&B) -> Result<()>>;

/// What an external caller can run: the business contract and the documents
/// and templates it may read. Both composed backends have all of it.
pub trait External: BusinessBackend + DocumentBackend + TemplateBackend {}

impl<T: BusinessBackend + DocumentBackend + TemplateBackend> External for T {}

/// How one request is made.
pub enum Call {
    /// The session pre-flight of an external adapter.
    Session,
    External(Run<dyn External>),
    /// Only the graphical interface has these methods.
    Owner(Run<GuiBackend>),
}

pub enum Refusal {
    /// The request has nothing that could be wrong: only access refuses it.
    AccessOnly,
    Request(Call, BackendError),
}

pub struct Sample {
    pub success: Call,
    pub refusal: Refusal,
}

fn external(run: impl FnOnce(&(dyn External + 'static)) -> Result<()> + 'static) -> Call {
    Call::External(Box::new(run))
}

fn owner(run: impl FnOnce(&GuiBackend) -> Result<()> + 'static) -> Call {
    Call::Owner(Box::new(run))
}

/// A request that works, and one refused with `error`.
fn both(success: Call, refusal: Call, error: BackendError) -> Sample {
    Sample {
        success,
        refusal: Refusal::Request(refusal, error),
    }
}

/// Plans, then confirms what the plan showed.
fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> Result<()> {
    match run(Execution::DryRun)? {
        Outcome::Planned(plan) => run(Execution::Confirm(plan.token)).map(drop),
        Outcome::Applied(_) => panic!("a dry run applied a change"),
    }
}

/// An id that no record has.
pub fn unknown<T: From<Unknown>>() -> T {
    T::from(Unknown)
}

pub struct Unknown;

macro_rules! unknown_ids {
    ($($id:ident),+) => {
        $(
            impl From<Unknown> for wl_backend_api::$id {
                fn from(_: Unknown) -> Self {
                    Self(RecordId::from_bytes([0xee; 16]))
                }
            }
        )+
    };
}

unknown_ids!(
    ClientId,
    ContactId,
    ServiceId,
    UnitId,
    PriceId,
    ProjectId,
    JobId,
    QuoteId,
    InvoiceId,
    CreditNoteId,
    PaymentId,
    RefundId,
    SettlementId,
    BatchId,
    RenditionId,
    TemplateId,
    TemplateVersionId,
    FileEntryId,
    FsOperationId,
    LegacySourceId
);

fn missing(field: FieldId) -> BackendError {
    BackendError::Validation(FieldError {
        field,
        reason: FieldReason::Required,
    })
}

fn page_of_none() -> (PageRequest, BackendError) {
    let page = PageRequest {
        limit: Some(0),
        cursor: None,
    };
    (page, BackendError::InvalidRequest(RequestProblem::PageSize))
}

fn date() -> CivilDate {
    CivilDate::parse("2001-02-03").unwrap()
}

fn date_time() -> CivilDateTime {
    CivilDateTime::parse("2001-02-03T04:05").unwrap()
}

fn key(name: &str) -> Option<IdempotencyKey> {
    // Every create sends its own key, so a repeated run creates again.
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    Some(IdempotencyKey(format!("{name}-{nanos}")))
}

pub fn new_client(name: &str) -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: name.into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

fn new_contact(client: ClientId, name: &str) -> NewContact {
    NewContact {
        client,
        salutation: None,
        name: name.into(),
        role: None,
        notes: None,
        emails: Vec::new(),
        phones: Vec::new(),
    }
}

fn new_entry(client: ClientId, text: &str) -> NewHistoryEntry {
    NewHistoryEntry {
        client,
        kind: HistoryKind::Note,
        occurred_on: date(),
        text: text.into(),
        due_on: None,
    }
}

fn flat() -> ItemPricing {
    ItemPricing {
        mode: PricingMode::Flat,
        unit: None,
        quantity: None,
        conversion: None,
        rate: RateChoice::Manual("12.50".into()),
    }
}

fn new_job(client: ClientId, name: &str) -> NewJob {
    NewJob {
        client,
        project: None,
        contact: None,
        name: name.into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: flat(),
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    }
}

fn new_project(client: ClientId, name: &str) -> NewProject {
    NewProject {
        client,
        name: name.into(),
        description: None,
        start_at: None,
        deadline_at: None,
        special_statuses: Vec::new(),
    }
}

fn new_quote(client: ClientId, title: &str) -> NewQuote {
    NewQuote {
        client,
        contact: None,
        title: title.into(),
        currency: None,
        requested_on: None,
        answered_on: None,
        notes: None,
        items: vec![QuoteItemInput {
            id: None,
            name: "Item".into(),
            service_group: None,
            service: None,
            pricing: Some(flat()),
            notes: None,
        }],
    }
}

/// Creates, as the owner, the records that requests name.
pub struct World<'a> {
    gui: &'a GuiBackend,
    serial: Cell<u32>,
    /// Where the files of the samples are made.
    scratch: tempfile::TempDir,
    root_set: Cell<bool>,
    /// The original of the first invoice issued for a document, which no sample
    /// changes.
    original: OnceCell<RenditionId>,
}

impl<'a> World<'a> {
    pub fn new(gui: &'a GuiBackend) -> Self {
        Self {
            gui,
            serial: Cell::new(0),
            scratch: tempfile::tempdir().unwrap(),
            root_set: Cell::new(false),
            original: OnceCell::new(),
        }
    }

    /// A new, empty folder of the scratch space.
    fn scratch(&self, role: &str) -> PathBuf {
        self.serial.set(self.serial.get() + 1);
        let path = self
            .scratch
            .path()
            .join(format!("{role}-{}", self.serial.get()));
        fs::create_dir_all(&path).unwrap();
        path.canonicalize().unwrap()
    }

    /// The Business root in use, set on first use.
    fn business_root(&self) -> PathBuf {
        if !self.root_set.replace(true) {
            let root = chosen(self.scratch("business"));
            self.gui.business_root_set(&root).unwrap();
        }
        let root = self.gui.folder_settings().unwrap().root;
        PathBuf::from(root.expect("a Business root").path_display)
    }

    fn client_record(&self) -> RecordRef {
        RecordRef {
            kind: RecordKind::Client,
            id: self.client().id.0,
            code: None,
            number: None,
        }
    }

    /// A new client with a folder in the Business root.
    fn foldered(&self) -> RecordRef {
        self.business_root();
        let record = self.client_record();
        self.gui.folders_ensure(record.clone()).unwrap();
        record
    }

    /// A new file of the scratch space.
    fn source_file(&self) -> UserChosenPath {
        let path = self.scratch("source").join("note.txt");
        fs::write(&path, "Synthetic note\n").unwrap();
        chosen(path)
    }

    fn associated(&self, record: &RecordRef, mode: AssociateMode) -> FileEntryView {
        let request = Associate {
            record: record.clone(),
            sources: vec![self.source_file()],
            mode,
            include_content: false,
            subfolder: None,
            on_conflict: None,
        };
        let done = self.gui.files_associate(&request).unwrap();
        done.applied.into_iter().next().expect("one file entry")
    }

    /// A new client with a folder, and a file copied into it.
    fn filed(&self) -> (RecordRef, FileEntryView) {
        let record = self.foldered();
        let entry = self.associated(&record, AssociateMode::Copy);
        (record, entry)
    }

    fn linked(&self) -> FileEntryView {
        self.associated(&self.foldered(), AssociateMode::Link)
    }

    /// A copied file that is gone from the disk: deleting or restoring it never
    /// reaches the desktop's trash.
    fn lost(&self) -> FileEntryView {
        let entry = self.filed().1;
        let path = entry.row.relative_path.as_deref().unwrap();
        fs::remove_file(self.business_root().join(path)).unwrap();
        entry
    }

    /// The original of an issued invoice. The first call issues it, and every
    /// later one reuses it, because rendering is slow.
    pub fn rendition(&self) -> RenditionId {
        *self.original.get_or_init(|| {
            let invoice = self.issued();
            let record = RecordRef {
                kind: RecordKind::Invoice,
                id: invoice.id.0,
                code: None,
                number: None,
            };
            let query = DocumentQuery {
                record: Some(record),
                ..DocumentQuery::default()
            };
            self.gui.document_list(&query).unwrap().rows[0].id
        })
    }

    fn builtin_template(&self) -> TemplateId {
        let query = TemplateQuery {
            doc_type: Some(DocumentType::Invoice),
            page: PageRequest::default(),
        };
        self.gui.template_list(&query).unwrap().rows.remove(0).id
    }

    fn builtin_version(&self) -> TemplateVersionId {
        let view = self.gui.template_get(self.builtin_template()).unwrap();
        view.versions[0].reference.version
    }

    /// A draft of a new template.
    fn template_draft(&self) -> TemplateVersionView {
        let name = self.name();
        let name = LocalizedText {
            it: name.clone(),
            en: name,
        };
        self.gui
            .template_derive(self.builtin_version(), name)
            .unwrap()
    }

    fn checked_out(&self) -> TemplateVersionView {
        let draft = self.template_draft();
        let id = draft.reference.version;
        self.gui.template_checkout(id, draft.revision).unwrap();
        draft
    }

    /// A name no earlier record has.
    fn name(&self) -> String {
        self.serial.set(self.serial.get() + 1);
        format!("Synthetic {}", self.serial.get())
    }

    pub fn client(&self) -> ClientView {
        let request = new_client(&self.name());
        self.gui.create_client(&request, None).unwrap()
    }

    fn prospect(&self) -> ClientView {
        let request = NewClient {
            kind: PartyKind::Prospect,
            ..new_client(&self.name())
        };
        self.gui.create_client(&request, None).unwrap()
    }

    fn contact(&self) -> wl_backend_api::ContactView {
        let request = new_contact(self.client().id, &self.name());
        self.gui.create_contact(&request, None).unwrap()
    }

    fn entry(&self) -> wl_backend_api::HistoryEntryView {
        let request = new_entry(self.client().id, &self.name());
        self.gui.create_history_entry(&request, None).unwrap()
    }

    fn group(&self) -> wl_backend_api::ServiceGroupView {
        let request = NewServiceGroup {
            parent: None,
            name: self.name(),
        };
        self.gui.create_service_group(&request, None).unwrap()
    }

    fn new_service(&self, group: ServiceGroupId) -> NewService {
        NewService {
            group,
            name: self.name(),
            service_type: "translation".into(),
            source_language: None,
            target_language: None,
        }
    }

    fn service(&self) -> wl_backend_api::ServiceView {
        let request = self.new_service(self.group().id);
        self.gui.create_service(&request, None).unwrap()
    }

    fn new_unit(&self) -> NewUnit {
        NewUnit {
            kind: UnitKind::Words,
            name: self.name(),
        }
    }

    fn unit(&self) -> wl_backend_api::UnitView {
        let request = self.new_unit();
        applied(self.gui.create_unit(&request, None, by_owner()))
    }

    fn new_ratio(&self) -> NewUnitRatio {
        NewUnitRatio {
            from: self.unit().id,
            to: self.unit().id,
            ratio: "2".into(),
        }
    }

    fn ratio(&self) -> wl_backend_api::UnitRatioView {
        let request = self.new_ratio();
        applied(self.gui.create_ratio(&request, None, by_owner()))
    }

    /// A general price for a new service and unit.
    pub fn new_price(&self, unit_price: &str) -> NewPrice {
        let service: ServiceId = self.service().id;
        let unit: UnitId = self.unit().id;
        NewPrice {
            client: None,
            service,
            unit,
            currency: "EUR".into(),
            unit_price: unit_price.into(),
        }
    }

    fn price(&self) -> wl_backend_api::PriceView {
        let request = self.new_price("0.1");
        applied(self.gui.create_price(&request, None, by_owner()))
    }

    fn special_status(&self) -> wl_backend_api::SpecialStatusView {
        let request = self.new_status();
        self.gui.define_special_status(&request).unwrap()
    }

    fn new_status(&self) -> NewSpecialStatus {
        NewSpecialStatus {
            name: self.name(),
            colour: StatusColour::Amber,
            applies_to: AppliesTo::Both,
        }
    }

    fn project(&self) -> ProjectView {
        let request = new_project(self.client().id, &self.name());
        self.gui.create_project(&request, None).unwrap()
    }

    pub fn job(&self, client: ClientId) -> JobView {
        let request = new_job(client, &self.name());
        self.gui.create_job(&request, None).unwrap()
    }

    fn quote(&self) -> QuoteView {
        let request = new_quote(self.client().id, &self.name());
        self.gui.create_quote(&request, None).unwrap()
    }

    fn accepted_quote(&self) -> QuoteView {
        let quote = self.quote();
        self.gui
            .decide_quote(quote.id, quote.revision, QuoteDecision::Accept)
            .unwrap()
    }

    fn billable_job(&self, client: ClientId) -> JobId {
        let job = self.job(client);
        let done = self.gui.complete_job(job.id, job.revision, date_time());
        done.unwrap().id
    }

    /// A draft of 12.50 EUR for a new client.
    fn new_draft(&self) -> NewInvoiceDraft {
        let client = self.client().id;
        NewInvoiceDraft {
            client,
            currency: "EUR".into(),
            jobs: vec![self.billable_job(client)],
            components: Vec::new(),
            notes: None,
            due_on: None,
        }
    }

    fn draft(&self) -> InvoiceDetail {
        let request = self.new_draft();
        self.gui.create_invoice_draft(&request, None).unwrap()
    }

    fn issued(&self) -> InvoiceDetail {
        let draft = self.draft();
        done(|ex| {
            let request = issue_request();
            self.gui.issue_invoice(
                draft.id,
                draft.revision,
                &request,
                None,
                ex,
                &wl_backend_api::CancelToken::default(),
            )
        })
    }

    fn voided(&self) -> InvoiceDetail {
        let issued = self.issued();
        done(|ex| {
            self.gui
                .void_invoice(issued.id, issued.revision, &void_request(), ex)
        })
    }

    fn payment(&self, request: &NewCashMovement) -> CashView {
        done(|ex| self.gui.record_payment(request, None, ex))
    }

    fn refund(&self, request: &NewCashMovement) -> CashView {
        done(|ex| self.gui.record_refund(request, None, ex))
    }

    /// An issued invoice and a payment of it that nothing is allocated from.
    fn open_payment(&self) -> (InvoiceDetail, CashView) {
        let invoice = self.issued();
        let payment = self.payment(&movement(invoice.client, Vec::new()));
        (invoice, payment)
    }

    /// A paid invoice and its payment.
    fn paid(&self) -> (InvoiceDetail, CashView) {
        let invoice = self.issued();
        let allocation = to_invoice(invoice.id);
        let payment = self.payment(&movement(invoice.client, vec![allocation]));
        (self.gui.invoice(invoice.id).unwrap(), payment)
    }

    fn credit_draft_of(&self, invoice: InvoiceId) -> CreditNoteView {
        let request = new_credit(invoice);
        self.gui.create_credit_note_draft(&request, None).unwrap()
    }

    fn credit_draft(&self) -> CreditNoteView {
        self.credit_draft_of(self.issued().id)
    }

    fn issued_credit_of(&self, invoice: InvoiceId) -> CreditNoteView {
        let draft = self.credit_draft_of(invoice);
        let (id, revision) = (CreditNoteId(draft.row.id.id), draft.row.revision);
        done(|ex| {
            let request = IssueCreditNote {
                document: crate::profile::issuing::options(),
                issue_on: date(),
            };
            self.gui.issue_credit_note(
                id,
                revision,
                &request,
                None,
                ex,
                &wl_backend_api::CancelToken::default(),
            )
        })
    }

    /// The client of a paid invoice that was then credited in full, and the
    /// credit note, which is now to be refunded.
    fn refundable(&self) -> (ClientId, CreditNoteId) {
        let (invoice, _) = self.paid();
        let credit = self.issued_credit_of(invoice.id);
        (invoice.client, CreditNoteId(credit.row.id.id))
    }

    /// A refund that nothing is allocated from, and the credit it can repay.
    fn open_refund(&self) -> (CreditNoteId, CashView) {
        let (client, credit) = self.refundable();
        (credit, self.refund(&movement(client, Vec::new())))
    }

    /// A rate on a date no earlier record has.
    fn new_rate(&self) -> NewExchangeRate {
        self.serial.set(self.serial.get() + 1);
        let day = self.serial.get();
        let (year, month, day) = (1980 + day / 336, day / 28 % 12 + 1, day % 28 + 1);
        NewExchangeRate {
            currency: "USD".into(),
            rate: "0.9".into(),
            rate_on: CivilDate::parse(&format!("{year:04}-{month:02}-{day:02}")).unwrap(),
            note: None,
        }
    }

    fn rate(&self) -> ExchangeRateView {
        let request = self.new_rate();
        done(|ex| self.gui.add_rate(&request, None, ex))
    }

    /// A sequence of a new client.
    fn new_sequence(&self) -> NumberingInput {
        let client = self.client().id;
        self.serial.set(self.serial.get() + 1);
        NumberingInput {
            kind: DocumentKind::Invoice,
            client: Some(client),
            prefix: format!("S{}-{{YYYY}}-", self.serial.get()),
            suffix: String::new(),
            min_digits: 4,
            reset: ResetPeriod::Yearly,
        }
    }

    /// A client sequence, which needs the global one that an issue creates.
    fn sequence(&self) -> (NumberingInput, NumberingId, i64) {
        self.issued();
        let input = self.new_sequence();
        let view = self.gui.define_numbering(&input).unwrap();
        (input, view.id.unwrap(), view.revision.unwrap())
    }

    /// One more record in every list; contacts and history under `client`.
    pub fn one_of_each(&self, client: ClientId) {
        // Lists keyed by creation time have millisecond resolution.
        thread::sleep(Duration::from_millis(3));
        let contact = new_contact(client, &self.name());
        self.gui.create_contact(&contact, None).unwrap();
        let entry = new_entry(client, &self.name());
        self.gui.create_history_entry(&entry, None).unwrap();
        self.price();
        self.ratio();
        self.special_status();
        self.project();
        self.job(client);
        self.quote();
    }
}

/// Plans, confirms and returns what was applied.
fn done<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    match run(Execution::DryRun).unwrap() {
        Outcome::Planned(plan) => applied(run(Execution::Confirm(plan.token))),
        Outcome::Applied(value) => panic!("a dry run applied {value:?}"),
    }
}

fn issue_request() -> IssueInvoice {
    IssueInvoice {
        document: crate::profile::issuing::options(),
        issue_on: date(),
        due_on: None,
        rate: None,
    }
}

fn void_request() -> VoidDocument {
    VoidDocument {
        voided_on: date(),
        reason: "Synthetic".into(),
    }
}

fn reversal() -> Reversal {
    Reversal {
        effective_on: date(),
        reason: "Synthetic".into(),
    }
}

fn to_invoice(invoice: InvoiceId) -> AllocationInput {
    allocation(DocumentTarget::Invoice(invoice))
}

fn allocation(document: DocumentTarget) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: "12.50".into(),
        cash_amount: None,
        effective_on: None,
    }
}

/// 12.50 EUR received from or paid to `client`.
fn movement(client: ClientId, allocations: Vec<AllocationInput>) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: "EUR".into(),
        date: date(),
        amounts: CashAmounts::Gross("12.50".into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations,
    }
}

fn new_credit(invoice: InvoiceId) -> NewCreditNoteDraft {
    NewCreditNoteDraft {
        invoice,
        scope: CreditScope::Remainder,
        notes: None,
    }
}

fn adjustment(invoice: InvoiceId) -> NewAdjustment {
    NewAdjustment {
        invoice,
        kind: AdjustmentKind::WriteOff,
        amount: "1.00".into(),
        effective_on: date(),
        reason: "Synthetic".into(),
    }
}

fn by_owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn applied<T: std::fmt::Debug>(outcome: Result<Outcome<T>>) -> T {
    match outcome.unwrap() {
        Outcome::Applied(value) => value,
        Outcome::Planned(plan) => panic!("not applied: {plan:?}"),
    }
}

/// Why an operation has no sample. Each is the owner's alone, so the matrix
/// checks instead that no external interface offers it in any mode. The set is
/// closed: a reason that fits none of these is a sample to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExemptionReason {
    /// Hands a file to the desktop's own application, which a test must not
    /// start on the machine that runs it.
    DesktopAction,
    /// Takes a path the owner chose in a dialog, which no test can answer.
    GuiOnlyChooserInput,
    /// Repairs or captures what only the owner's maintenance run can reach, for
    /// example a record issued before documents existed: no operation makes
    /// one, because the issue itself freezes the facts.
    GuiOnlyMaintenance,
    /// Keeps what the graphical interface alone remembers (saved views):
    /// `ViewAdmin` is implemented by the GUI backend, and no `Backend`
    /// method answers a call for CLI or MCP to sample.
    GuiOnlyView,
}

impl ExemptionReason {
    pub const ALL: [Self; 4] = [
        Self::DesktopAction,
        Self::GuiOnlyChooserInput,
        Self::GuiOnlyMaintenance,
        Self::GuiOnlyView,
    ];
}

/// An operation with no sample, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exemption {
    pub reason: ExemptionReason,
}

const fn exempt(reason: ExemptionReason) -> Exemption {
    Exemption { reason }
}

pub const EXEMPT: &[(OperationId, Exemption)] = &[
    (
        OperationId::DocumentOpen,
        exempt(ExemptionReason::DesktopAction),
    ),
    (
        OperationId::DocumentPrint,
        exempt(ExemptionReason::DesktopAction),
    ),
    (
        OperationId::FileOpen,
        exempt(ExemptionReason::DesktopAction),
    ),
    (
        OperationId::DocumentCaptureFacts,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
    (OperationId::ViewList, exempt(ExemptionReason::GuiOnlyView)),
    (OperationId::ViewSave, exempt(ExemptionReason::GuiOnlyView)),
    (
        OperationId::ViewRename,
        exempt(ExemptionReason::GuiOnlyView),
    ),
    (
        OperationId::ViewDelete,
        exempt(ExemptionReason::GuiOnlyView),
    ),
    (
        OperationId::SearchRebuild,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
    (
        OperationId::TimerRecover,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
    (
        OperationId::TimeEntryApply,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
    (
        OperationId::KbResolveConflict,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
    (
        OperationId::KbAttach,
        exempt(ExemptionReason::GuiOnlyChooserInput),
    ),
    (
        OperationId::MigrationSignoff,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
    (
        OperationId::MigrationAbandon,
        exempt(ExemptionReason::GuiOnlyMaintenance),
    ),
];

/// PENDING(W1): operations without a conformance sample yet. Unlike [EXEMPT]
/// the interfaces do offer them, so the matrix skips them until the sample
/// exists. None is left: TASK-27 gave the proposal operations theirs.
pub const PENDING_W1: &[OperationId] = &[];

/// How the conformance suite covers an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// `sample` returns a success and a refusal.
    Sampled,
    Exempt(Exemption),
    /// PENDING(W1): the sample is still to be written.
    Pending,
}

/// What the tables above say about `op`; nothing else decides it.
pub fn coverage(op: OperationId) -> Coverage {
    if let Some((_, exemption)) = EXEMPT.iter().find(|(exempt, _)| *exempt == op) {
        return Coverage::Exempt(*exemption);
    }
    if PENDING_W1.contains(&op) {
        return Coverage::Pending;
    }
    Coverage::Sampled
}

pub fn is_exempt(op: OperationId) -> bool {
    coverage(op) != Coverage::Sampled
}

/// Whether nothing in a request for `op` could be wrong, so that only access
/// refuses it: no revision, no key, and no field an external caller may send.
pub fn takes_no_request(op: OperationId) -> bool {
    let spec = op.spec();
    spec.revision == RevisionRule::None
        && !spec.keyed
        && spec.cli_fields.is_empty()
        && spec.mcp_fields.is_empty()
}

/// The samples of `op`. The match has no wildcard: a new operation does not
/// compile until it has both.
pub fn sample(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::DocumentOpen
        | Op::DocumentPrint
        | Op::FileOpen
        | Op::DocumentCaptureFacts
        | Op::ViewList
        | Op::ViewSave
        | Op::ViewRename
        | Op::ViewDelete
        | Op::SearchRebuild
        | Op::TimerRecover
        | Op::TimeEntryApply
        | Op::KbResolveConflict
        | Op::KbAttach
        | Op::MigrationSignoff
        | Op::MigrationAbandon => {
            panic!("{} is exempt and has no sample", op.code())
        }
        Op::MigrationInventory | Op::MigrationDryRun | Op::MigrationStage | Op::MigrationReport => {
            migration(op, world)
        }
        Op::SearchRecords => search(op, world),
        Op::DashboardGet
        | Op::CalendarRange
        | Op::ReminderList
        | Op::ReminderSave
        | Op::ReminderDismiss => calendar(op, world),
        Op::TimerGet
        | Op::TimerStart
        | Op::TimerPause
        | Op::TimerResume
        | Op::TimerStop
        | Op::TimeEntryList
        | Op::TimeEntryCorrect => time(op, world),
        Op::KbList | Op::KbGet | Op::KbSave | Op::KbDelete => knowledge(op, world),
        Op::ExportRecords | Op::ImportDryRun | Op::ImportGet | Op::ImportRun => transfer(op, world),
        Op::ProposalSimulate
        | Op::ProposalList
        | Op::ProposalGet
        | Op::ProposalCreate
        | Op::ProposalApprove
        | Op::ProposalReject
        | Op::ProposalExecute => proposals::proposals(op, world),
        Op::DocumentList
        | Op::DocumentGet
        | Op::DocumentPreview
        | Op::DocumentVerify
        | Op::DocumentExportPdf
        | Op::DocumentExportBundle
        | Op::DocumentRegenerate
        | Op::DocumentGenerate
        | Op::DocumentSaveAs
        | Op::IssuerGet
        | Op::IssuerSave
        | Op::ValidatorStatus
        | Op::ValidatorSet => documents(op, world),
        Op::TemplateList
        | Op::TemplateGet
        | Op::TemplateResolve
        | Op::TemplateVariables
        | Op::TemplateHighlight
        | Op::TemplateCheck
        | Op::TemplateDraftFileGet
        | Op::TemplateDraftFilePut
        | Op::TemplateExport
        | Op::TemplateDerive
        | Op::TemplateCustomize
        | Op::TemplateCheckout
        | Op::TemplateReload
        | Op::TemplatePromote
        | Op::TemplateDiscardDraft
        | Op::TemplateImport
        | Op::TemplateSetDefault
        | Op::LegacyCatalogue
        | Op::LegacyMap => templates(op, world),
        Op::FilesList
        | Op::FileGet
        | Op::FoldersGet
        | Op::FolderTemplateList
        | Op::FileIncidentList
        | Op::BusinessRootSet
        | Op::FolderTemplateSave
        | Op::FoldersEnsure
        | Op::FolderAdopt
        | Op::FilesAssociate
        | Op::FilesRescan
        | Op::FilesReconcile
        | Op::FileRemoveReference
        | Op::FileSetBackupInclusion
        | Op::FileRestoreWorkingCopy
        | Op::FileDelete
        | Op::RelocationCleanup
        | Op::RelocationRun
        | Op::FoldersBulkRename
        | Op::FilesRecover
        | Op::FilesSweepOrphans => files(op, world),
        Op::SessionCheck => Sample {
            success: Call::Session,
            refusal: Refusal::AccessOnly,
        },
        Op::DemoRead | Op::DemoIncrement => demo(op, world),
        Op::ClientList
        | Op::ClientGet
        | Op::ClientCreate
        | Op::ClientUpdate
        | Op::ClientConvertProspect
        | Op::ClientArchive
        | Op::ClientUnarchive => clients(op, world),
        Op::ContactList
        | Op::ContactGet
        | Op::ContactCreate
        | Op::ContactUpdate
        | Op::ContactArchive
        | Op::ContactUnarchive
        | Op::HistoryList
        | Op::HistoryCreate
        | Op::HistoryUpdate => relations(op, world),
        Op::ServiceGroupList
        | Op::ServiceGroupCreate
        | Op::ServiceGroupUpdate
        | Op::ServiceGroupArchive
        | Op::ServiceGroupUnarchive
        | Op::ServiceList
        | Op::ServiceGet
        | Op::ServiceCreate
        | Op::ServiceUpdate
        | Op::ServiceArchive
        | Op::ServiceUnarchive => catalogue(op, world),
        Op::UnitList
        | Op::UnitCreate
        | Op::UnitUpdate
        | Op::UnitArchive
        | Op::UnitUnarchive
        | Op::RatioList
        | Op::RatioCreate
        | Op::RatioUpdate
        | Op::RatioArchive => units(op, world),
        Op::PriceList
        | Op::PriceGet
        | Op::PriceResolve
        | Op::PricePreviewItem
        | Op::PriceCreate
        | Op::PriceUpdate
        | Op::PriceArchive
        | Op::PriceUnarchive
        | Op::PriceCopyToClient => prices(op, world),
        Op::WorkflowGet
        | Op::WorkflowSet
        | Op::SpecialStatusList
        | Op::SpecialStatusDefine
        | Op::SpecialStatusUpdate
        | Op::SpecialStatusArchive => settings(op, world),
        Op::ProjectList
        | Op::ProjectGet
        | Op::ProjectCreate
        | Op::ProjectUpdate
        | Op::ProjectComplete
        | Op::ProjectReopen
        | Op::ProjectCancel => projects(op, world),
        Op::JobList
        | Op::JobGet
        | Op::JobCreate
        | Op::JobUpdate
        | Op::JobComplete
        | Op::JobReopen
        | Op::JobReassign
        | Op::JobCancel => jobs(op, world),
        Op::QuoteList
        | Op::QuoteGet
        | Op::QuoteCreate
        | Op::QuoteUpdate
        | Op::QuoteDecide
        | Op::QuoteClone
        | Op::QuoteConvert => quotes(op, world),
        Op::FinanceToday
        | Op::InvoiceList
        | Op::InvoiceGet
        | Op::InvoiceBillableJobs
        | Op::InvoiceCalculate
        | Op::InvoiceCreateDraft
        | Op::InvoiceUpdateDraft
        | Op::InvoiceDiscardDraft
        | Op::InvoiceIssue
        | Op::InvoiceVoid
        | Op::InvoiceCorrect => invoices(op, world),
        Op::CreditNoteList
        | Op::CreditNoteGet
        | Op::CreditNoteCreateDraft
        | Op::CreditNoteUpdateDraft
        | Op::CreditNoteDiscardDraft
        | Op::CreditNoteIssue
        | Op::CreditNoteVoid => credit_notes(op, world),
        Op::PaymentList
        | Op::PaymentGet
        | Op::PaymentRecord
        | Op::PaymentAllocate
        | Op::PaymentReverse
        | Op::RefundList
        | Op::RefundGet
        | Op::RefundRecord
        | Op::RefundAllocate
        | Op::RefundReverse => cash(op, world),
        Op::SettlementGet
        | Op::SettlementSimulate
        | Op::SettlementReverse
        | Op::AdjustmentRecord => settlements(op, world),
        Op::AccountGet
        | Op::AccountActivity
        | Op::FinanceSummary
        | Op::FinanceRealizedFx
        | Op::FinanceValuation
        | Op::FinanceExport
        | Op::FinanceSaveExport => reports(op, world),
        Op::FxRateList | Op::FxRateSuggest | Op::FxRateAdd | Op::FxRateSupersede => {
            rates(op, world)
        }
        Op::BatchInvoicePreview
        | Op::BatchInvoiceCommit
        | Op::BatchPaymentPreview
        | Op::BatchPaymentCommit
        | Op::BatchGet => batches(op, world),
        Op::NumberingList
        | Op::NumberingDefine
        | Op::NumberingUpdate
        | Op::NumberingArchive
        | Op::NumberingSetNext
        | Op::SettingsSetBaseCurrency
        | Op::SettingsGetBaseCurrency => numbering(op, world),
    }
}

fn demo(op: OperationId, world: &World) -> Sample {
    if op == OperationId::DemoRead {
        return Sample {
            success: external(|b| b.read_demo().map(drop)),
            refusal: Refusal::AccessOnly,
        };
    }
    let revision = world.gui.read_demo().unwrap().revision;
    both(
        // Reads the revision when run: the sample is run once per caller.
        external(|b| {
            let revision = b.read_demo()?.revision;
            b.increment_demo(revision).map(drop)
        }),
        external(move |b| b.increment_demo(revision + NEVER_READ).map(drop)),
        BackendError::Conflict,
    )
}

/// A list, and the same list refused for its page size.
fn paged(run: impl Fn(&dyn External, &PageRequest) -> Result<()> + Copy + 'static) -> Sample {
    let (page, error) = page_of_none();
    both(
        external(move |b| run(b, &PageRequest::default())),
        external(move |b| run(b, &page)),
        error,
    )
}

/// A request that names a record, and one naming a record that is not there.
fn found<I: From<Unknown> + Copy + 'static>(
    id: I,
    run: impl Fn(&dyn External, I) -> Result<()> + Copy + 'static,
) -> Sample {
    both(
        external(move |b| run(b, id)),
        external(move |b| run(b, unknown())),
        BackendError::NotFound,
    )
}

/// A change of a record at the revision read, and at one never read.
fn revised(seen: i64, run: impl Fn(&dyn External, i64) -> Result<()> + Clone + 'static) -> Sample {
    let stale = run.clone();
    both(
        external(move |b| run(b, seen)),
        external(move |b| stale(b, seen + NEVER_READ)),
        BackendError::Conflict,
    )
}

fn chosen(path: impl Into<PathBuf>) -> UserChosenPath {
    UserChosenPath::new(path.into())
}

/// A client that no one created.
fn unknown_record() -> RecordRef {
    let client: ClientId = unknown();
    RecordRef {
        kind: RecordKind::Client,
        id: client.0,
        code: None,
        number: None,
    }
}

/// Like [`paged`], for a method of the graphical interface alone.
fn owner_paged(run: impl Fn(&GuiBackend, &PageRequest) -> Result<()> + Copy + 'static) -> Sample {
    let (page, error) = page_of_none();
    both(
        owner(move |b| run(b, &PageRequest::default())),
        owner(move |b| run(b, &page)),
        error,
    )
}

/// Like [`found`], for a method of the graphical interface alone.
fn owner_found<I: From<Unknown> + Copy + 'static>(
    id: I,
    run: impl Fn(&GuiBackend, I) -> Result<()> + Copy + 'static,
) -> Sample {
    both(
        owner(move |b| run(b, id)),
        owner(move |b| run(b, unknown())),
        BackendError::NotFound,
    )
}

/// Like [`revised`], for a method of the graphical interface alone.
fn owner_revised(
    seen: i64,
    run: impl Fn(&GuiBackend, i64) -> Result<()> + Clone + 'static,
) -> Sample {
    let stale = run.clone();
    both(
        owner(move |b| run(b, seen)),
        owner(move |b| stale(b, seen + NEVER_READ)),
        BackendError::Conflict,
    )
}
