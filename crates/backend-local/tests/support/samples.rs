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
    RefundId, ReportKind, RequestProblem, ResetPeriod, Result, Reversal, RuleViolation,
    ServiceGroupId, ServiceGroupPatch, ServiceId, ServicePatch, ServiceQuery, SettlementProposal,
    SpecialStatusPatch, StatusColour, SummaryQuery, UnitId, UnitKind, UnitPatch, UnitRatioPatch,
    UserConfirmed, ValuationQuery, VoidDocument, WorkBackend, WorkflowMode,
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
/// checks instead that no external interface offers it in any mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exemption {
    /// Hands a file to the desktop's own application, which a test must not
    /// start on the machine that runs it.
    DesktopApplication,
    /// Needs a record issued before documents existed. No operation makes one:
    /// the issue itself freezes the facts.
    PreDocumentRecord,
}

pub const EXEMPT: &[(OperationId, Exemption)] = &[
    (OperationId::DocumentOpen, Exemption::DesktopApplication),
    (OperationId::DocumentPrint, Exemption::DesktopApplication),
    (OperationId::FileOpen, Exemption::DesktopApplication),
    (
        OperationId::DocumentCaptureFacts,
        Exemption::PreDocumentRecord,
    ),
];

pub fn is_exempt(op: OperationId) -> bool {
    EXEMPT.iter().any(|(exempt, _)| *exempt == op)
}

/// The samples of `op`. The match has no wildcard: a new operation does not
/// compile until it has both.
pub fn sample(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::DocumentOpen | Op::DocumentPrint | Op::FileOpen | Op::DocumentCaptureFacts => {
            panic!("{} is exempt and has no sample", op.code())
        }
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

fn clients(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ClientList => {
            let (page, error) = page_of_none();
            let query = ClientQuery::default;
            both(
                external(move |b| b.list_clients(&query(), &PageRequest::default()).map(drop)),
                external(move |b| b.list_clients(&query(), &page).map(drop)),
                error,
            )
        }
        Op::ClientGet => {
            let id = world.client().id;
            both(
                external(move |b| b.client(id).map(drop)),
                external(|b| b.client(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ClientCreate => {
            let request = new_client(&world.name());
            both(
                external(move |b| b.create_client(&request, key("client").as_ref()).map(drop)),
                external(|b| b.create_client(&new_client(""), None).map(drop)),
                missing(FieldId::ClientName),
            )
        }
        Op::ClientUpdate => {
            let view = world.client();
            let patch = ClientPatch {
                name: Some(world.name()),
                ..ClientPatch::default()
            };
            let stale = patch.clone();
            both(
                external(move |b| b.update_client(view.id, view.revision, &patch).map(drop)),
                external(move |b| {
                    b.update_client(view.id, view.revision + NEVER_READ, &stale)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::ClientConvertProspect => {
            let view = world.prospect();
            both(
                external(move |b| b.convert_prospect(view.id, view.revision).map(drop)),
                external(move |b| {
                    b.convert_prospect(view.id, view.revision + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::ClientArchive => {
            let view = world.client();
            let archive = |revision: i64| {
                external(move |b| confirmed(|ex| b.archive_client(view.id, revision, ex)))
            };
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ClientUnarchive => {
            let view = world.client();
            let archived = applied(world.gui.archive_client(view.id, view.revision, by_owner()));
            let unarchive =
                |revision| external(move |b| b.unarchive_client(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a client operation"),
    }
}

/// Contacts and marketing history.
fn relations(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ContactList => {
            let query = ContactQuery {
                client: world.client().id,
                archived: Default::default(),
            };
            let (page, error) = page_of_none();
            let again = query.clone();
            both(
                external(move |b| b.list_contacts(&query, &PageRequest::default()).map(drop)),
                external(move |b| b.list_contacts(&again, &page).map(drop)),
                error,
            )
        }
        Op::ContactGet => {
            let id = world.contact().id;
            both(
                external(move |b| b.contact(id).map(drop)),
                external(|b| b.contact(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ContactCreate => {
            let client = world.client().id;
            let request = new_contact(client, &world.name());
            both(
                external(move |b| {
                    b.create_contact(&request, key("contact").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_contact(&new_contact(client, ""), None).map(drop)),
                missing(FieldId::ContactName),
            )
        }
        Op::ContactUpdate => {
            let view = world.contact();
            let update = |revision| {
                let patch = ContactPatch {
                    name: Some("Synthetic renamed".into()),
                    ..ContactPatch::default()
                };
                external(move |b| b.update_contact(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ContactArchive => {
            let view = world.contact();
            let archive =
                |revision| external(move |b| b.archive_contact(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ContactUnarchive => {
            let view = world.contact();
            let archived = world.gui.archive_contact(view.id, view.revision).unwrap();
            let unarchive =
                |revision| external(move |b| b.unarchive_contact(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::HistoryList => {
            let query = HistoryQuery {
                client: world.client().id,
                open_follow_ups_only: false,
            };
            let (page, error) = page_of_none();
            let again = query.clone();
            both(
                external(move |b| b.list_history(&query, &PageRequest::default()).map(drop)),
                external(move |b| b.list_history(&again, &page).map(drop)),
                error,
            )
        }
        Op::HistoryCreate => {
            let client = world.client().id;
            let request = new_entry(client, &world.name());
            both(
                external(move |b| {
                    b.create_history_entry(&request, key("history").as_ref())
                        .map(drop)
                }),
                external(move |b| {
                    b.create_history_entry(&new_entry(client, ""), None)
                        .map(drop)
                }),
                missing(FieldId::HistoryText),
            )
        }
        Op::HistoryUpdate => {
            let view = world.entry();
            let update = |revision| {
                let patch = HistoryPatch {
                    text: Some("Synthetic revised".into()),
                    ..HistoryPatch::default()
                };
                external(move |b| b.update_history_entry(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a contact or history operation"),
    }
}

/// Service groups and services.
fn catalogue(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ServiceGroupList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_service_groups(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_service_groups(&CatalogQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::ServiceGroupCreate => {
            let request = NewServiceGroup {
                parent: None,
                name: world.name(),
            };
            let empty = NewServiceGroup {
                parent: None,
                name: String::new(),
            };
            both(
                external(move |b| {
                    b.create_service_group(&request, key("group").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_service_group(&empty, None).map(drop)),
                missing(FieldId::ServiceGroupName),
            )
        }
        Op::ServiceGroupUpdate => {
            let view = world.group();
            let name = world.name();
            let update = |revision| {
                let patch = ServiceGroupPatch {
                    name: Some(name.clone()),
                    ..ServiceGroupPatch::default()
                };
                external(move |b| b.update_service_group(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceGroupArchive => {
            let view = world.group();
            let archive =
                |revision| external(move |b| b.archive_service_group(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceGroupUnarchive => {
            let view = world.group();
            let archived = world
                .gui
                .archive_service_group(view.id, view.revision)
                .unwrap();
            let unarchive = |revision| {
                external(move |b| b.unarchive_service_group(view.id, revision).map(drop))
            };
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_services(&ServiceQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_services(&ServiceQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ServiceGet => {
            let id = world.service().id;
            both(
                external(move |b| b.service(id).map(drop)),
                external(|b| b.service(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ServiceCreate => {
            let group = world.group().id;
            let request = world.new_service(group);
            let empty = NewService {
                name: String::new(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    b.create_service(&request, key("service").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_service(&empty, None).map(drop)),
                missing(FieldId::ServiceName),
            )
        }
        Op::ServiceUpdate => {
            let view = world.service();
            let name = world.name();
            let update = |revision| {
                let patch = ServicePatch {
                    name: Some(name.clone()),
                    ..ServicePatch::default()
                };
                external(move |b| b.update_service(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceArchive => {
            let view = world.service();
            let archive =
                |revision| external(move |b| b.archive_service(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceUnarchive => {
            let view = world.service();
            let archived = world.gui.archive_service(view.id, view.revision).unwrap();
            let unarchive =
                |revision| external(move |b| b.unarchive_service(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a catalogue operation"),
    }
}

/// Units and conversion ratios.
fn units(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::UnitList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_units(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_units(&CatalogQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::UnitCreate => {
            let request = world.new_unit();
            let empty = NewUnit {
                name: String::new(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("unit");
                    confirmed(|ex| b.create_unit(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_unit(&empty, None, ex))),
                missing(FieldId::UnitName),
            )
        }
        Op::UnitUpdate => {
            let view = world.unit();
            let name = world.name();
            let update = |revision| {
                let patch = UnitPatch {
                    name: Some(name.clone()),
                    ..UnitPatch::default()
                };
                external(move |b| confirmed(|ex| b.update_unit(view.id, revision, &patch, ex)))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::UnitArchive => {
            let view = world.unit();
            let archive =
                |revision| external(move |b| confirmed(|ex| b.archive_unit(view.id, revision, ex)));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::UnitUnarchive => {
            let view = world.unit();
            let archived = applied(world.gui.archive_unit(view.id, view.revision, by_owner()));
            let unarchive = |revision| {
                external(move |b| confirmed(|ex| b.unarchive_unit(view.id, revision, ex)))
            };
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::RatioList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_ratios(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_ratios(&CatalogQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::RatioCreate => {
            let request = world.new_ratio();
            let zero = NewUnitRatio {
                ratio: "0".into(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("ratio");
                    confirmed(|ex| b.create_ratio(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_ratio(&zero, None, ex))),
                BackendError::Validation(FieldError {
                    field: FieldId::RatioRatio,
                    reason: FieldReason::OutOfRange,
                }),
            )
        }
        Op::RatioUpdate => {
            let view = world.ratio();
            let update = |revision| {
                let patch = UnitRatioPatch {
                    ratio: Some("3".into()),
                    ..UnitRatioPatch::default()
                };
                external(move |b| confirmed(|ex| b.update_ratio(view.id, revision, &patch, ex)))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::RatioArchive => {
            let view = world.ratio();
            let archive = |revision| {
                external(move |b| confirmed(|ex| b.archive_ratio(view.id, revision, ex)))
            };
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a unit operation"),
    }
}

fn prices(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::PriceList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_prices(&PriceQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_prices(&PriceQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::PriceGet => {
            let id = world.price().id;
            both(
                external(move |b| b.price(id).map(drop)),
                external(|b| b.price(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::PriceResolve => {
            let price = world.price();
            let found = PriceKey {
                client: None,
                service: price.service,
                unit: price.unit,
                currency: price.currency.clone(),
            };
            let nowhere = PriceKey {
                currency: "XXX".into(),
                ..found.clone()
            };
            both(
                external(move |b| b.resolve_price(&found).map(drop)),
                external(move |b| b.resolve_price(&nowhere).map(drop)),
                BackendError::UnknownCurrency,
            )
        }
        Op::PricePreviewItem => {
            let preview = ItemPreview {
                client: world.client().id,
                currency: "EUR".into(),
                service: None,
                pricing: flat(),
            };
            let nobody = ItemPreview {
                client: unknown(),
                ..preview.clone()
            };
            both(
                external(move |b| b.preview_item(&preview).map(drop)),
                external(move |b| b.preview_item(&nobody).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::PriceCreate => {
            let request = world.new_price("0.1");
            let negative = NewPrice {
                unit_price: "-1".into(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("price");
                    confirmed(|ex| b.create_price(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_price(&negative, None, ex))),
                BackendError::Validation(FieldError {
                    field: FieldId::PriceUnitPrice,
                    reason: FieldReason::OutOfRange,
                }),
            )
        }
        Op::PriceUpdate => {
            let view = world.price();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = PricePatch {
                    unit_price: Some("0.2".into()),
                };
                external(move |b| confirmed(|ex| b.update_price(id, revision, &patch, ex)))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceArchive => {
            let view = world.price();
            let (id, seen) = (view.id, view.revision);
            let archive =
                |revision| external(move |b| confirmed(|ex| b.archive_price(id, revision, ex)));
            both(
                archive(seen),
                archive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceUnarchive => {
            let view = world.price();
            let archived = applied(world.gui.archive_price(view.id, view.revision, by_owner()));
            let (id, seen) = (archived.id, archived.revision);
            let unarchive =
                |revision| external(move |b| confirmed(|ex| b.unarchive_price(id, revision, ex)));
            both(
                unarchive(seen),
                unarchive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceCopyToClient => {
            let request = CopyPrices {
                client: world.client().id,
                sources: vec![world.price().id],
            };
            let nothing = CopyPrices {
                sources: vec![unknown()],
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("copy");
                    confirmed(|ex| b.copy_prices_to_client(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.copy_prices_to_client(&nothing, None, ex))),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a price operation"),
    }
}

/// The workflow mode and the special statuses.
fn settings(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::WorkflowGet => Sample {
            success: external(|b| b.workflow().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::WorkflowSet => {
            // Mixed stays, so projects and independent jobs remain possible.
            let revision = world.gui.workflow().unwrap().revision;
            let set = |revision| {
                owner(move |gui| {
                    gui.set_workflow_mode(WorkflowMode::Mixed, revision)
                        .map(drop)
                })
            };
            both(
                set(revision),
                set(revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::SpecialStatusList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_special_statuses(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_special_statuses(&CatalogQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::SpecialStatusDefine => {
            let request = world.new_status();
            let empty = NewSpecialStatus {
                name: String::new(),
                ..request.clone()
            };
            both(
                owner(move |gui| gui.define_special_status(&request).map(drop)),
                owner(move |gui| gui.define_special_status(&empty).map(drop)),
                missing(FieldId::SpecialStatusName),
            )
        }
        Op::SpecialStatusUpdate => {
            let view = world.special_status();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = SpecialStatusPatch {
                    colour: Some(StatusColour::Blue),
                    ..SpecialStatusPatch::default()
                };
                owner(move |gui| gui.update_special_status(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::SpecialStatusArchive => {
            let view = world.special_status();
            let (id, seen) = (view.id, view.revision);
            let archive =
                |revision| owner(move |gui| gui.archive_special_status(id, revision).map(drop));
            both(
                archive(seen),
                archive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a settings operation"),
    }
}

fn projects(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ProjectList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_projects(&ProjectQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_projects(&ProjectQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ProjectGet => {
            let id = world.project().id;
            both(
                external(move |b| b.project(id).map(drop)),
                external(|b| b.project(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ProjectCreate => {
            let client = world.client().id;
            let request = new_project(client, &world.name());
            both(
                external(move |b| {
                    b.create_project(&request, key("project").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_project(&new_project(client, ""), None).map(drop)),
                missing(FieldId::ProjectName),
            )
        }
        Op::ProjectUpdate => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = ProjectPatch {
                    name: Some("Synthetic renamed".into()),
                    ..ProjectPatch::default()
                };
                external(move |b| b.update_project(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectComplete => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let complete = |revision| {
                external(move |b| b.complete_project(id, revision, date_time()).map(drop))
            };
            both(
                complete(seen),
                complete(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectReopen => {
            let view = world.project();
            let completed = world
                .gui
                .complete_project(view.id, view.revision, date_time())
                .unwrap();
            let (id, seen) = (completed.id, completed.revision);
            let reopen = |revision| external(move |b| b.reopen_project(id, revision).map(drop));
            both(
                reopen(seen),
                reopen(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectCancel => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let cancel =
                |revision| external(move |b| confirmed(|ex| b.cancel_project(id, revision, ex)));
            both(
                cancel(seen),
                cancel(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a project operation"),
    }
}

fn jobs(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let fresh = || world.job(world.client().id);
    let seen = |job: JobView| -> (JobId, i64) { (job.id, job.revision) };
    match op {
        Op::JobList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_jobs(&JobQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_jobs(&JobQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::JobGet => {
            let id = fresh().id;
            both(
                external(move |b| b.job(id).map(drop)),
                external(|b| b.job(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::JobCreate => {
            let client = world.client().id;
            let request = new_job(client, &world.name());
            both(
                external(move |b| b.create_job(&request, key("job").as_ref()).map(drop)),
                external(move |b| b.create_job(&new_job(client, ""), None).map(drop)),
                missing(FieldId::JobName),
            )
        }
        Op::JobUpdate => {
            let (id, seen) = seen(fresh());
            let update = |revision| {
                let patch = JobPatch {
                    name: Some("Synthetic renamed".into()),
                    ..JobPatch::default()
                };
                external(move |b| b.update_job(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobComplete => {
            let (id, seen) = seen(fresh());
            let complete =
                |revision| external(move |b| b.complete_job(id, revision, date_time()).map(drop));
            both(
                complete(seen),
                complete(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobReopen => {
            let (id, revision) = seen(fresh());
            let completed = world.gui.complete_job(id, revision, date_time()).unwrap();
            let (id, seen) = seen(completed);
            let reopen = |revision| external(move |b| b.reopen_job(id, revision).map(drop));
            both(
                reopen(seen),
                reopen(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobReassign => {
            let project = world.project();
            let (id, seen) = seen(world.job(project.client));
            let attach = |revision| {
                let to = Membership::Project(project.id);
                external(move |b| b.reassign_job(id, revision, to).map(drop))
            };
            both(
                attach(seen),
                attach(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobCancel => {
            let (id, seen) = seen(fresh());
            let cancel =
                |revision| external(move |b| confirmed(|ex| b.cancel_job(id, revision, ex)));
            both(
                cancel(seen),
                cancel(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a job operation"),
    }
}

fn quotes(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::QuoteList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_quotes(&QuoteQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_quotes(&QuoteQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::QuoteGet => {
            let id = world.quote().id;
            both(
                external(move |b| b.quote(id).map(drop)),
                external(|b| b.quote(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::QuoteCreate => {
            let client = world.client().id;
            let request = new_quote(client, &world.name());
            both(
                external(move |b| b.create_quote(&request, key("quote").as_ref()).map(drop)),
                external(move |b| b.create_quote(&new_quote(client, ""), None).map(drop)),
                missing(FieldId::QuoteTitle),
            )
        }
        Op::QuoteUpdate => {
            let view = world.quote();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = QuotePatch {
                    title: Some("Synthetic renamed".into()),
                    ..QuotePatch::default()
                };
                external(move |b| b.update_quote(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::QuoteDecide => {
            let view = world.quote();
            let (id, seen) = (view.id, view.revision);
            let decide = |revision| {
                external(move |b| {
                    b.decide_quote(id, revision, QuoteDecision::Accept)
                        .map(drop)
                })
            };
            both(
                decide(seen),
                decide(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::QuoteClone => {
            let id = world.quote().id;
            both(
                external(move |b| b.clone_quote(id, key("clone").as_ref()).map(drop)),
                external(|b| b.clone_quote(unknown(), None).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::QuoteConvert => {
            let accepted = world.accepted_quote();
            let open = world.quote();
            let convert = |view: QuoteView| {
                external(move |b| {
                    let target = ConversionTarget::Independent;
                    b.convert_quote(view.id, view.revision, target, key("convert").as_ref())
                        .map(drop)
                })
            };
            both(
                convert(accepted),
                convert(open),
                BackendError::Rule(RuleViolation::QuoteNotAccepted),
            )
        }
        _ => unreachable!("{op:?} is not a quote operation"),
    }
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

fn invoices(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::FinanceToday => Sample {
            success: external(|b| b.finance_today().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::InvoiceList => paged(|b, p| b.list_invoices(&InvoiceQuery::default(), p).map(drop)),
        Op::InvoiceBillableJobs => {
            paged(|b, p| b.billable_jobs(&BillableQuery::default(), p).map(drop))
        }
        Op::InvoiceGet => found(world.issued().id, |b, id| b.invoice(id).map(drop)),
        Op::InvoiceCalculate => found(world.draft().id, |b, id| {
            b.calculate_invoice(&CalculateInvoice::Draft(id)).map(drop)
        }),
        Op::InvoiceCreateDraft => {
            let request = world.new_draft();
            let orphan = NewInvoiceDraft {
                client: unknown(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    b.create_invoice_draft(&request, key("invoice").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_invoice_draft(&orphan, None).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::InvoiceUpdateDraft => {
            let draft = world.draft();
            let id = draft.id;
            revised(draft.revision, move |b, revision| {
                let patch = InvoiceDraftPatch {
                    notes: Patch::Set("Synthetic".into()),
                    ..InvoiceDraftPatch::default()
                };
                b.update_invoice_draft(id, revision, &patch).map(drop)
            })
        }
        Op::InvoiceDiscardDraft => {
            // The success removes its draft, so the stale request names another.
            let (draft, kept) = (world.draft(), world.draft());
            both(
                external(move |b| b.discard_invoice_draft(draft.id, draft.revision).map(drop)),
                external(move |b| {
                    b.discard_invoice_draft(kept.id, kept.revision + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::InvoiceIssue => {
            let draft = world.draft();
            let id = draft.id;
            revised(draft.revision, move |b, revision| {
                let key = key("issue");
                confirmed(|ex| {
                    b.issue_invoice(
                        id,
                        revision,
                        &issue_request(),
                        key.as_ref(),
                        ex,
                        &wl_backend_api::CancelToken::default(),
                    )
                })
            })
        }
        Op::InvoiceVoid => {
            let issued = world.issued();
            let id = issued.id;
            revised(issued.revision, move |b, revision| {
                confirmed(|ex| b.void_invoice(id, revision, &void_request(), ex))
            })
        }
        Op::InvoiceCorrect => {
            let voided = world.voided();
            let id = voided.id;
            revised(voided.revision, move |b, revision| {
                b.correct_invoice(id, revision, key("correct").as_ref())
                    .map(drop)
            })
        }
        _ => unreachable!("{op:?} is not an invoice operation"),
    }
}

fn credit_notes(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let ids = |view: CreditNoteView| (CreditNoteId(view.row.id.id), view.row.revision);
    match op {
        Op::CreditNoteList => paged(|b, p| {
            b.list_credit_notes(&CreditNoteQuery::default(), p)
                .map(drop)
        }),
        Op::CreditNoteGet => {
            let (id, _) = ids(world.credit_draft());
            found(id, |b, id| b.credit_note(id).map(drop))
        }
        Op::CreditNoteCreateDraft => {
            let request = new_credit(world.issued().id);
            both(
                external(move |b| {
                    b.create_credit_note_draft(&request, key("credit").as_ref())
                        .map(drop)
                }),
                external(|b| {
                    b.create_credit_note_draft(&new_credit(unknown()), None)
                        .map(drop)
                }),
                BackendError::NotFound,
            )
        }
        Op::CreditNoteUpdateDraft => {
            let (id, seen) = ids(world.credit_draft());
            revised(seen, move |b, revision| {
                let patch = CreditNotePatch {
                    notes: Patch::Set("Synthetic".into()),
                    ..CreditNotePatch::default()
                };
                b.update_credit_note_draft(id, revision, &patch).map(drop)
            })
        }
        Op::CreditNoteDiscardDraft => {
            let (id, seen) = ids(world.credit_draft());
            let (kept, unread) = ids(world.credit_draft());
            both(
                external(move |b| b.discard_credit_note_draft(id, seen).map(drop)),
                external(move |b| {
                    b.discard_credit_note_draft(kept, unread + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::CreditNoteIssue => {
            let (id, seen) = ids(world.credit_draft());
            revised(seen, move |b, revision| {
                let request = IssueCreditNote {
                    document: crate::profile::issuing::options(),
                    issue_on: date(),
                };
                let key = key("credit-issue");
                confirmed(|ex| {
                    b.issue_credit_note(
                        id,
                        revision,
                        &request,
                        key.as_ref(),
                        ex,
                        &wl_backend_api::CancelToken::default(),
                    )
                })
            })
        }
        Op::CreditNoteVoid => {
            let (id, seen) = ids(world.issued_credit_of(world.issued().id));
            revised(seen, move |b, revision| {
                confirmed(|ex| b.void_credit_note(id, revision, &void_request(), ex))
            })
        }
        _ => unreachable!("{op:?} is not a credit note operation"),
    }
}

/// A payment or refund to record, and one for a client that is not there.
fn recorded(
    client: ClientId,
    run: impl Fn(&dyn External, &NewCashMovement) -> Result<()> + Copy + 'static,
) -> Sample {
    both(
        external(move |b| run(b, &movement(client, Vec::new()))),
        external(move |b| run(b, &movement(unknown(), Vec::new()))),
        BackendError::NotFound,
    )
}

fn cash(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::PaymentList => paged(|b, p| b.list_payments(&CashQuery::default(), p).map(drop)),
        Op::RefundList => paged(|b, p| b.list_refunds(&CashQuery::default(), p).map(drop)),
        Op::PaymentGet => {
            let (_, view) = world.open_payment();
            found(PaymentId(view.row.id.id), |b, id| b.payment(id).map(drop))
        }
        Op::RefundGet => {
            let (_, view) = world.open_refund();
            found(RefundId(view.row.id.id), |b, id| b.refund(id).map(drop))
        }
        Op::PaymentRecord => recorded(world.client().id, |b, request| {
            let key = key("payment");
            confirmed(|ex| b.record_payment(request, key.as_ref(), ex))
        }),
        Op::RefundRecord => recorded(world.refundable().0, |b, request| {
            let key = key("refund");
            confirmed(|ex| b.record_refund(request, key.as_ref(), ex))
        }),
        Op::PaymentAllocate => {
            let (invoice, view) = world.open_payment();
            let (invoice, id) = (invoice.id, PaymentId(view.row.id.id));
            revised(view.row.revision, move |b, revision| {
                let allocations = [to_invoice(invoice)];
                let key = key("allocate");
                confirmed(|ex| b.allocate_payment(id, revision, &allocations, key.as_ref(), ex))
            })
        }
        Op::RefundAllocate => {
            let (credit, view) = world.open_refund();
            let id = RefundId(view.row.id.id);
            revised(view.row.revision, move |b, revision| {
                let allocations = [allocation(DocumentTarget::CreditNote(credit))];
                let key = key("allocate-refund");
                confirmed(|ex| b.allocate_refund(id, revision, &allocations, key.as_ref(), ex))
            })
        }
        Op::PaymentReverse => {
            let (_, view) = world.open_payment();
            let id = PaymentId(view.row.id.id);
            revised(view.row.revision, move |b, revision| {
                confirmed(|ex| b.reverse_payment(id, revision, &reversal(), ex))
            })
        }
        Op::RefundReverse => {
            let (_, view) = world.open_refund();
            let id = RefundId(view.row.id.id);
            revised(view.row.revision, move |b, revision| {
                confirmed(|ex| b.reverse_refund(id, revision, &reversal(), ex))
            })
        }
        _ => unreachable!("{op:?} is not a cash operation"),
    }
}

fn settlements(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let paid = || {
        let (invoice, payment) = world.paid();
        let settlement = payment.settlements[0].id.unwrap();
        (invoice.revision, settlement)
    };
    match op {
        Op::SettlementGet => found(paid().1, |b, id| b.settlement(id).map(drop)),
        Op::SettlementSimulate => found(paid().1, |b, settlement| {
            let proposal = SettlementProposal::Reverse {
                settlement,
                effective_on: date(),
            };
            b.simulate_settlement(&proposal).map(drop)
        }),
        Op::SettlementReverse => {
            let (seen, id) = paid();
            revised(seen, move |b, revision| {
                confirmed(|ex| b.reverse_settlement(id, revision, &reversal(), ex))
            })
        }
        Op::AdjustmentRecord => {
            let invoice = world.issued().id;
            both(
                external(move |b| {
                    let key = key("adjustment");
                    confirmed(|ex| b.record_adjustment(&adjustment(invoice), key.as_ref(), ex))
                }),
                external(|b| confirmed(|ex| b.record_adjustment(&adjustment(unknown()), None, ex))),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a settlement operation"),
    }
}

fn period(from: CivilDate, to: CivilDate) -> SummaryQuery {
    SummaryQuery {
        from,
        to,
        client: None,
    }
}

fn export_of(from: CivilDate, to: CivilDate) -> ExportRequest {
    ExportRequest {
        report: ReportKind::Summary(period(from, to)),
        format: ExportFormat::Csv,
    }
}

/// The day before [`date`]: a period ending there ends before it starts.
fn too_early() -> CivilDate {
    CivilDate::parse("2001-02-02").unwrap()
}

fn date_order() -> BackendError {
    BackendError::Validation(FieldError {
        field: FieldId::SummaryTo,
        reason: FieldReason::DateOrder,
    })
}

fn reports(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let account = |client| AccountQuery {
        client,
        as_of: None,
    };
    match op {
        Op::AccountGet => {
            let client = world.paid().0.client;
            both(
                external(move |b| {
                    let query = AccountQuery {
                        client,
                        as_of: None,
                    };
                    b.client_account(&query).map(drop)
                }),
                external(|b| {
                    let query = AccountQuery {
                        client: unknown(),
                        as_of: None,
                    };
                    b.client_account(&query).map(drop)
                }),
                BackendError::NotFound,
            )
        }
        Op::AccountActivity => {
            let query = account(world.paid().0.client);
            let refused = query.clone();
            let (page, error) = page_of_none();
            both(
                external(move |b| {
                    b.account_activity(&query, &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.account_activity(&refused, &page).map(drop)),
                error,
            )
        }
        Op::FinanceSummary => both(
            external(|b| b.financial_summary(&period(date(), date())).map(drop)),
            external(|b| b.financial_summary(&period(date(), too_early())).map(drop)),
            date_order(),
        ),
        Op::FinanceRealizedFx => paged(|b, p| b.realized_fx(&period(date(), date()), p).map(drop)),
        Op::FinanceValuation => {
            let valuation = |currency: &str| ValuationQuery {
                as_of: date(),
                client: None,
                overrides: vec![RateOverride {
                    currency: currency.into(),
                    rate: "0.9".into(),
                }],
            };
            let (foreign, base) = (valuation("USD"), valuation("EUR"));
            both(
                external(move |b| b.valuation(&foreign).map(drop)),
                external(move |b| b.valuation(&base).map(drop)),
                BackendError::Rule(RuleViolation::RateNotAllowed),
            )
        }
        Op::FinanceExport => both(
            external(|b| b.export_report(&export_of(date(), date())).map(drop)),
            external(|b| b.export_report(&export_of(date(), too_early())).map(drop)),
            date_order(),
        ),
        Op::FinanceSaveExport => {
            let folder = tempfile::tempdir().unwrap();
            both(
                owner(move |b| {
                    let destination = folder.path().join("summary.csv");
                    b.save_export(&export_of(date(), date()), &destination)
                        .map(drop)
                }),
                owner(|b| {
                    let relative = Path::new("summary.csv");
                    b.save_export(&export_of(date(), date()), relative)
                        .map(drop)
                }),
                BackendError::DestinationRejected(PathRejection::NotAbsolute),
            )
        }
        _ => unreachable!("{op:?} is not a report operation"),
    }
}

fn rates(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::FxRateList => paged(|b, p| b.list_rates(&RateQuery::default(), p).map(drop)),
        Op::FxRateSuggest => Sample {
            success: external(|b| {
                let key = RateKey {
                    currency: "USD".into(),
                    on: date(),
                };
                b.suggest_rate(&key).map(drop)
            }),
            refusal: Refusal::AccessOnly,
        },
        Op::FxRateAdd => {
            let request = world.new_rate();
            let base = NewExchangeRate {
                currency: "EUR".into(),
                ..world.new_rate()
            };
            both(
                external(move |b| confirmed(|ex| b.add_rate(&request, key("rate").as_ref(), ex))),
                external(move |b| confirmed(|ex| b.add_rate(&base, None, ex))),
                BackendError::Rule(RuleViolation::RateNotAllowed),
            )
        }
        Op::FxRateSupersede => {
            let view = world.rate();
            let request = NewExchangeRate {
                currency: view.currency,
                rate: "0.95".into(),
                rate_on: view.rate_on,
                note: None,
            };
            let id = view.id;
            revised(view.revision, move |b, revision| {
                confirmed(|ex| b.supersede_rate(id, revision, &request, ex))
            })
        }
        _ => unreachable!("{op:?} is not a rate operation"),
    }
}

fn no_jobs() -> InvoiceBatchRequest {
    InvoiceBatchRequest {
        selection: BatchSelection::default(),
        components: Vec::new(),
    }
}

fn no_payments() -> PaymentBatchRequest {
    PaymentBatchRequest { items: Vec::new() }
}

fn batch_key() -> IdempotencyKey {
    key("batch").unwrap()
}

/// One completed job to invoice.
fn one_job(world: &World) -> InvoiceBatchRequest {
    let client = world.client().id;
    let mut request = no_jobs();
    request.selection.jobs = vec![world.billable_job(client)];
    request
}

/// One payment of an issued invoice.
fn one_payment(world: &World) -> PaymentBatchRequest {
    let invoice = world.issued();
    let movement = NewCashMovementDraft {
        client: invoice.client,
        currency: "EUR".into(),
        date: date(),
        amounts: Some(CashAmounts::Gross("12.50".into())),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        allocations: vec![to_invoice(invoice.id)],
    };
    PaymentBatchRequest {
        items: vec![PaymentBatchItem::New {
            movement: Box::new(movement),
        }],
    }
}

fn batches(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let empty = BackendError::Rule(RuleViolation::BatchEmpty);
    match op {
        // A preview of nothing is an empty preview; only a commit refuses it.
        Op::BatchInvoicePreview => {
            let request = one_job(world);
            let mut orphan = no_jobs();
            orphan.selection.jobs = vec![unknown()];
            both(
                external(move |b| b.preview_invoice_batch(&request).map(drop)),
                external(move |b| b.preview_invoice_batch(&orphan).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::BatchPaymentPreview => {
            let request = one_payment(world);
            let large = PaymentBatchRequest {
                items: vec![request.items[0].clone(); 501],
            };
            both(
                external(move |b| b.preview_payment_batch(&request).map(drop)),
                external(move |b| b.preview_payment_batch(&large).map(drop)),
                BackendError::Rule(RuleViolation::BatchTooLarge),
            )
        }
        Op::BatchInvoiceCommit => {
            let request = one_job(world);
            both(
                external(move |b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_invoice_batch(&request, &key, ex))
                }),
                external(|b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_invoice_batch(&no_jobs(), &key, ex))
                }),
                empty,
            )
        }
        Op::BatchPaymentCommit => {
            let request = one_payment(world);
            both(
                external(move |b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_payment_batch(&request, &key, ex))
                }),
                external(|b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_payment_batch(&no_payments(), &key, ex))
                }),
                empty,
            )
        }
        Op::BatchGet => {
            let request = one_job(world);
            let key = batch_key();
            let report = done(|ex| world.gui.commit_invoice_batch(&request, &key, ex));
            found(report.id, |b, id| b.batch(id).map(drop))
        }
        _ => unreachable!("{op:?} is not a batch operation"),
    }
}

fn numbering(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::NumberingList => Sample {
            success: external(|b| b.list_numbering().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::NumberingDefine => {
            world.issued();
            let input = world.new_sequence();
            let long = NumberingInput {
                prefix: "p".repeat(25),
                ..world.new_sequence()
            };
            both(
                owner(move |b| b.define_numbering(&input).map(drop)),
                owner(move |b| b.define_numbering(&long).map(drop)),
                BackendError::Rule(RuleViolation::SequenceFormat),
            )
        }
        Op::NumberingUpdate => {
            let (input, id, seen) = world.sequence();
            let stale = input.clone();
            both(
                owner(move |b| b.update_numbering(id, seen, &input).map(drop)),
                owner(move |b| b.update_numbering(id, seen + NEVER_READ, &stale).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::NumberingArchive => {
            let (_, id, seen) = world.sequence();
            both(
                owner(move |b| b.archive_numbering(id, seen).map(drop)),
                owner(move |b| b.archive_numbering(id, seen + NEVER_READ).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::NumberingSetNext => {
            let (_, id, seen) = world.sequence();
            let year = world.gui.finance_today().unwrap().to_string()[..4].to_owned();
            let period = year.clone();
            both(
                owner(move |b| b.set_next_number(id, seen, &period, 7).map(drop)),
                owner(move |b| b.set_next_number(id, seen + NEVER_READ, &year, 7).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::SettingsGetBaseCurrency => Sample {
            success: owner(|b| b.base_currency().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::SettingsSetBaseCurrency => {
            // Its success is run first: a posted record locks the currency.
            let seen = world.gui.workflow().unwrap().revision;
            both(
                owner(move |b| b.set_base_currency("EUR", seen).map(drop)),
                owner(move |b| b.set_base_currency("EUR", seen + NEVER_READ).map(drop)),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a numbering operation"),
    }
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

fn preview_of(first_page: u32, last_page: u32) -> PreviewRequest {
    PreviewRequest {
        source: PreviewSource::Sample(DocumentType::Invoice),
        doc_type: None,
        period: None,
        template: None,
        params: None,
        language: Language::En,
        first_page,
        last_page,
        pixels_per_pt: "1".into(),
    }
}

fn generation(record: RecordRef, doc_type: DocumentType) -> GenerateDocument {
    GenerateDocument {
        record,
        doc_type,
        period: None,
        template: None,
        language: Language::En,
        format: PdfFormat::Pdf,
    }
}

/// A regeneration under `key`. A key used before replays what it made.
fn regenerate(b: &dyn External, id: RenditionId, key: &str) -> Result<()> {
    let key = IdempotencyKey(key.into());
    let cancel = CancelToken::default();
    b.document_regenerate(id, &Regenerate::default(), &key, &cancel)
        .map(drop)
}

fn documents(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::DocumentList => paged(|b, p| {
            let query = DocumentQuery {
                page: p.clone(),
                ..DocumentQuery::default()
            };
            b.document_list(&query).map(drop)
        }),
        Op::DocumentGet => found(world.rendition(), |b, id| b.document_get(id).map(drop)),
        Op::DocumentVerify => found(world.rendition(), |b, id| b.document_verify(id).map(drop)),
        Op::DocumentExportPdf => found(world.rendition(), |b, id| {
            b.document_export_pdf(id).map(drop)
        }),
        Op::DocumentExportBundle => found(world.rendition(), |b, id| {
            b.document_export_bundle(id).map(drop)
        }),
        Op::DocumentPreview => both(
            external(|b| {
                let cancel = CancelToken::default();
                b.document_preview(&preview_of(1, 1), &cancel).map(drop)
            }),
            external(|b| {
                let cancel = CancelToken::default();
                b.document_preview(&preview_of(0, 1), &cancel).map(drop)
            }),
            BackendError::InvalidValue,
        ),
        Op::DocumentRegenerate => {
            let id = world.rendition();
            both(
                external(move |b| regenerate(b, id, "synthetic-regeneration")),
                external(|b| regenerate(b, unknown(), "synthetic-refused")),
                BackendError::NotFound,
            )
        }
        Op::DocumentGenerate => {
            let record = world.client_record();
            let (wrong_kind, valid) = (
                generation(record.clone(), DocumentType::Invoice),
                generation(record, DocumentType::PriceList),
            );
            let generate = |request: GenerateDocument| {
                move |b: &GuiBackend| {
                    let key = key("generate").unwrap();
                    let cancel = CancelToken::default();
                    b.document_generate(&request, &key, &cancel).map(drop)
                }
            };
            both(
                owner(generate(valid)),
                owner(generate(wrong_kind)),
                BackendError::InvalidValue,
            )
        }
        Op::DocumentSaveAs => {
            let id = world.rendition();
            let target = world.scratch("saved").join("copy.pdf");
            let taken = target.clone();
            // The success makes the file; saving over it again is refused.
            both(
                owner(move |b| {
                    b.document_save_as(id, SaveWhat::Pdf, &chosen(target))
                        .map(drop)
                }),
                owner(move |b| {
                    b.document_save_as(id, SaveWhat::Pdf, &chosen(taken))
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::IssuerGet => Sample {
            success: external(|b| b.issuer_get().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::IssuerSave => {
            let seen = world.gui.issuer_get().unwrap().revision;
            let save = move |b: &GuiBackend, revision: Option<i64>| {
                let issuer = crate::profile::issuing::issuer();
                b.issuer_save(revision, &issuer).map(drop)
            };
            both(
                owner(move |b| save(b, seen)),
                owner(move |b| save(b, seen.map(|revision| revision + NEVER_READ))),
                BackendError::Conflict,
            )
        }
        Op::ValidatorStatus => Sample {
            success: owner(|b| b.validator_status().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::ValidatorSet => Sample {
            success: owner(|b| b.validator_set(None).map(drop)),
            refusal: Refusal::AccessOnly,
        },
        _ => unreachable!("{op:?} is not a document operation"),
    }
}

fn templates(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let builtin = world.builtin_version();
    let cancel = CancelToken::default;
    match op {
        Op::TemplateList => paged(|b, p| {
            let query = TemplateQuery {
                doc_type: None,
                page: p.clone(),
            };
            b.template_list(&query).map(drop)
        }),
        Op::TemplateGet => found(world.builtin_template(), |b, id| {
            b.template_get(id).map(drop)
        }),
        // A client with no default of its own resolves the global one.
        Op::TemplateResolve => Sample {
            success: external(|b| {
                let invoice = DocumentType::Invoice;
                b.template_resolve(invoice, None, Language::En).map(drop)
            }),
            refusal: Refusal::AccessOnly,
        },
        Op::TemplateVariables => Sample {
            success: external(|b| b.template_variables(DocumentType::Invoice).map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::TemplateHighlight => both(
            owner(|b| b.template_highlight("= Synthetic").map(drop)),
            owner(|b| {
                // One byte over the 1 MiB that is highlighted.
                let long = "a".repeat((1 << 20) + 1);
                b.template_highlight(&long).map(drop)
            }),
            BackendError::InvalidValue,
        ),
        Op::TemplateCheck => owner_found(world.template_draft().reference.version, move |b, id| {
            b.template_check(id, &cancel()).map(drop)
        }),
        Op::TemplateDraftFileGet => {
            owner_found(world.template_draft().reference.version, |b, id| {
                let main = VirtualPath("main.typ".into());
                b.template_draft_file_get(id, &main).map(drop)
            })
        }
        Op::TemplateDraftFilePut => {
            let draft = world.template_draft();
            let id = draft.reference.version;
            owner_revised(draft.revision, move |b, revision| {
                let main = VirtualPath("main.typ".into());
                let text = b.template_draft_file_get(id, &main)?.text;
                let edited = format!("{text}// Synthetic edit\n");
                b.template_draft_file_put(id, revision, &main, &edited)
                    .map(drop)
            })
        }
        Op::TemplateExport => {
            let target = world.scratch("package").join("package.zip");
            let again = target.clone();
            both(
                owner(move |b| b.template_export(builtin, &chosen(target)).map(drop)),
                owner(move |b| b.template_export(builtin, &chosen(again)).map(drop)),
                BackendError::DestinationRejected(PathRejection::AlreadyExists),
            )
        }
        Op::TemplateDerive => {
            let name = |text: &str| LocalizedText {
                it: text.into(),
                en: text.into(),
            };
            let (named, unnamed) = (name("Synthetic derived"), name(""));
            both(
                owner(move |b| b.template_derive(builtin, named).map(drop)),
                owner(move |b| b.template_derive(builtin, unnamed).map(drop)),
                BackendError::InvalidValue,
            )
        }
        Op::TemplateCustomize => owner_found(builtin, |b, version| {
            b.template_customize(version, &ParamValues::new()).map(drop)
        }),
        Op::TemplateCheckout => {
            let draft = world.template_draft();
            let id = draft.reference.version;
            owner_revised(draft.revision, move |b, revision| {
                b.template_checkout(id, revision).map(drop)
            })
        }
        Op::TemplateReload => {
            let draft = world.checked_out();
            let id = draft.reference.version;
            owner_revised(draft.revision, move |b, revision| {
                b.template_reload(id, revision, &[]).map(drop)
            })
        }
        Op::TemplatePromote => {
            let (promoted, kept) = (world.template_draft(), world.template_draft());
            both(
                owner(move |b| {
                    let (id, revision) = (promoted.reference.version, promoted.revision);
                    b.template_promote(id, revision, &cancel()).map(drop)
                }),
                owner(move |b| {
                    let id = kept.reference.version;
                    let revision = kept.revision + NEVER_READ;
                    b.template_promote(id, revision, &cancel()).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::TemplateDiscardDraft => {
            let (discarded, kept) = (world.template_draft(), world.template_draft());
            both(
                owner(move |b| {
                    let (id, revision) = (discarded.reference.version, discarded.revision);
                    b.template_discard_draft(id, revision)
                }),
                owner(move |b| {
                    let id = kept.reference.version;
                    b.template_discard_draft(id, kept.revision + NEVER_READ)
                }),
                BackendError::Conflict,
            )
        }
        Op::TemplateSetDefault => {
            let choice = DefaultChoice {
                template: world.builtin_template(),
                version: None,
            };
            let others = choice.clone();
            // The global default is seeded at a revision no request can read.
            let client = world.client().id;
            both(
                owner(move |b| {
                    let (scope, invoice) = (DefaultScope::Client(client), DocumentType::Invoice);
                    b.template_set_default(scope, invoice, Some(choice), None)
                        .map(drop)
                }),
                owner(move |b| {
                    let (scope, invoice) = (DefaultScope::Client(unknown()), DocumentType::Invoice);
                    b.template_set_default(scope, invoice, Some(others), None)
                        .map(drop)
                }),
                BackendError::NotFound,
            )
        }
        Op::TemplateImport => {
            let package = world.scratch("import").join("package.zip");
            let missing = world.scratch("import").join("missing.zip");
            both(
                owner(move |b| {
                    b.template_export(builtin, &chosen(package.clone()))?;
                    b.template_import(&chosen(package), &cancel()).map(drop)
                }),
                owner(move |b| b.template_import(&chosen(missing), &cancel()).map(drop)),
                BackendError::FileMissing,
            )
        }
        Op::LegacyCatalogue => {
            let folder = world.scratch("legacy");
            let (rtf, text) = (folder.join("old.rtf"), folder.join("old.txt"));
            fs::write(&rtf, r"{\rtf1\ansi Synthetic}").unwrap();
            fs::write(&text, "Not an RTF source").unwrap();
            both(
                owner(move |b| {
                    b.legacy_catalogue(&chosen(rtf), LegacyKind::Template)
                        .map(drop)
                }),
                owner(move |b| {
                    b.legacy_catalogue(&chosen(text), LegacyKind::Template)
                        .map(drop)
                }),
                BackendError::InvalidValue,
            )
        }
        Op::LegacyMap => {
            let rtf = world.scratch("legacy").join("old.rtf");
            fs::write(&rtf, r"{\rtf1\ansi Synthetic}").unwrap();
            both(
                owner(move |b| {
                    let source = b.legacy_catalogue(&chosen(rtf), LegacyKind::Template)?;
                    b.legacy_map(source.id).map(drop)
                }),
                owner(|b| b.legacy_map(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a template operation"),
    }
}

fn files(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let cancel = CancelToken::default;
    match op {
        Op::FilesList => owner_paged(|b, p| {
            let query = FileQuery {
                page: p.clone(),
                ..FileQuery::default()
            };
            b.files_list(&query).map(drop)
        }),
        Op::FileIncidentList => owner_paged(|b, p| {
            let query = IncidentQuery {
                page: p.clone(),
                ..IncidentQuery::default()
            };
            b.file_incidents(&query).map(drop)
        }),
        Op::FileGet => owner_found(world.filed().1.row.id, |b, id| b.file_get(id).map(drop)),
        Op::FoldersGet => {
            let record = world.filed().0;
            both(
                owner(move |b| b.folders_get(record).map(drop)),
                owner(|b| b.folders_get(unknown_record()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::FolderTemplateList => Sample {
            success: owner(|b| b.folder_templates().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::BusinessRootSet => {
            // Setting the root in use again is allowed; another one is a relocation.
            let (root, other) = (world.business_root(), world.scratch("other"));
            both(
                owner(move |b| b.business_root_set(&chosen(root)).map(drop)),
                owner(move |b| b.business_root_set(&chosen(other)).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::FolderTemplateSave => {
            world.business_root();
            let shown = world.gui.folder_templates().unwrap();
            let revision = shown
                .iter()
                .find(|template| template.kind == FolderKind::Client)
                .and_then(|template| template.revision);
            let input = FolderTemplateInput {
                name_pattern: "{code} {name}".into(),
                subfolders: Vec::new(),
            };
            let stale = input.clone();
            both(
                owner(move |b| {
                    let saved = b.folder_template_save(FolderKind::Client, revision, &input);
                    saved.map(drop)
                }),
                owner(move |b| {
                    let seen = Some(revision.unwrap_or(0) + NEVER_READ);
                    let saved = b.folder_template_save(FolderKind::Client, seen, &stale);
                    saved.map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::FoldersEnsure => {
            world.business_root();
            let record = world.client_record();
            both(
                owner(move |b| b.folders_ensure(record).map(drop)),
                owner(|b| b.folders_ensure(unknown_record()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::FolderAdopt => {
            let record = world.client_record();
            let existing = world.business_root().join("Synthetic adopted");
            fs::create_dir_all(&existing).unwrap();
            let absent = world.scratch("elsewhere").join("absent");
            let other = world.client_record();
            both(
                owner(move |b| b.folder_adopt(record, &chosen(existing)).map(drop)),
                owner(move |b| b.folder_adopt(other, &chosen(absent)).map(drop)),
                BackendError::FileMissing,
            )
        }
        Op::FilesAssociate => {
            let record = world.foldered();
            let (source, absent) = (world.source_file(), chosen("absent.txt"));
            let associate = move |record: RecordRef, source: UserChosenPath| Associate {
                record,
                sources: vec![source],
                mode: AssociateMode::Copy,
                include_content: false,
                subfolder: None,
                on_conflict: None,
            };
            let other = record.clone();
            both(
                owner(move |b| b.files_associate(&associate(record, source)).map(drop)),
                owner(move |b| b.files_associate(&associate(other, absent)).map(drop)),
                BackendError::FileMissing,
            )
        }
        Op::FilesRescan => both(
            owner(move |b| b.files_rescan(RescanScope::All, &cancel()).map(drop)),
            owner(move |b| {
                let stopped = cancel();
                stopped.cancel();
                b.files_rescan(RescanScope::All, &stopped).map(drop)
            }),
            BackendError::Cancelled,
        ),
        // A resolution it cannot apply is listed in the report, not refused.
        Op::FilesReconcile => Sample {
            success: owner(|b| {
                let lost = FileResolution::KeepMissing(unknown());
                let report = b.files_reconcile(&[lost])?;
                assert_eq!(report.refused.len(), 1);
                Ok(())
            }),
            refusal: Refusal::AccessOnly,
        },
        Op::FileRemoveReference => {
            let (gone, kept) = (world.filed().1, world.filed().1);
            both(
                owner(move |b| b.file_remove_reference(gone.row.id, gone.row.revision)),
                owner(move |b| {
                    b.file_remove_reference(kept.row.id, kept.row.revision + NEVER_READ)
                }),
                BackendError::Conflict,
            )
        }
        Op::FileSetBackupInclusion => {
            let (included, kept) = (world.linked(), world.linked());
            both(
                owner(move |b| {
                    let (id, revision) = (included.row.id, included.row.revision);
                    b.file_set_backup_inclusion(id, revision, true).map(drop)
                }),
                owner(move |b| {
                    let (id, revision) = (kept.row.id, kept.row.revision + NEVER_READ);
                    b.file_set_backup_inclusion(id, revision, true).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::FileRestoreWorkingCopy => {
            let (lost, kept) = (world.lost(), world.filed().1);
            both(
                owner(move |b| {
                    let (id, revision) = (lost.row.id, lost.row.revision);
                    b.file_restore_working_copy(id, revision).map(drop)
                }),
                owner(move |b| {
                    let (id, revision) = (kept.row.id, kept.row.revision + NEVER_READ);
                    b.file_restore_working_copy(id, revision).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::FileDelete => {
            let (lost, kept) = (world.lost(), world.filed().1);
            both(
                owner(move |b| {
                    let (id, revision) = (lost.row.id, lost.row.revision);
                    b.file_delete(id, revision, None, by_owner()).map(drop)
                }),
                owner(move |b| {
                    let (id, revision) = (kept.row.id, kept.row.revision + NEVER_READ);
                    b.file_delete(id, revision, None, by_owner()).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::RelocationRun => {
            let target = world.scratch("moved");
            both(
                owner(move |b| relocate(b, target).map(drop)),
                owner(|b| relocate(b, PathBuf::from("moved")).map(drop)),
                BackendError::DestinationRejected(PathRejection::NotAbsolute),
            )
        }
        Op::RelocationCleanup => {
            let target = world.scratch("moved");
            both(
                owner(move |b| {
                    let moved = relocate(b, target)?;
                    b.relocation_cleanup(moved.id, by_owner()).map(drop)
                }),
                owner(|b| b.relocation_cleanup(unknown(), by_owner()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::FoldersBulkRename => {
            world.filed();
            let rename = |pattern: &str| BulkRename {
                kind: FolderKind::Client,
                name_pattern: pattern.into(),
            };
            let (valid, empty) = (rename("{name} {code}"), rename(""));
            let run = move |request: BulkRename| {
                move |b: &GuiBackend| {
                    let key = key("rename").unwrap();
                    b.folders_bulk_rename(&request, by_owner(), &key, &cancel())
                        .map(drop)
                }
            };
            both(
                owner(run(valid)),
                owner(run(empty)),
                BackendError::InvalidValue,
            )
        }
        Op::FilesRecover => Sample {
            success: owner(|b| b.files_recover().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::FilesSweepOrphans => Sample {
            success: owner(|b| b.files_sweep_orphans().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        _ => unreachable!("{op:?} is not a files operation"),
    }
}

/// Moves the Business root to the folder `target`, applied by the owner.
fn relocate(b: &GuiBackend, target: PathBuf) -> Result<wl_backend_api::FsOperationReport> {
    let key = key("relocation").unwrap();
    let outcome = b.relocation_run(&chosen(target), by_owner(), &key, &CancelToken::default());
    match outcome? {
        Outcome::Applied(report) => Ok(report),
        Outcome::Planned(plan) => panic!("not applied: {plan:?}"),
    }
}
