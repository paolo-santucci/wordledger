//! The MCP tool catalogue and call routing, generated from the operation registry.
//!
//! A tool is an operation the registry offers to MCP: its name is the operation
//! code with `.` replaced by `_`. Routing is one exhaustive match over
//! [`OperationId`] with no wildcard arm, so a new registry row does not compile
//! until it is routed or declared not offered.

use std::sync::Arc;

use rmcp::model::Tool;
use serde_json::{Value, json};
use wl_backend_api::{
    ArticleId, BackendError, CalendarBackend, CreateProposal, CrmBackend, Cursor, DashboardBackend,
    DeserializeOwned, Exposure, ExternalInterface, FinanceBackend, IdempotencyKey, JobId,
    KnowledgeBackend, OperationId, Page, PageRequest, PricingBackend, ProposalBackend,
    ProposalQuery, ProposedAction, QuoteBackend, RequestProblem, SearchBackend, SearchQuery,
    Serialize, TimeBackend, WorkBackend,
};
use wl_backend_local::LocalBackend;

use crate::schema::{
    ArgumentProblem, JsonObject, MAX_CURSOR_CHARS, MAX_KEY_CHARS, MAX_REVISION,
    MCP_DEFAULT_PAGE_SIZE, MCP_MAX_PAGE_SIZE, check_arguments, definition,
};

pub const UNKNOWN_TOOL: &str = "UNKNOWN_TOOL";
pub const UNKNOWN_ARGUMENT: &str = "UNKNOWN_ARGUMENT";
pub const MISSING_ARGUMENT: &str = "MISSING_ARGUMENT";
pub const INVALID_ARGUMENT: &str = "INVALID_ARGUMENT";

/// A proposal simulation stores nothing, so the key it needs by shape is fixed.
const SIMULATION_KEY: &str = "simulation";

/// Why a call produced no result.
#[derive(Debug, PartialEq)]
pub enum CallError {
    /// The call does not fit the tool: a protocol error with this code.
    Protocol(&'static str),
    /// The backend refused or failed: a tool error with the backend's code.
    Backend(BackendError),
    /// A result that cannot be written as JSON.
    Serialization,
}

impl From<BackendError> for CallError {
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

impl From<ArgumentProblem> for CallError {
    fn from(problem: ArgumentProblem) -> Self {
        Self::Protocol(match problem {
            ArgumentProblem::Unknown => UNKNOWN_ARGUMENT,
            ArgumentProblem::Missing => MISSING_ARGUMENT,
        })
    }
}

type Outcome = Result<Value, CallError>;

/// The tool name of an operation: its code with `_` for `.`.
pub fn tool_name(op: OperationId) -> String {
    op.code().replace('.', "_")
}

/// The operation a tool name stands for. A name the registry never offers to
/// MCP, in any mode, resolves to nothing: such a call is an unknown tool.
pub fn operation_for(name: &str) -> Option<OperationId> {
    OperationId::ALL
        .iter()
        .copied()
        .find(|op| op.spec().mcp != Exposure::Hidden && tool_name(*op) == name)
}

/// The tools for the operations offered now, in registry order.
pub fn advertised(offered: &[OperationId]) -> Vec<Tool> {
    offered
        .iter()
        .filter_map(|op| {
            let definition = definition(*op)?;
            Some(Tool::new(
                tool_name(*op),
                definition.description,
                Arc::new(definition.input),
            ))
        })
        .collect()
}

/// The arguments of one call, taken out as they are used.
pub struct Args(JsonObject);

impl Args {
    pub fn new(arguments: JsonObject) -> Self {
        Self(arguments)
    }

    fn take<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, CallError> {
        let value = self
            .0
            .remove(name)
            .ok_or(CallError::Protocol(MISSING_ARGUMENT))?;
        serde_json::from_value(value).map_err(|_| CallError::Protocol(INVALID_ARGUMENT))
    }

    /// Absent and `null` are the same: no value.
    fn optional<T: DeserializeOwned>(&mut self, name: &str) -> Result<Option<T>, CallError> {
        match self.0.remove(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => serde_json::from_value(value)
                .map(Some)
                .map_err(|_| CallError::Protocol(INVALID_ARGUMENT)),
        }
    }

    fn id<T: DeserializeOwned>(&mut self) -> Result<T, CallError> {
        self.take("id")
    }

    fn revision(&mut self) -> Result<i64, CallError> {
        let invalid = CallError::Protocol(INVALID_ARGUMENT);
        let value = self
            .0
            .remove("expected_revision")
            .ok_or(CallError::Protocol(MISSING_ARGUMENT))?;
        match value.as_u64() {
            Some(revision) if revision <= MAX_REVISION => {
                i64::try_from(revision).map_err(|_| invalid)
            }
            _ => Err(invalid),
        }
    }

    fn key(&mut self) -> Result<IdempotencyKey, CallError> {
        let key: String = self.take("idempotency_key")?;
        if key.is_empty() || key.chars().count() > MAX_KEY_CHARS {
            return Err(CallError::Protocol(INVALID_ARGUMENT));
        }
        Ok(IdempotencyKey(key))
    }

    /// The page asked for, bounded for MCP. A page size above the maximum is
    /// the backend's own page-size refusal.
    fn page(&mut self) -> Result<PageRequest, CallError> {
        let limit = self.limit()?.unwrap_or(MCP_DEFAULT_PAGE_SIZE);
        let cursor: Option<String> = self.optional("cursor")?;
        if cursor
            .as_ref()
            .is_some_and(|text| text.chars().count() > MAX_CURSOR_CHARS)
        {
            return Err(BackendError::InvalidRequest(RequestProblem::Cursor).into());
        }
        Ok(PageRequest {
            limit: Some(limit),
            cursor: cursor.map(Cursor),
        })
    }

    /// The `limit` argument, if given. Zero, negative, fractional and
    /// non-numeric sizes are as unusable as one above the maximum: the
    /// page-size refusal.
    fn limit(&mut self) -> Result<Option<u16>, CallError> {
        match self.0.remove("limit") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match value.as_u64().map(u16::try_from) {
                Some(Ok(limit @ 1..=MCP_MAX_PAGE_SIZE)) => Ok(Some(limit)),
                _ => Err(BackendError::InvalidRequest(RequestProblem::PageSize).into()),
            },
        }
    }

    /// Everything not taken is the typed request.
    fn rest<T: DeserializeOwned>(&mut self) -> Result<T, CallError> {
        let rest = std::mem::take(&mut self.0);
        serde_json::from_value(Value::Object(rest))
            .map_err(|_| CallError::Protocol(INVALID_ARGUMENT))
    }

    /// Nothing may be left over.
    fn finish(&mut self) -> Result<(), CallError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(CallError::Protocol(UNKNOWN_ARGUMENT))
        }
    }
}

fn reply<V: Serialize>(result: Result<V, BackendError>) -> Outcome {
    let value = result?;
    serde_json::to_value(value).map_err(|_| CallError::Serialization)
}

fn show<Id: DeserializeOwned, V: Serialize>(
    mut args: Args,
    read: impl FnOnce(Id) -> Result<V, BackendError>,
) -> Outcome {
    let id = args.id()?;
    args.finish()?;
    reply(read(id))
}

fn list<Q: DeserializeOwned, Row: Serialize>(
    mut args: Args,
    read: impl FnOnce(&Q, &PageRequest) -> Result<Page<Row>, BackendError>,
) -> Outcome {
    let page = args.page()?;
    let query = args.rest()?;
    reply(read(&query, &page))
}

fn request<R: DeserializeOwned, V: Serialize>(
    mut args: Args,
    read: impl FnOnce(&R) -> Result<V, BackendError>,
) -> Outcome {
    let request = args.rest()?;
    reply(read(&request))
}

/// A request that is one enum, sent as the `request` argument.
fn wrapped<R: DeserializeOwned, V: Serialize>(
    mut args: Args,
    read: impl FnOnce(&R) -> Result<V, BackendError>,
) -> Outcome {
    let request = args.take("request")?;
    args.finish()?;
    reply(read(&request))
}

fn create<R: DeserializeOwned, V: Serialize>(
    mut args: Args,
    write: impl FnOnce(&R, Option<&IdempotencyKey>) -> Result<V, BackendError>,
) -> Outcome {
    let key = args.key()?;
    let request = args.rest()?;
    reply(write(&request, Some(&key)))
}

fn change<Id: DeserializeOwned, P: DeserializeOwned, V: Serialize>(
    mut args: Args,
    write: impl FnOnce(Id, i64, &P) -> Result<V, BackendError>,
) -> Outcome {
    let id = args.id()?;
    let revision = args.revision()?;
    let patch = args.rest()?;
    reply(write(id, revision, &patch))
}

fn step<Id: DeserializeOwned, V: Serialize>(
    mut args: Args,
    write: impl FnOnce(Id, i64) -> Result<V, BackendError>,
) -> Outcome {
    let id = args.id()?;
    let revision = args.revision()?;
    args.finish()?;
    reply(write(id, revision))
}

fn revise_with<Id: DeserializeOwned, T: DeserializeOwned, V: Serialize>(
    mut args: Args,
    name: &str,
    write: impl FnOnce(Id, i64, T) -> Result<V, BackendError>,
) -> Outcome {
    let id = args.id()?;
    let revision = args.revision()?;
    let value = args.take(name)?;
    args.finish()?;
    reply(write(id, revision, value))
}

fn keyed_show<Id: DeserializeOwned, V: Serialize>(
    mut args: Args,
    write: impl FnOnce(Id, Option<&IdempotencyKey>) -> Result<V, BackendError>,
) -> Outcome {
    let id = args.id()?;
    let key = args.key()?;
    args.finish()?;
    reply(write(id, Some(&key)))
}

/// A proposal from its `kind`, `payload` and `note`. The kind and payload are
/// read as the closed set of allowlisted actions, never as an operation code.
fn proposal_request(args: &mut Args, key: IdempotencyKey) -> Result<CreateProposal, CallError> {
    let kind: Value = args.take("kind")?;
    let payload: Value = args.take("payload")?;
    let action: ProposedAction =
        serde_json::from_value(json!({ "kind": kind, "payload": payload }))
            .map_err(|_| CallError::Protocol(INVALID_ARGUMENT))?;
    Ok(CreateProposal {
        action,
        note: args.optional("note")?,
        idempotency_key: key,
    })
}

/// Runs one tool call: the tool must be offered now, its arguments must fit its
/// schema, and the backend still decides on its own whether the caller may.
///
/// A tool the current mode does not offer is refused by name with
/// `ACCESS_DENIED` before its arguments are looked at, whatever the backend
/// would later do with it.
pub fn call(backend: &LocalBackend, op: OperationId, arguments: JsonObject) -> Outcome {
    if !backend.offered(ExternalInterface::Mcp)?.contains(&op) {
        return Err(BackendError::AccessDenied.into());
    }
    check_arguments(op, &arguments)?;
    dispatch(backend, op, arguments)
}

fn dispatch(backend: &LocalBackend, op: OperationId, arguments: JsonObject) -> Outcome {
    let mut args = Args::new(arguments);
    match op {
        // Session.
        OperationId::SessionCheck => {
            backend.check_read_access()?;
            Ok(json!({ "access": "granted" }))
        }

        // Clients, contacts and history.
        OperationId::ClientList => list(args, |q, p| backend.list_clients(q, p)),
        OperationId::ClientGet => show(args, |id| backend.client(id)),
        OperationId::ContactList => list(args, |q, p| backend.list_contacts(q, p)),
        OperationId::ContactGet => show(args, |id| backend.contact(id)),
        OperationId::HistoryList => list(args, |q, p| backend.list_history(q, p)),
        OperationId::ClientCreate => create(args, |r, key| backend.create_client(r, key)),
        OperationId::ClientUpdate => change(args, |id, rev, p| backend.update_client(id, rev, p)),
        OperationId::ClientConvertProspect => {
            step(args, |id, rev| backend.convert_prospect(id, rev))
        }
        OperationId::ContactCreate => create(args, |r, key| backend.create_contact(r, key)),
        OperationId::ContactUpdate => change(args, |id, rev, p| backend.update_contact(id, rev, p)),
        OperationId::HistoryCreate => create(args, |r, key| backend.create_history_entry(r, key)),
        OperationId::HistoryUpdate => {
            change(args, |id, rev, p| backend.update_history_entry(id, rev, p))
        }

        // Catalogue and prices.
        OperationId::ServiceGroupList => list(args, |q, p| backend.list_service_groups(q, p)),
        OperationId::ServiceList => list(args, |q, p| backend.list_services(q, p)),
        OperationId::ServiceGet => show(args, |id| backend.service(id)),
        OperationId::UnitList => list(args, |q, p| backend.list_units(q, p)),
        OperationId::RatioList => list(args, |q, p| backend.list_ratios(q, p)),
        OperationId::PriceList => list(args, |q, p| backend.list_prices(q, p)),
        OperationId::PriceGet => show(args, |id| backend.price(id)),
        OperationId::PriceResolve => request(args, |r| backend.resolve_price(r)),
        OperationId::PricePreviewItem => request(args, |r| backend.preview_item(r)),

        // Projects, jobs and quotes.
        OperationId::WorkflowGet => {
            args.finish()?;
            reply(backend.workflow())
        }
        OperationId::SpecialStatusList => list(args, |q, p| backend.list_special_statuses(q, p)),
        OperationId::ProjectList => list(args, |q, p| backend.list_projects(q, p)),
        OperationId::ProjectGet => show(args, |id| backend.project(id)),
        OperationId::JobList => list(args, |q, p| backend.list_jobs(q, p)),
        OperationId::JobGet => show(args, |id| backend.job(id)),
        OperationId::QuoteList => list(args, |q, p| backend.list_quotes(q, p)),
        OperationId::QuoteGet => show(args, |id| backend.quote(id)),
        OperationId::ProjectCreate => create(args, |r, key| backend.create_project(r, key)),
        OperationId::ProjectUpdate => change(args, |id, rev, p| backend.update_project(id, rev, p)),
        OperationId::ProjectComplete => revise_with(args, "completed_at", |id, rev, at| {
            backend.complete_project(id, rev, at)
        }),
        OperationId::ProjectReopen => step(args, |id, rev| backend.reopen_project(id, rev)),
        OperationId::JobCreate => create(args, |r, key| backend.create_job(r, key)),
        OperationId::JobUpdate => change(args, |id, rev, p| backend.update_job(id, rev, p)),
        OperationId::JobComplete => revise_with(args, "completed_at", |id, rev, at| {
            backend.complete_job(id, rev, at)
        }),
        OperationId::JobReopen => step(args, |id, rev| backend.reopen_job(id, rev)),
        OperationId::JobReassign => revise_with(args, "membership", |id, rev, to| {
            backend.reassign_job(id, rev, to)
        }),
        OperationId::QuoteCreate => create(args, |r, key| backend.create_quote(r, key)),
        OperationId::QuoteUpdate => change(args, |id, rev, p| backend.update_quote(id, rev, p)),
        OperationId::QuoteClone => keyed_show(args, |id, key| backend.clone_quote(id, key)),
        OperationId::QuoteConvert => {
            let id = args.id()?;
            let revision = args.revision()?;
            let target = args.take("target")?;
            let key = args.key()?;
            args.finish()?;
            reply(backend.convert_quote(id, revision, target, Some(&key)))
        }

        // Finance reads and drafts.
        OperationId::FinanceToday => {
            args.finish()?;
            reply(backend.finance_today())
        }
        OperationId::InvoiceList => list(args, |q, p| backend.list_invoices(q, p)),
        OperationId::InvoiceGet => show(args, |id| backend.invoice(id)),
        OperationId::InvoiceBillableJobs => list(args, |q, p| backend.billable_jobs(q, p)),
        OperationId::InvoiceCalculate => wrapped(args, |r| backend.calculate_invoice(r)),
        OperationId::CreditNoteList => list(args, |q, p| backend.list_credit_notes(q, p)),
        OperationId::CreditNoteGet => show(args, |id| backend.credit_note(id)),
        OperationId::PaymentList => list(args, |q, p| backend.list_payments(q, p)),
        OperationId::PaymentGet => show(args, |id| backend.payment(id)),
        OperationId::RefundList => list(args, |q, p| backend.list_refunds(q, p)),
        OperationId::RefundGet => show(args, |id| backend.refund(id)),
        OperationId::SettlementGet => show(args, |id| backend.settlement(id)),
        OperationId::SettlementSimulate => wrapped(args, |r| backend.simulate_settlement(r)),
        OperationId::AccountGet => request(args, |q| backend.client_account(q)),
        OperationId::AccountActivity => list(args, |q, p| backend.account_activity(q, p)),
        OperationId::FinanceSummary => request(args, |q| backend.financial_summary(q)),
        OperationId::FinanceRealizedFx => list(args, |q, p| backend.realized_fx(q, p)),
        OperationId::FinanceValuation => request(args, |q| backend.valuation(q)),
        OperationId::FxRateList => list(args, |q, p| backend.list_rates(q, p)),
        OperationId::FxRateSuggest => request(args, |q| backend.suggest_rate(q)),
        OperationId::BatchInvoicePreview => request(args, |r| backend.preview_invoice_batch(r)),
        OperationId::BatchPaymentPreview => request(args, |r| backend.preview_payment_batch(r)),
        OperationId::BatchGet => show(args, |id| backend.batch(id)),
        OperationId::InvoiceCreateDraft => {
            create(args, |r, key| backend.create_invoice_draft(r, key))
        }
        OperationId::InvoiceUpdateDraft => {
            change(args, |id, rev, p| backend.update_invoice_draft(id, rev, p))
        }
        OperationId::CreditNoteCreateDraft => {
            create(args, |r, key| backend.create_credit_note_draft(r, key))
        }
        OperationId::CreditNoteUpdateDraft => change(args, |id, rev, p| {
            backend.update_credit_note_draft(id, rev, p)
        }),

        // Proposals: prepared here, reviewed and executed only in the app.
        OperationId::ProposalSimulate => {
            let request = proposal_request(&mut args, IdempotencyKey(SIMULATION_KEY.to_owned()))?;
            args.finish()?;
            reply(backend.simulate_proposal(&request))
        }
        OperationId::ProposalList => {
            let query = ProposalQuery {
                state: args.optional("state")?,
                source: args.optional("source")?,
                page: args.page()?,
            };
            args.finish()?;
            reply(backend.list_proposals(&query))
        }
        OperationId::ProposalGet => show(args, |id| backend.get_proposal(id)),
        OperationId::ProposalCreate => {
            let key = args.key()?;
            let request = proposal_request(&mut args, key)?;
            args.finish()?;
            reply(backend.create_proposal(&request))
        }

        // Search, dashboard, calendar and reminders. A reminder is saved by its
        // id and revision together, so a repeated change is refused, not doubled.
        OperationId::SearchRecords => {
            // The hit limit is bounded like a page size, before the query is read.
            let limit = args.limit()?.unwrap_or(MCP_DEFAULT_PAGE_SIZE);
            request(args, |q: &SearchQuery| {
                backend.search(&SearchQuery {
                    limit: Some(limit),
                    ..q.clone()
                })
            })
        }
        OperationId::DashboardGet => {
            args.finish()?;
            reply(backend.dashboard())
        }
        OperationId::CalendarRange => request(args, |q| backend.calendar(q)),
        OperationId::ReminderList => list(args, |q, p| backend.list_reminders(q, p)),
        OperationId::ReminderSave => request(args, |r| backend.save_reminder(r)),
        OperationId::ReminderDismiss => step(args, |id, rev| backend.dismiss_reminder(id, rev)),

        // The timer and its entries. Each step names the session and its revision.
        OperationId::TimerGet => {
            args.finish()?;
            reply(backend.active_timer())
        }
        OperationId::TimerStart => {
            let job: JobId = args.take("job")?;
            args.finish()?;
            reply(backend.start_timer(job))
        }
        OperationId::TimerPause => step(args, |id, rev| backend.pause_timer(id, rev)),
        OperationId::TimerResume => step(args, |id, rev| backend.resume_timer(id, rev)),
        OperationId::TimerStop => step(args, |id, rev| backend.stop_timer(id, rev)),
        OperationId::TimeEntryList => list(args, |q, p| backend.list_time_entries(q, p)),

        // Knowledgebase articles: by identity, never by path; the backend keeps
        // them inside the Business root.
        OperationId::KbList => {
            let page = args.page()?;
            let parent: Option<ArticleId> = args.optional("parent")?;
            args.finish()?;
            reply(backend.list_articles(parent, &page))
        }
        OperationId::KbGet => show(args, |id| backend.get_article(id)),
        OperationId::KbSave => request(args, |r| backend.save_article(r)),

        // Not offered to MCP in any mode: an unknown tool.
        OperationId::DemoRead
        | OperationId::DemoIncrement
        | OperationId::ClientArchive
        | OperationId::ClientUnarchive
        | OperationId::ContactArchive
        | OperationId::ContactUnarchive
        | OperationId::ServiceGroupCreate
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
        | OperationId::PriceCreate
        | OperationId::PriceUpdate
        | OperationId::PriceArchive
        | OperationId::PriceUnarchive
        | OperationId::PriceCopyToClient
        | OperationId::WorkflowSet
        | OperationId::SpecialStatusDefine
        | OperationId::SpecialStatusUpdate
        | OperationId::SpecialStatusArchive
        | OperationId::ProjectCancel
        | OperationId::JobCancel
        | OperationId::QuoteDecide
        | OperationId::DocumentList
        | OperationId::DocumentGet
        | OperationId::DocumentPreview
        | OperationId::DocumentVerify
        | OperationId::IssuerGet
        | OperationId::TemplateList
        | OperationId::TemplateGet
        | OperationId::TemplateResolve
        | OperationId::TemplateVariables
        | OperationId::DocumentExportPdf
        | OperationId::DocumentExportBundle
        | OperationId::DocumentRegenerate
        | OperationId::DocumentGenerate
        | OperationId::DocumentCaptureFacts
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
        | OperationId::DocumentSaveAs
        | OperationId::TemplateExport
        | OperationId::TemplateDerive
        | OperationId::TemplateCustomize
        | OperationId::TemplateDraftFilePut
        | OperationId::TemplateCheckout
        | OperationId::TemplateReload
        | OperationId::TemplatePromote
        | OperationId::TemplateDiscardDraft
        | OperationId::TemplateImport
        | OperationId::LegacyCatalogue
        | OperationId::LegacyMap
        | OperationId::TemplateSetDefault
        | OperationId::IssuerSave
        | OperationId::ValidatorSet
        | OperationId::BusinessRootSet
        | OperationId::FolderTemplateSave
        | OperationId::FoldersEnsure
        | OperationId::FolderAdopt
        | OperationId::FilesAssociate
        | OperationId::FilesRescan
        | OperationId::FilesReconcile
        | OperationId::FileRemoveReference
        | OperationId::FileSetBackupInclusion
        | OperationId::FileRestoreWorkingCopy
        | OperationId::FileDelete
        | OperationId::RelocationCleanup
        | OperationId::RelocationRun
        | OperationId::FoldersBulkRename
        | OperationId::FilesRecover
        | OperationId::FilesSweepOrphans
        | OperationId::NumberingList
        | OperationId::FinanceExport
        | OperationId::InvoiceDiscardDraft
        | OperationId::InvoiceCorrect
        | OperationId::CreditNoteDiscardDraft
        | OperationId::BatchInvoiceCommit
        | OperationId::InvoiceIssue
        | OperationId::InvoiceVoid
        | OperationId::CreditNoteVoid
        | OperationId::CreditNoteIssue
        | OperationId::PaymentRecord
        | OperationId::RefundRecord
        | OperationId::PaymentAllocate
        | OperationId::RefundAllocate
        | OperationId::PaymentReverse
        | OperationId::RefundReverse
        | OperationId::AdjustmentRecord
        | OperationId::SettlementReverse
        | OperationId::FxRateAdd
        | OperationId::FxRateSupersede
        | OperationId::BatchPaymentCommit
        | OperationId::NumberingDefine
        | OperationId::NumberingUpdate
        | OperationId::NumberingArchive
        | OperationId::NumberingSetNext
        | OperationId::SettingsSetBaseCurrency
        | OperationId::SettingsGetBaseCurrency
        | OperationId::FinanceSaveExport
        | OperationId::ProposalApprove
        | OperationId::ProposalReject
        | OperationId::ProposalExecute
        | OperationId::ViewList
        | OperationId::ViewSave
        | OperationId::ViewRename
        | OperationId::ViewDelete
        | OperationId::SearchRebuild
        | OperationId::TimerRecover
        | OperationId::TimeEntryCorrect
        | OperationId::TimeEntryApply
        | OperationId::KbDelete
        | OperationId::KbResolveConflict
        | OperationId::KbAttach
        | OperationId::ExportRecords
        | OperationId::ImportDryRun
        | OperationId::ImportRun
        | OperationId::ImportGet
        | OperationId::MigrationInventory
        | OperationId::MigrationDryRun
        | OperationId::MigrationReport
        | OperationId::MigrationStage
        | OperationId::MigrationSignoff
        | OperationId::MigrationAbandon => Err(CallError::Protocol(UNKNOWN_TOOL)),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use wl_backend_api::{AccessMode, CapabilityClass, Exposure, OperationId};

    use super::*;

    fn offered(mode: AccessMode) -> Vec<OperationId> {
        OperationId::ALL
            .iter()
            .copied()
            .filter(|op| op.spec().mcp.permits(mode))
            .collect()
    }

    fn names(tools: &[rmcp::model::Tool]) -> BTreeSet<String> {
        tools.iter().map(|tool| tool.name.to_string()).collect()
    }

    #[test]
    fn fr_mcp_01_name_mapping_is_injective() {
        let mut seen = BTreeSet::new();
        for op in OperationId::ALL {
            let name = tool_name(*op);
            assert!(!name.contains('.'), "{name}");
            assert_eq!(name, op.code().replace('.', "_"));
            assert!(seen.insert(name.clone()), "{name} names two operations");
        }
        assert_eq!(seen.len(), OperationId::ALL.len());
    }

    #[test]
    fn fr_mcp_01_list_equals_offered() {
        for mode in [
            AccessMode::Disabled,
            AccessMode::ReadOnly,
            AccessMode::ReadWrite,
        ] {
            let offered = offered(mode);
            let expected: BTreeSet<String> = offered.iter().map(|op| tool_name(*op)).collect();
            let advertised = advertised(&offered);
            assert_eq!(
                advertised.len(),
                expected.len(),
                "{mode:?} lists a tool twice"
            );
            assert_eq!(names(&advertised), expected, "{mode:?}");
        }
        assert!(advertised(&offered(AccessMode::Disabled)).is_empty());
    }

    #[test]
    fn fr_mcp_01_demo_tools_are_not_listed() {
        let tools = names(&advertised(&offered(AccessMode::ReadWrite)));
        assert!(!tools.contains("demo_read") && !tools.contains("demo_increment"));
        assert!(!tools.contains("read_demo") && !tools.contains("increment_demo"));
    }

    #[test]
    fn fr_mcp_01_read_only_lists_no_write_and_read_write_lists_proposal_create() {
        let read_only = names(&advertised(&offered(AccessMode::ReadOnly)));
        let read_write = names(&advertised(&offered(AccessMode::ReadWrite)));
        assert!(!read_only.contains("proposal_create"));
        assert!(read_write.contains("proposal_create"));
        assert!(read_only.contains("proposal_simulate"));
        assert!(read_only.is_subset(&read_write));
    }

    #[test]
    fn fr_mcp_01_no_restricted_class_is_resolvable_by_name() {
        for op in OperationId::ALL {
            let restricted = matches!(
                op.spec().capability,
                CapabilityClass::Financial
                    | CapabilityClass::Destructive
                    | CapabilityClass::Maintenance
                    | CapabilityClass::Admin
                    | CapabilityClass::Export
            );
            let resolved = operation_for(&tool_name(*op));
            if restricted || op.spec().mcp == Exposure::Hidden {
                assert_eq!(resolved, None, "{}", op.code());
            } else {
                assert_eq!(resolved, Some(*op), "{}", op.code());
            }
        }
    }

    #[test]
    fn fr_mcp_01_names_that_are_not_tool_names_do_not_resolve() {
        for name in [
            "",
            "run_sql",
            "client.list",
            "CLIENT_LIST",
            "client_list ",
            "invoice_issue",
        ] {
            assert_eq!(operation_for(name), None, "{name:?}");
        }
    }
}
