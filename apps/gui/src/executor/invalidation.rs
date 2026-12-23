//! Which modules a finished operation makes stale.
//!
//! One table replaces the lists the window kept by hand after each write. The
//! match names every operation and has no wildcard arm, so a new registry row
//! does not compile until it is placed here. A read, a preview and an
//! operation that only reports invalidate nothing.

use wl_backend_api::OperationId;

/// A module whose cached pages and records an operation may have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Module {
    Clients,
    Catalog,
    Prices,
    Projects,
    Jobs,
    Quotes,
    Invoices,
    CreditNotes,
    Payments,
    Refunds,
    Batch,
    Accounts,
    Rates,
    Files,
    Templates,
    Documents,
    Proposals,
    Settings,
    Search,
    Time,
    Calendar,
    Dashboard,
    Knowledge,
}

const NONE: &[Module] = &[];
const CLIENTS: &[Module] = &[Module::Clients];
const CATALOG: &[Module] = &[Module::Catalog, Module::Prices];
const PRICES: &[Module] = &[Module::Prices];
const STATUS: &[Module] = &[Module::Jobs, Module::Projects, Module::Quotes];
const PROJECT: &[Module] = &[Module::Projects, Module::Jobs, Module::Batch];
const JOB: &[Module] = &[Module::Jobs, Module::Projects, Module::Batch];
const QUOTE: &[Module] = &[Module::Quotes];
const QUOTE_CONVERT: &[Module] = &[Module::Quotes, Module::Jobs, Module::Projects];
const DOCUMENT: &[Module] = &[Module::Documents, Module::Files];
const FACTS: &[Module] = &[Module::Documents, Module::Invoices, Module::CreditNotes];
const TEMPLATE: &[Module] = &[Module::Templates];
const TEMPLATE_DEFAULT: &[Module] = &[Module::Templates, Module::Documents];
const FILES: &[Module] = &[Module::Files];
const FILES_DOCS: &[Module] = &[Module::Files, Module::Documents];
const SETTINGS: &[Module] = &[Module::Settings];
/// Choosing the Business root changes what Files and the knowledgebase read.
const BUSINESS_ROOT: &[Module] = &[Module::Settings, Module::Files, Module::Knowledge];
/// Moving or recovering the Business root changes where Settings and the
/// knowledgebase read from, and the files of a document.
const FILES_ROOT_MOVE: &[Module] = &[
    Module::Files,
    Module::Documents,
    Module::Settings,
    Module::Knowledge,
];
const INVOICE_DRAFT: &[Module] = &[Module::Invoices, Module::Documents];
/// Issuing consumes a number, which the numbering group of Settings shows.
const INVOICE_ISSUE: &[Module] = &[
    Module::Invoices,
    Module::Accounts,
    Module::Payments,
    Module::Documents,
    Module::Settings,
];
const INVOICE_VOID: &[Module] = &[
    Module::Invoices,
    Module::Accounts,
    Module::Payments,
    Module::Documents,
    Module::Jobs,
    Module::CreditNotes,
];
const CREDIT_DRAFT: &[Module] = &[Module::CreditNotes, Module::Documents];
const CREDIT_ISSUE: &[Module] = &[
    Module::CreditNotes,
    Module::Invoices,
    Module::Accounts,
    Module::Payments,
    Module::Refunds,
    Module::Documents,
    Module::Settings,
];
const PAYMENT: &[Module] = &[
    Module::Payments,
    Module::Accounts,
    Module::Invoices,
    Module::Jobs,
    Module::CreditNotes,
    Module::Refunds,
];
const REFUND: &[Module] = &[
    Module::Refunds,
    Module::Accounts,
    Module::CreditNotes,
    Module::Invoices,
    Module::Payments,
];
const ADJUSTMENT: &[Module] = &[
    Module::Accounts,
    Module::Invoices,
    Module::Payments,
    Module::CreditNotes,
];
const RATES: &[Module] = &[Module::Rates, Module::Accounts, Module::Invoices];
const BATCH: &[Module] = &[
    Module::Batch,
    Module::Accounts,
    Module::Invoices,
    Module::Jobs,
    Module::Payments,
    Module::CreditNotes,
    Module::Refunds,
    Module::Documents,
];
const BASE_CURRENCY: &[Module] = &[
    Module::Settings,
    Module::Accounts,
    Module::Rates,
    Module::Invoices,
    Module::CreditNotes,
];
const NUMBERING: &[Module] = &[Module::Settings, Module::Invoices, Module::CreditNotes];
const PROPOSAL: &[Module] = &[Module::Proposals];
const SEARCH_INDEX: &[Module] = &[Module::Search];
const TIMER: &[Module] = &[Module::Time];
const TIME_APPLIED: &[Module] = &[Module::Time, Module::Jobs, Module::Projects, Module::Batch];
const REMINDER: &[Module] = &[Module::Calendar, Module::Dashboard];
/// An article is a managed file, and its text is indexed.
const KNOWLEDGE: &[Module] = &[Module::Knowledge, Module::Files, Module::Search];
/// A structured import creates clients, contacts or jobs.
const IMPORT: &[Module] = &[
    Module::Clients,
    Module::Jobs,
    Module::Projects,
    Module::Batch,
    Module::Search,
    Module::Calendar,
    Module::Dashboard,
];
/// Activating a migrated dataset replaces everything the window shows.
const DATASET_REPLACED: &[Module] = &[
    Module::Clients,
    Module::Catalog,
    Module::Prices,
    Module::Projects,
    Module::Jobs,
    Module::Quotes,
    Module::Invoices,
    Module::CreditNotes,
    Module::Payments,
    Module::Refunds,
    Module::Batch,
    Module::Accounts,
    Module::Rates,
    Module::Files,
    Module::Templates,
    Module::Documents,
    Module::Proposals,
    Module::Settings,
    Module::Search,
    Module::Time,
    Module::Calendar,
    Module::Dashboard,
    Module::Knowledge,
];
const PROPOSAL_EXEC: &[Module] = &[
    Module::Proposals,
    Module::Clients,
    Module::Jobs,
    Module::Invoices,
    Module::CreditNotes,
    Module::Payments,
    Module::Refunds,
    Module::Accounts,
    Module::Catalog,
    Module::Prices,
    Module::Projects,
    Module::Quotes,
];

/// The modules to read again once `operation` has been applied. Over-listing a
/// module costs one read; under-listing shows stale money.
pub const fn invalidates(operation: OperationId) -> &'static [Module] {
    // TABLE-START
    match operation {
        OperationId::ClientCreate
        | OperationId::ClientUpdate
        | OperationId::ClientConvertProspect
        | OperationId::ClientArchive
        | OperationId::ClientUnarchive
        | OperationId::ContactCreate
        | OperationId::ContactUpdate
        | OperationId::HistoryCreate
        | OperationId::HistoryUpdate
        | OperationId::ContactArchive
        | OperationId::ContactUnarchive => CLIENTS,
        OperationId::ServiceGroupCreate
        | OperationId::ServiceGroupUpdate
        | OperationId::ServiceGroupArchive
        | OperationId::ServiceGroupUnarchive
        | OperationId::ServiceCreate
        | OperationId::ServiceUpdate
        | OperationId::ServiceArchive
        | OperationId::ServiceUnarchive
        | OperationId::UnitCreate
        | OperationId::UnitUpdate
        | OperationId::UnitArchive
        | OperationId::UnitUnarchive
        | OperationId::RatioCreate
        | OperationId::RatioUpdate
        | OperationId::RatioArchive
        | OperationId::LegacyCatalogue
        | OperationId::LegacyMap => CATALOG,
        OperationId::PriceCreate
        | OperationId::PriceUpdate
        | OperationId::PriceArchive
        | OperationId::PriceUnarchive
        | OperationId::PriceCopyToClient => PRICES,
        OperationId::WorkflowSet
        | OperationId::SpecialStatusDefine
        | OperationId::SpecialStatusUpdate
        | OperationId::SpecialStatusArchive => STATUS,
        OperationId::ProjectCreate
        | OperationId::ProjectUpdate
        | OperationId::ProjectComplete
        | OperationId::ProjectReopen
        | OperationId::ProjectCancel => PROJECT,
        OperationId::JobCreate
        | OperationId::JobUpdate
        | OperationId::JobComplete
        | OperationId::JobReopen
        | OperationId::JobReassign
        | OperationId::JobCancel => JOB,
        OperationId::QuoteCreate
        | OperationId::QuoteUpdate
        | OperationId::QuoteClone
        | OperationId::QuoteDecide => QUOTE,
        OperationId::QuoteConvert => QUOTE_CONVERT,
        OperationId::DocumentExportPdf
        | OperationId::DocumentExportBundle
        | OperationId::DocumentRegenerate
        | OperationId::DocumentGenerate => DOCUMENT,
        OperationId::DocumentCaptureFacts => FACTS,
        OperationId::TemplateDerive
        | OperationId::TemplateCustomize
        | OperationId::TemplateDraftFilePut
        | OperationId::TemplateCheckout
        | OperationId::TemplateReload
        | OperationId::TemplateDiscardDraft
        | OperationId::TemplateImport => TEMPLATE,
        OperationId::TemplatePromote | OperationId::TemplateSetDefault => TEMPLATE_DEFAULT,
        OperationId::DocumentSaveAs
        | OperationId::TemplateExport
        | OperationId::FoldersEnsure
        | OperationId::FolderAdopt
        | OperationId::FilesAssociate
        | OperationId::FilesRescan
        | OperationId::FilesReconcile
        | OperationId::FileRemoveReference
        | OperationId::FileSetBackupInclusion
        | OperationId::RelocationCleanup
        | OperationId::FoldersBulkRename
        | OperationId::FilesSweepOrphans
        | OperationId::FinanceSaveExport => FILES,
        OperationId::FileRestoreWorkingCopy | OperationId::FileDelete => FILES_DOCS,
        OperationId::RelocationRun | OperationId::FilesRecover => FILES_ROOT_MOVE,
        OperationId::BusinessRootSet => BUSINESS_ROOT,
        OperationId::IssuerSave | OperationId::ValidatorSet | OperationId::FolderTemplateSave => {
            SETTINGS
        }
        OperationId::InvoiceCreateDraft
        | OperationId::InvoiceUpdateDraft
        | OperationId::InvoiceDiscardDraft
        | OperationId::InvoiceCorrect => INVOICE_DRAFT,
        OperationId::InvoiceIssue => INVOICE_ISSUE,
        OperationId::InvoiceVoid => INVOICE_VOID,
        OperationId::CreditNoteCreateDraft
        | OperationId::CreditNoteUpdateDraft
        | OperationId::CreditNoteDiscardDraft => CREDIT_DRAFT,
        OperationId::CreditNoteVoid | OperationId::CreditNoteIssue => CREDIT_ISSUE,
        OperationId::PaymentRecord | OperationId::PaymentAllocate | OperationId::PaymentReverse => {
            PAYMENT
        }
        OperationId::RefundRecord | OperationId::RefundAllocate | OperationId::RefundReverse => {
            REFUND
        }
        OperationId::AdjustmentRecord | OperationId::SettlementReverse => ADJUSTMENT,
        OperationId::FxRateAdd | OperationId::FxRateSupersede => RATES,
        OperationId::BatchInvoiceCommit | OperationId::BatchPaymentCommit => BATCH,
        OperationId::SettingsSetBaseCurrency => BASE_CURRENCY,
        OperationId::NumberingDefine
        | OperationId::NumberingUpdate
        | OperationId::NumberingArchive
        | OperationId::NumberingSetNext => NUMBERING,
        OperationId::ProposalCreate
        | OperationId::ProposalApprove
        | OperationId::ProposalReject => PROPOSAL,
        OperationId::ProposalExecute => PROPOSAL_EXEC,
        OperationId::SearchRebuild => SEARCH_INDEX,
        OperationId::TimerStart
        | OperationId::TimerPause
        | OperationId::TimerResume
        | OperationId::TimerStop
        | OperationId::TimerRecover
        | OperationId::TimeEntryCorrect => TIMER,
        OperationId::TimeEntryApply => TIME_APPLIED,
        OperationId::ReminderSave | OperationId::ReminderDismiss => REMINDER,
        OperationId::KbSave
        | OperationId::KbDelete
        | OperationId::KbResolveConflict
        | OperationId::KbAttach => KNOWLEDGE,
        OperationId::ImportRun => IMPORT,
        OperationId::MigrationSignoff => DATASET_REPLACED,
        OperationId::SessionCheck
        | OperationId::DemoRead
        | OperationId::DemoIncrement
        | OperationId::ClientList
        | OperationId::ClientGet
        | OperationId::ContactList
        | OperationId::ContactGet
        | OperationId::HistoryList
        | OperationId::ServiceGroupList
        | OperationId::ServiceList
        | OperationId::ServiceGet
        | OperationId::UnitList
        | OperationId::RatioList
        | OperationId::PriceList
        | OperationId::PriceGet
        | OperationId::PriceResolve
        | OperationId::PricePreviewItem
        | OperationId::WorkflowGet
        | OperationId::SpecialStatusList
        | OperationId::ProjectList
        | OperationId::ProjectGet
        | OperationId::JobList
        | OperationId::JobGet
        | OperationId::QuoteList
        | OperationId::QuoteGet
        | OperationId::DocumentList
        | OperationId::DocumentGet
        | OperationId::DocumentPreview
        | OperationId::DocumentVerify
        | OperationId::IssuerGet
        | OperationId::TemplateList
        | OperationId::TemplateGet
        | OperationId::TemplateResolve
        | OperationId::TemplateVariables
        | OperationId::DocumentOpen
        | OperationId::DocumentPrint
        | OperationId::FileOpen
        | OperationId::ValidatorStatus
        | OperationId::TemplateHighlight
        | OperationId::TemplateCheck
        | OperationId::TemplateDraftFileGet
        | OperationId::FilesList
        | OperationId::FileGet
        | OperationId::FoldersGet
        | OperationId::FolderTemplateList
        | OperationId::FileIncidentList
        | OperationId::FinanceToday
        | OperationId::InvoiceList
        | OperationId::InvoiceGet
        | OperationId::InvoiceBillableJobs
        | OperationId::InvoiceCalculate
        | OperationId::CreditNoteList
        | OperationId::CreditNoteGet
        | OperationId::PaymentList
        | OperationId::PaymentGet
        | OperationId::RefundList
        | OperationId::RefundGet
        | OperationId::SettlementGet
        | OperationId::SettlementSimulate
        | OperationId::AccountGet
        | OperationId::AccountActivity
        | OperationId::FinanceSummary
        | OperationId::FinanceRealizedFx
        | OperationId::FinanceValuation
        | OperationId::FxRateList
        | OperationId::FxRateSuggest
        | OperationId::BatchInvoicePreview
        | OperationId::BatchPaymentPreview
        | OperationId::BatchGet
        | OperationId::NumberingList
        | OperationId::FinanceExport
        | OperationId::SettingsGetBaseCurrency
        | OperationId::ProposalSimulate
        | OperationId::ProposalList
        | OperationId::ProposalGet
        | OperationId::ViewList
        | OperationId::SearchRecords
        | OperationId::DashboardGet
        | OperationId::CalendarRange
        | OperationId::ReminderList
        | OperationId::TimerGet
        | OperationId::TimeEntryList
        | OperationId::KbList
        | OperationId::KbGet
        | OperationId::ExportRecords
        | OperationId::ImportDryRun
        | OperationId::ImportGet => NONE,
        // Staging builds a separate dataset and abandoning discards it: the
        // active dataset, and so every cached page, is unchanged.
        OperationId::MigrationInventory
        | OperationId::MigrationDryRun
        | OperationId::MigrationReport
        | OperationId::MigrationStage
        | OperationId::MigrationAbandon => NONE,
        // A saved view is read back by the grid that owns it, not cached by a
        // module, so saving, renaming or deleting one makes no module stale.
        OperationId::ViewSave | OperationId::ViewRename | OperationId::ViewDelete => NONE,
    }
    // TABLE-END
}
