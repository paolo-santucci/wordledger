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

#[derive(Debug)]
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
    /// True for every mutation.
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

            pub fn spec(self) -> &'static OperationSpec {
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
                            audited: !matches!(CapabilityClass::$class, CapabilityClass::Read),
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
    DemoRead "demo.read" Read Read Read None false NONE;
    DemoIncrement "demo.increment" Write Write Write Expected false NONE;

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
}

impl Serialize for OperationId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}
