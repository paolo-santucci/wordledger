//! The closed operation registry: for every operation its capability class,
//! per-interface exposure, writable fields, revision rule, idempotency and
//! audit. Call sites name an [`OperationId`]; they never pick a capability.

use serde::{Serialize, Serializer};
use wl_domain::AccessMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityClass {
    Read,
    Export,
    Write,
    Draft,
    Financial,
    Destructive,
    Maintenance,
    Admin,
}

/// How an external interface offers an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exposure {
    Hidden,
    Read,
    Write,
    /// A write that also needs a confirmed plan.
    Confirm,
}

impl Exposure {
    pub fn permits(self, mode: AccessMode) -> bool {
        match self {
            Self::Hidden => false,
            Self::Read => matches!(mode, AccessMode::ReadOnly | AccessMode::ReadWrite),
            Self::Write | Self::Confirm => matches!(mode, AccessMode::ReadWrite),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionRule {
    None,
    /// The caller states the revision it last read.
    Expected,
}

#[derive(Debug, Clone, Copy)]
pub struct OperationSpec {
    /// `<entity>.<action>`; also the audit action code.
    pub code: &'static str,
    pub capability: CapabilityClass,
    pub cli: Exposure,
    pub mcp: Exposure,
    pub cli_fields: &'static [FieldId],
    pub mcp_fields: &'static [FieldId],
    pub revision: RevisionRule,
    /// Accepts an idempotency key.
    pub keyed: bool,
    /// True for every mutation. An export writes nothing to the dataset.
    pub audited: bool,
}

/// The writable fields present in a request: `Some`, `Set` or `Clear`, and
/// always the required fields of a create.
pub trait Fields {
    fn fields(&self) -> Vec<FieldId>;
}

macro_rules! fields {
    ($($variant:ident => $code:literal),+ $(,)?) => {
        /// A writable field of a request.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum FieldId {
            $($variant),+
        }

        impl FieldId {
            pub const ALL: &'static [FieldId] = &[$(Self::$variant),+];

            /// `<entity>.<field>`.
            pub fn code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code),+
                }
            }
        }
    };
}

fields! {
    ClientKind => "client.kind",
    ClientName => "client.name",
    ClientCompany => "client.company",
    ClientSalutation => "client.salutation",
    ClientAddress => "client.address",
    ClientCountry => "client.country",
    ClientWebsite => "client.website",
    ClientApplicationInfo => "client.application_info",
    ClientVatId => "client.vat_id",
    ClientTaxCode => "client.tax_code",
    ClientCategories => "client.categories",
    ClientNotes => "client.notes",
    ClientLocale => "client.locale",
    ClientEmails => "client.emails",
    ClientPhones => "client.phones",
    ClientPmContact => "client.pm_contact",
    ClientCurrency => "client.currency",
    ClientMinimumFee => "client.minimum_fee",
    ClientInvoiceThreshold => "client.invoice_threshold",
    ClientInvoicePeriod => "client.invoice_period",
    ClientPaymentTerms => "client.payment_terms",
    ContactClient => "contact.client",
    ContactSalutation => "contact.salutation",
    ContactName => "contact.name",
    ContactRole => "contact.role",
    ContactNotes => "contact.notes",
    ContactEmails => "contact.emails",
    ContactPhones => "contact.phones",
    HistoryClient => "history.client",
    HistoryKind => "history.kind",
    HistoryOccurredOn => "history.occurred_on",
    HistoryText => "history.text",
    HistoryDueOn => "history.due_on",
    HistoryDone => "history.done",
    ServiceGroupParent => "service_group.parent",
    ServiceGroupName => "service_group.name",
    ServiceGroup => "service.group",
    ServiceName => "service.name",
    ServiceServiceType => "service.service_type",
    ServiceSourceLanguage => "service.source_language",
    ServiceTargetLanguage => "service.target_language",
    UnitKind => "unit.kind",
    UnitName => "unit.name",
    RatioFrom => "ratio.from",
    RatioTo => "ratio.to",
    RatioRatio => "ratio.ratio",
    PriceClient => "price.client",
    PriceService => "price.service",
    PriceUnit => "price.unit",
    PriceCurrency => "price.currency",
    PriceUnitPrice => "price.unit_price",
    PriceSources => "price.sources",
    ProjectClient => "project.client",
    ProjectName => "project.name",
    ProjectDescription => "project.description",
    ProjectStartAt => "project.start_at",
    ProjectDeadlineAt => "project.deadline_at",
    ProjectCompletedAt => "project.completed_at",
    ProjectSpecialStatuses => "project.special_statuses",
    JobClient => "job.client",
    JobProject => "job.project",
    JobContact => "job.contact",
    JobName => "job.name",
    JobClientReference => "job.client_reference",
    JobPoNumber => "job.po_number",
    JobServiceGroup => "job.service_group",
    JobService => "job.service",
    JobCurrency => "job.currency",
    JobPricing => "job.pricing",
    JobAssignedAt => "job.assigned_at",
    JobDeadlineAt => "job.deadline_at",
    JobCompletedAt => "job.completed_at",
    JobWorkNotes => "job.work_notes",
    JobInstructions => "job.instructions",
    JobSpecialStatuses => "job.special_statuses",
    JobMembership => "job.membership",
    QuoteClient => "quote.client",
    QuoteContact => "quote.contact",
    QuoteTitle => "quote.title",
    QuoteCurrency => "quote.currency",
    QuoteStatus => "quote.status",
    QuoteRequestedOn => "quote.requested_on",
    QuoteAnsweredOn => "quote.answered_on",
    QuoteNotes => "quote.notes",
    QuoteItems => "quote.items",
    QuoteDecision => "quote.decision",
    QuoteTarget => "quote.target",
    SpecialStatusName => "special_status.name",
    SpecialStatusColour => "special_status.colour",
    SpecialStatusAppliesTo => "special_status.applies_to",
    WorkflowMode => "workflow.mode",
    InvoiceClient => "invoice.client",
    InvoiceCurrency => "invoice.currency",
    InvoiceJobs => "invoice.jobs",
    InvoiceComponents => "invoice.components",
    InvoiceNotes => "invoice.notes",
    InvoiceDueOn => "invoice.due_on",
    InvoiceIssueOn => "invoice.issue_on",
    InvoiceRate => "invoice.rate",
    CreditNoteInvoice => "credit_note.invoice",
    CreditNoteScope => "credit_note.scope",
    CreditNoteLines => "credit_note.lines",
    CreditNoteNotes => "credit_note.notes",
    CreditNoteIssueOn => "credit_note.issue_on",
    DocumentVoidedOn => "document.voided_on",
    DocumentVoidReason => "document.void_reason",
    DocumentTemplate => "document.template",
    DocumentLanguage => "document.language",
    DocumentFormat => "document.format",
    RegenerateTemplate => "regenerate.template",
    RegenerateLanguage => "regenerate.language",
    RegenerateFormat => "regenerate.format",
    CashClient => "cash.client",
    CashCurrency => "cash.currency",
    CashDate => "cash.date",
    CashAmounts => "cash.amounts",
    CashRate => "cash.rate",
    CashFee => "cash.fee",
    CashMethod => "cash.method",
    CashReference => "cash.reference",
    CashNotes => "cash.notes",
    CashAllocations => "cash.allocations",
    AllocationDocument => "allocation.document",
    AllocationDocumentAmount => "allocation.document_amount",
    AllocationCashAmount => "allocation.cash_amount",
    AllocationEffectiveOn => "allocation.effective_on",
    AdjustmentInvoice => "adjustment.invoice",
    AdjustmentKind => "adjustment.kind",
    AdjustmentAmount => "adjustment.amount",
    AdjustmentEffectiveOn => "adjustment.effective_on",
    AdjustmentReason => "adjustment.reason",
    ReversalEffectiveOn => "reversal.effective_on",
    ReversalReason => "reversal.reason",
    RateCurrency => "rate.currency",
    RateValue => "rate.rate",
    RateOn => "rate.rate_on",
    RateNote => "rate.note",
    BatchSelection => "batch.selection",
    BatchComponents => "batch.components",
    BatchItems => "batch.items",
    SummaryTo => "summary.to",
    ProposalKind => "proposal.kind",
    ProposalPayload => "proposal.payload",
    ProposalNote => "proposal.note",
    ReminderSubject => "reminder.subject",
    ReminderDueAt => "reminder.due_at",
    ReminderNote => "reminder.note",
    TimerJob => "timer.job",
    TimeSeconds => "time.seconds",
    TimeReason => "time.reason",
    KbParent => "kb.parent",
    KbTitle => "kb.title",
    KbBody => "kb.body",
    ImportScenario => "import.scenario",
    ImportMapping => "import.mapping",
    ImportLocale => "import.locale",
}

/// The writable fields of each request.
mod writable {
    use super::FieldId::{self, *};

    pub const NONE: &[FieldId] = &[];

    pub const CLIENT_NEW: &[FieldId] = &[
        ClientKind,
        ClientName,
        ClientCompany,
        ClientSalutation,
        ClientAddress,
        ClientCountry,
        ClientWebsite,
        ClientApplicationInfo,
        ClientVatId,
        ClientTaxCode,
        ClientCategories,
        ClientNotes,
        ClientLocale,
        ClientEmails,
        ClientPhones,
        ClientCurrency,
        ClientMinimumFee,
        ClientInvoiceThreshold,
        ClientInvoicePeriod,
        ClientPaymentTerms,
    ];
    /// [`CLIENT_NEW`] without the financial fields (CAP-03).
    pub const CLIENT_NEW_MCP: &[FieldId] = &[
        ClientKind,
        ClientName,
        ClientCompany,
        ClientSalutation,
        ClientAddress,
        ClientCountry,
        ClientWebsite,
        ClientApplicationInfo,
        ClientVatId,
        ClientTaxCode,
        ClientCategories,
        ClientNotes,
        ClientLocale,
        ClientEmails,
        ClientPhones,
    ];
    pub const CLIENT_PATCH: &[FieldId] = &[
        ClientName,
        ClientCompany,
        ClientSalutation,
        ClientAddress,
        ClientCountry,
        ClientWebsite,
        ClientApplicationInfo,
        ClientVatId,
        ClientTaxCode,
        ClientCategories,
        ClientNotes,
        ClientLocale,
        ClientEmails,
        ClientPhones,
        ClientPmContact,
        ClientCurrency,
        ClientMinimumFee,
        ClientInvoiceThreshold,
        ClientInvoicePeriod,
        ClientPaymentTerms,
    ];
    /// [`CLIENT_PATCH`] without the financial fields (CAP-03).
    pub const CLIENT_PATCH_MCP: &[FieldId] = &[
        ClientName,
        ClientCompany,
        ClientSalutation,
        ClientAddress,
        ClientCountry,
        ClientWebsite,
        ClientApplicationInfo,
        ClientVatId,
        ClientTaxCode,
        ClientCategories,
        ClientNotes,
        ClientLocale,
        ClientEmails,
        ClientPhones,
        ClientPmContact,
    ];
    pub const CONTACT_NEW: &[FieldId] = &[
        ContactClient,
        ContactSalutation,
        ContactName,
        ContactRole,
        ContactNotes,
        ContactEmails,
        ContactPhones,
    ];
    /// A contact never moves to another client.
    pub const CONTACT_PATCH: &[FieldId] = &[
        ContactSalutation,
        ContactName,
        ContactRole,
        ContactNotes,
        ContactEmails,
        ContactPhones,
    ];
    pub const HISTORY_NEW: &[FieldId] = &[
        HistoryClient,
        HistoryKind,
        HistoryOccurredOn,
        HistoryText,
        HistoryDueOn,
    ];
    pub const HISTORY_PATCH: &[FieldId] =
        &[HistoryOccurredOn, HistoryText, HistoryDueOn, HistoryDone];
    pub const SERVICE_GROUP: &[FieldId] = &[ServiceGroupParent, ServiceGroupName];
    pub const SERVICE: &[FieldId] = &[
        ServiceGroup,
        ServiceName,
        ServiceServiceType,
        ServiceSourceLanguage,
        ServiceTargetLanguage,
    ];
    pub const UNIT: &[FieldId] = &[UnitKind, UnitName];
    pub const RATIO: &[FieldId] = &[RatioFrom, RatioTo, RatioRatio];
    pub const PRICE_NEW: &[FieldId] = &[
        PriceClient,
        PriceService,
        PriceUnit,
        PriceCurrency,
        PriceUnitPrice,
    ];
    /// The key of a price is immutable.
    pub const PRICE_PATCH: &[FieldId] = &[PriceUnitPrice];
    pub const PRICE_COPY: &[FieldId] = &[PriceClient, PriceSources];
    pub const PROJECT_NEW: &[FieldId] = &[
        ProjectClient,
        ProjectName,
        ProjectDescription,
        ProjectStartAt,
        ProjectDeadlineAt,
        ProjectSpecialStatuses,
    ];
    pub const PROJECT_PATCH: &[FieldId] = &[
        ProjectName,
        ProjectDescription,
        ProjectStartAt,
        ProjectDeadlineAt,
        ProjectSpecialStatuses,
    ];
    pub const PROJECT_COMPLETION: &[FieldId] = &[ProjectCompletedAt];
    pub const JOB_NEW: &[FieldId] = &[
        JobClient,
        JobProject,
        JobContact,
        JobName,
        JobClientReference,
        JobPoNumber,
        JobServiceGroup,
        JobService,
        JobCurrency,
        JobPricing,
        JobAssignedAt,
        JobDeadlineAt,
        JobWorkNotes,
        JobInstructions,
        JobSpecialStatuses,
    ];
    /// Client and currency are fixed; the project changes by reassignment.
    pub const JOB_PATCH: &[FieldId] = &[
        JobContact,
        JobName,
        JobClientReference,
        JobPoNumber,
        JobServiceGroup,
        JobService,
        JobPricing,
        JobAssignedAt,
        JobDeadlineAt,
        JobWorkNotes,
        JobInstructions,
        JobSpecialStatuses,
    ];
    pub const JOB_COMPLETION: &[FieldId] = &[JobCompletedAt];
    pub const JOB_MEMBERSHIP: &[FieldId] = &[JobMembership];
    pub const QUOTE_NEW: &[FieldId] = &[
        QuoteClient,
        QuoteContact,
        QuoteTitle,
        QuoteCurrency,
        QuoteRequestedOn,
        QuoteAnsweredOn,
        QuoteNotes,
        QuoteItems,
    ];
    pub const QUOTE_PATCH: &[FieldId] = &[
        QuoteContact,
        QuoteTitle,
        QuoteStatus,
        QuoteRequestedOn,
        QuoteAnsweredOn,
        QuoteNotes,
        QuoteItems,
    ];
    pub const QUOTE_DECISION: &[FieldId] = &[QuoteDecision];
    pub const QUOTE_CONVERSION: &[FieldId] = &[QuoteTarget];
    pub const INVOICE_DRAFT: &[FieldId] = &[
        InvoiceClient,
        InvoiceCurrency,
        InvoiceJobs,
        InvoiceComponents,
        InvoiceNotes,
        InvoiceDueOn,
    ];
    /// Client and currency of a draft are fixed.
    pub const INVOICE_DRAFT_PATCH: &[FieldId] =
        &[InvoiceJobs, InvoiceComponents, InvoiceNotes, InvoiceDueOn];
    pub const INVOICE_ISSUE: &[FieldId] = &[
        InvoiceIssueOn,
        InvoiceDueOn,
        InvoiceRate,
        DocumentTemplate,
        DocumentLanguage,
        DocumentFormat,
    ];
    pub const CREDIT_DRAFT: &[FieldId] = &[
        CreditNoteInvoice,
        CreditNoteScope,
        CreditNoteLines,
        CreditNoteNotes,
    ];
    pub const CREDIT_DRAFT_PATCH: &[FieldId] = &[CreditNoteScope, CreditNoteLines, CreditNoteNotes];
    pub const CREDIT_ISSUE: &[FieldId] = &[
        CreditNoteIssueOn,
        DocumentTemplate,
        DocumentLanguage,
        DocumentFormat,
    ];
    pub const REGENERATE: &[FieldId] = &[RegenerateTemplate, RegenerateLanguage, RegenerateFormat];
    pub const DOCUMENT_VOID: &[FieldId] = &[DocumentVoidedOn, DocumentVoidReason];
    pub const CASH_NEW: &[FieldId] = &[
        CashClient,
        CashCurrency,
        CashDate,
        CashAmounts,
        CashRate,
        CashFee,
        CashMethod,
        CashReference,
        CashNotes,
        CashAllocations,
    ];
    pub const ALLOCATION: &[FieldId] = &[
        AllocationDocument,
        AllocationDocumentAmount,
        AllocationCashAmount,
        AllocationEffectiveOn,
    ];
    pub const REVERSAL: &[FieldId] = &[ReversalEffectiveOn, ReversalReason];
    pub const ADJUSTMENT: &[FieldId] = &[
        AdjustmentInvoice,
        AdjustmentKind,
        AdjustmentAmount,
        AdjustmentEffectiveOn,
        AdjustmentReason,
    ];
    pub const RATE: &[FieldId] = &[RateCurrency, RateValue, RateOn, RateNote];
    pub const INVOICE_BATCH: &[FieldId] = &[BatchSelection, BatchComponents];
    pub const PAYMENT_BATCH: &[FieldId] = &[BatchItems];
    pub const PROPOSAL_NEW: &[FieldId] = &[ProposalKind, ProposalPayload, ProposalNote];
    pub const REMINDER: &[FieldId] = &[ReminderSubject, ReminderDueAt, ReminderNote];
    pub const TIMER: &[FieldId] = &[TimerJob];
    pub const TIME_CORRECTION: &[FieldId] = &[TimeSeconds, TimeReason];
    pub const KB_ARTICLE: &[FieldId] = &[KbParent, KbTitle, KbBody];
    pub const IMPORT_RUN: &[FieldId] = &[ImportScenario, ImportMapping, ImportLocale];
}

/// A hidden operation accepts no field from that interface.
const fn offered(exposure: Exposure, fields: &'static [FieldId]) -> &'static [FieldId] {
    match exposure {
        Exposure::Hidden => writable::NONE,
        Exposure::Read | Exposure::Write | Exposure::Confirm => fields,
    }
}

/// One row per operation. The last column names the writable fields, and the
/// narrower MCP list where the two interfaces differ.
macro_rules! operations {
    ($($variant:ident $code:literal $class:ident $cli:ident $mcp:ident
       $revision:ident $keyed:literal $fields:ident $(/ $mcp_fields:ident)?;)+) => {
        /// The closed set of backend operations.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum OperationId {
            $($variant),+
        }

        impl OperationId {
            pub const ALL: &'static [OperationId] = &[$(Self::$variant),+];

            /// Every row, in declaration order.
            pub const TABLE: &'static [OperationSpec] = &[$(*Self::$variant.spec()),+];

            pub const fn spec(self) -> &'static OperationSpec {
                match self {
                    $(Self::$variant => {
                        const SPEC: OperationSpec = OperationSpec {
                            code: $code,
                            capability: CapabilityClass::$class,
                            cli: Exposure::$cli,
                            mcp: Exposure::$mcp,
                            cli_fields: offered(Exposure::$cli, writable::$fields),
                            mcp_fields: offered(
                                Exposure::$mcp,
                                operations!(@mcp $fields $($mcp_fields)?),
                            ),
                            revision: RevisionRule::$revision,
                            keyed: $keyed,
                            audited: !matches!(
                                CapabilityClass::$class,
                                CapabilityClass::Read | CapabilityClass::Export
                            ),
                        };
                        &SPEC
                    })+
                }
            }

            pub fn code(self) -> &'static str {
                self.spec().code
            }
        }
    };
    (@mcp $fields:ident) => { writable::$fields };
    (@mcp $fields:ident $mcp_fields:ident) => { writable::$mcp_fields };
}

#[rustfmt::skip]
operations! {
    SessionCheck "session.check" Read Read Read None false NONE;
    DemoRead "demo.read" Read Read Hidden None false NONE;
    DemoIncrement "demo.increment" Write Write Hidden Expected false NONE;

    ClientList "client.list" Read Read Read None false NONE;
    ClientGet "client.get" Read Read Read None false NONE;
    ContactList "contact.list" Read Read Read None false NONE;
    ContactGet "contact.get" Read Read Read None false NONE;
    HistoryList "history.list" Read Read Read None false NONE;
    ClientCreate "client.create" Write Write Write None true CLIENT_NEW / CLIENT_NEW_MCP;
    ClientUpdate "client.update" Write Write Write Expected false CLIENT_PATCH / CLIENT_PATCH_MCP;
    ClientConvertProspect "client.convert_prospect" Write Write Write Expected false NONE;
    ClientArchive "client.archive" Destructive Confirm Hidden Expected false NONE;
    ClientUnarchive "client.unarchive" Write Write Hidden Expected false NONE;
    ContactCreate "contact.create" Write Write Write None true CONTACT_NEW;
    ContactUpdate "contact.update" Write Write Write Expected false CONTACT_PATCH;
    HistoryCreate "history.create" Write Write Write None true HISTORY_NEW;
    HistoryUpdate "history.update" Write Write Write Expected false HISTORY_PATCH;
    ContactArchive "contact.archive" Write Write Hidden Expected false NONE;
    ContactUnarchive "contact.unarchive" Write Write Hidden Expected false NONE;

    ServiceGroupList "service_group.list" Read Read Read None false NONE;
    ServiceList "service.list" Read Read Read None false NONE;
    ServiceGet "service.get" Read Read Read None false NONE;
    UnitList "unit.list" Read Read Read None false NONE;
    RatioList "ratio.list" Read Read Read None false NONE;
    PriceList "price.list" Read Read Read None false NONE;
    PriceGet "price.get" Read Read Read None false NONE;
    PriceResolve "price.resolve" Read Read Read None false NONE;
    PricePreviewItem "price.preview_item" Read Read Read None false NONE;
    ServiceGroupCreate "service_group.create" Write Write Hidden None true SERVICE_GROUP;
    ServiceGroupUpdate "service_group.update" Write Write Hidden Expected false SERVICE_GROUP;
    ServiceGroupArchive "service_group.archive" Write Write Hidden Expected false NONE;
    ServiceGroupUnarchive "service_group.unarchive" Write Write Hidden Expected false NONE;
    ServiceCreate "service.create" Write Write Hidden None true SERVICE;
    ServiceUpdate "service.update" Write Write Hidden Expected false SERVICE;
    ServiceArchive "service.archive" Write Write Hidden Expected false NONE;
    ServiceUnarchive "service.unarchive" Write Write Hidden Expected false NONE;
    UnitCreate "unit.create" Write Confirm Hidden None true UNIT;
    UnitUpdate "unit.update" Write Confirm Hidden Expected false UNIT;
    UnitArchive "unit.archive" Write Confirm Hidden Expected false NONE;
    UnitUnarchive "unit.unarchive" Write Confirm Hidden Expected false NONE;
    RatioCreate "ratio.create" Write Confirm Hidden None true RATIO;
    RatioUpdate "ratio.update" Write Confirm Hidden Expected false RATIO;
    RatioArchive "ratio.archive" Write Confirm Hidden Expected false NONE;
    PriceCreate "price.create" Financial Confirm Hidden None true PRICE_NEW;
    PriceUpdate "price.update" Financial Confirm Hidden Expected false PRICE_PATCH;
    PriceArchive "price.archive" Financial Confirm Hidden Expected false NONE;
    PriceUnarchive "price.unarchive" Financial Confirm Hidden Expected false NONE;
    PriceCopyToClient "price.copy_to_client" Financial Confirm Hidden None true PRICE_COPY;

    WorkflowGet "workflow.get" Read Read Read None false NONE;
    SpecialStatusList "special_status.list" Read Read Read None false NONE;
    ProjectList "project.list" Read Read Read None false NONE;
    ProjectGet "project.get" Read Read Read None false NONE;
    JobList "job.list" Read Read Read None false NONE;
    JobGet "job.get" Read Read Read None false NONE;
    QuoteList "quote.list" Read Read Read None false NONE;
    QuoteGet "quote.get" Read Read Read None false NONE;
    WorkflowSet "workflow.set" Admin Hidden Hidden Expected false NONE;
    SpecialStatusDefine "special_status.define" Admin Hidden Hidden None false NONE;
    SpecialStatusUpdate "special_status.update" Admin Hidden Hidden Expected false NONE;
    SpecialStatusArchive "special_status.archive" Admin Hidden Hidden Expected false NONE;
    ProjectCreate "project.create" Write Write Write None true PROJECT_NEW;
    ProjectUpdate "project.update" Write Write Write Expected false PROJECT_PATCH;
    ProjectComplete "project.complete" Write Write Write Expected false PROJECT_COMPLETION;
    ProjectReopen "project.reopen" Write Write Write Expected false NONE;
    ProjectCancel "project.cancel" Destructive Confirm Hidden Expected false NONE;
    JobCreate "job.create" Write Write Write None true JOB_NEW;
    JobUpdate "job.update" Write Write Write Expected false JOB_PATCH;
    JobComplete "job.complete" Write Write Write Expected false JOB_COMPLETION;
    JobReopen "job.reopen" Write Write Write Expected false NONE;
    JobReassign "job.reassign" Write Write Write Expected false JOB_MEMBERSHIP;
    JobCancel "job.cancel" Destructive Confirm Hidden Expected false NONE;
    QuoteCreate "quote.create" Draft Write Write None true QUOTE_NEW;
    QuoteUpdate "quote.update" Draft Write Write Expected false QUOTE_PATCH;
    QuoteClone "quote.clone" Draft Write Write None true NONE;
    QuoteDecide "quote.decide" Write Write Hidden Expected false QUOTE_DECISION;
    QuoteConvert "quote.convert" Write Write Write Expected true QUOTE_CONVERSION;

    DocumentList "document.list" Read Read Hidden None false NONE;
    DocumentGet "document.get" Read Read Hidden None false NONE;
    DocumentPreview "document.preview" Read Read Hidden None false NONE;
    DocumentVerify "document.verify" Read Read Hidden None false NONE;
    IssuerGet "issuer.get" Read Read Hidden None false NONE;
    TemplateList "template.list" Read Read Hidden None false NONE;
    TemplateGet "template.get" Read Read Hidden None false NONE;
    TemplateResolve "template.resolve" Read Read Hidden None false NONE;
    TemplateVariables "template.variables" Read Read Hidden None false NONE;
    DocumentExportPdf "document.export_pdf" Export Read Hidden None false NONE;
    DocumentExportBundle "document.export_bundle" Export Read Hidden None false NONE;
    DocumentRegenerate "document.regenerate" Write Write Hidden None true REGENERATE;
    DocumentGenerate "document.generate" Write Hidden Hidden None true NONE;
    DocumentCaptureFacts "document.capture_facts" Financial Hidden Hidden Expected true NONE;
    DocumentOpen "document.open" Read Hidden Hidden None false NONE;
    DocumentPrint "document.print" Read Hidden Hidden None false NONE;
    FileOpen "file.open" Read Hidden Hidden None false NONE;
    ValidatorStatus "validator.status" Read Hidden Hidden None false NONE;
    TemplateHighlight "template.highlight" Read Hidden Hidden None false NONE;
    TemplateCheck "template.check" Read Hidden Hidden None false NONE;
    TemplateDraftFileGet "template.draft_file_get" Read Hidden Hidden None false NONE;
    FilesList "files.list" Read Hidden Hidden None false NONE;
    FileGet "file.get" Read Hidden Hidden None false NONE;
    FoldersGet "folders.get" Read Hidden Hidden None false NONE;
    FolderTemplateList "folder_template.list" Read Hidden Hidden None false NONE;
    FileIncidentList "file_incident.list" Read Hidden Hidden None false NONE;
    DocumentSaveAs "document.save_as" Export Hidden Hidden None false NONE;
    TemplateExport "template.export" Export Hidden Hidden None false NONE;
    TemplateDerive "template.derive" Write Hidden Hidden None false NONE;
    TemplateCustomize "template.customize" Write Hidden Hidden None false NONE;
    TemplateDraftFilePut "template.draft_file_put" Write Hidden Hidden Expected false NONE;
    TemplateCheckout "template.checkout" Write Hidden Hidden Expected false NONE;
    TemplateReload "template.reload" Write Hidden Hidden Expected false NONE;
    TemplatePromote "template.promote" Write Hidden Hidden Expected false NONE;
    TemplateDiscardDraft "template.discard_draft" Write Hidden Hidden Expected false NONE;
    TemplateImport "template.import" Write Hidden Hidden None false NONE;
    LegacyCatalogue "legacy.catalogue" Write Hidden Hidden None false NONE;
    LegacyMap "legacy.map" Write Hidden Hidden None false NONE;
    TemplateSetDefault "template.set_default" Admin Hidden Hidden Expected false NONE;
    IssuerSave "issuer.save" Admin Hidden Hidden Expected false NONE;
    ValidatorSet "validator.set" Admin Hidden Hidden None false NONE;
    BusinessRootSet "business_root.set" Admin Hidden Hidden None false NONE;
    FolderTemplateSave "folder_template.save" Admin Hidden Hidden Expected false NONE;
    FoldersEnsure "folders.ensure" Write Hidden Hidden None false NONE;
    FolderAdopt "folder.adopt" Write Hidden Hidden None false NONE;
    FilesAssociate "files.associate" Write Hidden Hidden None false NONE;
    FilesRescan "files.rescan" Write Hidden Hidden None false NONE;
    FilesReconcile "files.reconcile" Write Hidden Hidden None false NONE;
    FileRemoveReference "file.remove_reference" Write Hidden Hidden Expected false NONE;
    FileSetBackupInclusion "file.set_backup_inclusion" Write Hidden Hidden Expected false NONE;
    FileRestoreWorkingCopy "file.restore_working_copy" Write Hidden Hidden Expected false NONE;
    FileDelete "file.delete" Destructive Hidden Hidden Expected false NONE;
    RelocationCleanup "relocation.cleanup" Destructive Hidden Hidden Expected false NONE;
    RelocationRun "relocation.run" Maintenance Hidden Hidden None true NONE;
    FoldersBulkRename "folders.bulk_rename" Maintenance Hidden Hidden None true NONE;
    FilesRecover "files.recover" Maintenance Hidden Hidden None false NONE;
    FilesSweepOrphans "files.sweep_orphans" Maintenance Hidden Hidden None false NONE;

    FinanceToday "finance.today" Read Read Read None false NONE;
    InvoiceList "invoice.list" Read Read Read None false NONE;
    InvoiceGet "invoice.get" Read Read Read None false NONE;
    InvoiceBillableJobs "invoice.billable_jobs" Read Read Read None false NONE;
    InvoiceCalculate "invoice.calculate" Read Read Read None false NONE;
    CreditNoteList "credit_note.list" Read Read Read None false NONE;
    CreditNoteGet "credit_note.get" Read Read Read None false NONE;
    PaymentList "payment.list" Read Read Read None false NONE;
    PaymentGet "payment.get" Read Read Read None false NONE;
    RefundList "refund.list" Read Read Read None false NONE;
    RefundGet "refund.get" Read Read Read None false NONE;
    SettlementGet "settlement.get" Read Read Read None false NONE;
    SettlementSimulate "settlement.simulate" Read Read Read None false NONE;
    AccountGet "account.get" Read Read Read None false NONE;
    AccountActivity "account.activity" Read Read Read None false NONE;
    FinanceSummary "finance.summary" Read Read Read None false NONE;
    FinanceRealizedFx "finance.realized_fx" Read Read Read None false NONE;
    FinanceValuation "finance.valuation" Read Read Read None false NONE;
    FxRateList "fx_rate.list" Read Read Read None false NONE;
    FxRateSuggest "fx_rate.suggest" Read Read Read None false NONE;
    BatchInvoicePreview "batch.invoice_preview" Read Read Read None false NONE;
    BatchPaymentPreview "batch.payment_preview" Read Read Read None false NONE;
    BatchGet "batch.get" Read Read Read None false NONE;
    NumberingList "numbering.list" Read Read Hidden None false NONE;
    FinanceExport "finance.export" Export Read Hidden None false NONE;

    InvoiceCreateDraft "invoice.create_draft" Draft Write Write None true INVOICE_DRAFT;
    InvoiceUpdateDraft "invoice.update_draft" Draft Write Write Expected false INVOICE_DRAFT_PATCH;
    InvoiceDiscardDraft "invoice.discard_draft" Draft Write Hidden Expected false NONE;
    InvoiceCorrect "invoice.correct" Draft Write Hidden Expected true NONE;
    CreditNoteCreateDraft "credit_note.create_draft" Draft Write Write None true CREDIT_DRAFT;
    CreditNoteUpdateDraft "credit_note.update_draft" Draft Write Write Expected false CREDIT_DRAFT_PATCH;
    CreditNoteDiscardDraft "credit_note.discard_draft" Draft Write Hidden Expected false NONE;
    BatchInvoiceCommit "batch.invoice_commit" Draft Confirm Hidden None true INVOICE_BATCH;

    InvoiceIssue "invoice.issue" Financial Confirm Hidden Expected true INVOICE_ISSUE;
    InvoiceVoid "invoice.void" Financial Confirm Hidden Expected false DOCUMENT_VOID;
    CreditNoteVoid "credit_note.void" Financial Confirm Hidden Expected false DOCUMENT_VOID;
    CreditNoteIssue "credit_note.issue" Financial Confirm Hidden Expected true CREDIT_ISSUE;
    PaymentRecord "payment.record" Financial Confirm Hidden None true CASH_NEW;
    RefundRecord "refund.record" Financial Confirm Hidden None true CASH_NEW;
    PaymentAllocate "payment.allocate" Financial Confirm Hidden Expected true ALLOCATION;
    RefundAllocate "refund.allocate" Financial Confirm Hidden Expected true ALLOCATION;
    PaymentReverse "payment.reverse" Financial Confirm Hidden Expected false REVERSAL;
    RefundReverse "refund.reverse" Financial Confirm Hidden Expected false REVERSAL;
    AdjustmentRecord "adjustment.record" Financial Confirm Hidden None true ADJUSTMENT;
    SettlementReverse "settlement.reverse" Financial Confirm Hidden Expected false REVERSAL;
    FxRateAdd "fx_rate.add" Financial Confirm Hidden None true RATE;
    FxRateSupersede "fx_rate.supersede" Financial Confirm Hidden Expected false RATE;
    BatchPaymentCommit "batch.payment_commit" Financial Confirm Hidden None true PAYMENT_BATCH;

    NumberingDefine "numbering.define" Admin Hidden Hidden None false NONE;
    NumberingUpdate "numbering.update" Admin Hidden Hidden Expected false NONE;
    NumberingArchive "numbering.archive" Admin Hidden Hidden Expected false NONE;
    NumberingSetNext "numbering.set_next" Admin Hidden Hidden Expected false NONE;
    SettingsSetBaseCurrency "settings.set_base_currency" Admin Hidden Hidden Expected false NONE;
    SettingsGetBaseCurrency "settings.get_base_currency" Read Hidden Hidden None false NONE;
    FinanceSaveExport "finance.save_export" Export Hidden Hidden None false NONE;

    ProposalSimulate "proposal.simulate" Read Read Read None false NONE;
    ProposalList "proposal.list" Read Read Read None false NONE;
    ProposalGet "proposal.get" Read Read Read None false NONE;
    ProposalCreate "proposal.create" Write Write Write None true PROPOSAL_NEW;
    ProposalApprove "proposal.approve" Write Hidden Hidden Expected false NONE;
    ProposalReject "proposal.reject" Write Hidden Hidden Expected false NONE;
    ProposalExecute "proposal.execute" Financial Hidden Hidden Expected true NONE;

    ViewList "view.list" Read Hidden Hidden None false NONE;
    ViewSave "view.save" Write Hidden Hidden Expected false NONE;
    ViewRename "view.rename" Write Hidden Hidden Expected false NONE;
    ViewDelete "view.delete" Write Hidden Hidden Expected false NONE;

    SearchRecords "search.records" Read Read Read None false NONE;
    DashboardGet "dashboard.get" Read Read Read None false NONE;
    CalendarRange "calendar.range" Read Read Read None false NONE;
    ReminderList "reminder.list" Read Read Read None false NONE;
    TimerGet "timer.get" Read Read Read None false NONE;
    TimeEntryList "time_entry.list" Read Read Read None false NONE;
    ReminderSave "reminder.save" Write Write Write Expected false REMINDER;
    ReminderDismiss "reminder.dismiss" Write Write Write Expected false NONE;
    TimerStart "timer.start" Write Write Write None false TIMER;
    TimerPause "timer.pause" Write Write Write Expected false NONE;
    TimerResume "timer.resume" Write Write Write Expected false NONE;
    TimerStop "timer.stop" Write Write Write Expected false NONE;
    TimeEntryCorrect "time_entry.correct" Write Confirm Hidden Expected false TIME_CORRECTION;
    TimerRecover "timer.recover" Write Hidden Hidden Expected false NONE;
    TimeEntryApply "time_entry.apply" Write Hidden Hidden Expected false NONE;
    SearchRebuild "search.rebuild" Maintenance Hidden Hidden None false NONE;

    KbList "kb.list" Read Read Read None false NONE;
    KbGet "kb.get" Read Read Read None false NONE;
    KbSave "kb.save" Write Write Write Expected false KB_ARTICLE;
    KbDelete "kb.delete" Destructive Confirm Hidden Expected false NONE;
    KbResolveConflict "kb.resolve_conflict" Write Hidden Hidden Expected false NONE;
    KbAttach "kb.attach" Write Hidden Hidden Expected false NONE;

    ExportRecords "export.records" Export Read Hidden None false NONE;
    ImportDryRun "import.dry_run" Read Read Hidden None false NONE;
    ImportGet "import.get" Read Read Hidden None false NONE;
    ImportRun "import.run" Maintenance Confirm Hidden None true IMPORT_RUN;

    MigrationInventory "migration.inventory" Read Read Hidden None false NONE;
    MigrationDryRun "migration.dry_run" Read Read Hidden None false NONE;
    MigrationReport "migration.report" Read Read Hidden None false NONE;
    MigrationStage "migration.stage" Maintenance Confirm Hidden None true NONE;
    MigrationSignoff "migration.signoff" Maintenance Hidden Hidden Expected false NONE;
    MigrationAbandon "migration.abandon" Maintenance Hidden Hidden Expected false NONE;
}

/// AD-24: no class that moves money, destroys, maintains, administers or
/// exports is ever offered to MCP.
pub const fn mcp_class_ok(specs: &[OperationSpec]) -> bool {
    let mut index = 0;
    while index < specs.len() {
        let spec = &specs[index];
        let restricted = matches!(
            spec.capability,
            CapabilityClass::Financial
                | CapabilityClass::Destructive
                | CapabilityClass::Maintenance
                | CapabilityClass::Admin
                | CapabilityClass::Export
        );
        if restricted && !matches!(spec.mcp, Exposure::Hidden) {
            return false;
        }
        index += 1;
    }
    true
}

const _: () = assert!(mcp_class_ok(OperationId::TABLE));

impl Serialize for OperationId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}
