//! What the batch module holds. Views return intents; the model turns them
//! into tagged requests and applies only the latest replies.

use wl_backend_api::{
    AllocationInput, BackendError, BatchId, BatchItemPlan, BatchKind, BatchReport, ClientId,
    DocumentTarget, FieldError, FieldId, FieldReason, FinancialPreview, InvoiceBatchRequest,
    InvoiceId, JobId, Language, NewCashMovementDraft, PaymentBatchItem, PaymentBatchPreview,
    PaymentBatchRequest, PaymentId, Plan, ProjectId,
};

use super::tables::Tables;
use super::worker::{Found, InvoiceLines, Pick, Reply, Request};
use crate::features::Context;
use crate::forms::cash::{AllocationEntries, AllocationRow, Entries};
use crate::forms::flow::{Answer, Dated, Flow, Typed, outdated, refused, resolve};
use crate::forms::input::Input;
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::widgets::amount::amount;
use crate::widgets::paged::Remote;
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

const CHOICES: &str = "batch_choices";
const TODAY: &str = "batch_today";
const PREVIEW: &str = "batch_preview";
const COMMIT: &str = "batch_commit";
const REPORT: &str = "batch_report";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Invoicing,
    Payments,
}

/// The stages of the wizard (C54).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Selection,
    Preview,
    Commit,
    Report,
}

/// What batch invoicing bills: the union of the three lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub clients: Vec<(ClientId, String)>,
    pub projects: Vec<(ProjectId, String)>,
    pub jobs: Vec<(JobId, String)>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.clients.is_empty() && self.projects.is_empty() && self.jobs.is_empty()
    }

    fn request(&self) -> InvoiceBatchRequest {
        InvoiceBatchRequest {
            selection: wl_backend_api::BatchSelection {
                clients: self.clients.iter().map(|(id, _)| *id).collect(),
                projects: self.projects.iter().map(|(id, _)| *id).collect(),
                jobs: self.jobs.iter().map(|(id, _)| *id).collect(),
            },
            components: Vec::new(),
        }
    }
}

/// The payment an item allocates instead of recording a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Existing {
    pub id: PaymentId,
    pub name: String,
    pub currency: String,
    pub unallocated: wl_backend_api::Amount,
}

/// One payment and the invoice it settles. Every amount is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub client: ClientId,
    pub client_name: String,
    pub existing: Option<Existing>,
    /// Of a new receipt.
    pub received: String,
    pub currency: String,
    pub rate: String,
    pub allocation: AllocationRow,
}

impl Item {
    /// The currency the money is in.
    pub fn cash_currency(&self) -> &str {
        match &self.existing {
            Some(payment) => &payment.currency,
            None => &self.currency,
        }
    }

    /// A new receipt whose amount was not typed is left out of the batch.
    fn request(&self, on: &str, language: Language) -> Result<PaymentBatchItem, Vec<FieldError>> {
        let allocations = || vec![self.allocation.clone()];
        if let Some(payment) = &self.existing {
            let entries = AllocationEntries {
                rows: allocations(),
                net_only: false,
            };
            let allocations: Vec<AllocationInput> = entries.inputs(&payment.currency, language)?;
            return Ok(PaymentBatchItem::Existing {
                payment: payment.id,
                allocations,
            });
        }
        let draft = if self.received.trim().is_empty() {
            let mut input = Input::new(language);
            let date = input.date(FieldId::CashDate, on);
            input.finish(())?;
            let date =
                date.ok_or_else(|| vec![refused(FieldId::CashDate, FieldReason::Required)])?;
            NewCashMovementDraft {
                client: self.client,
                currency: self.currency.trim().to_uppercase(),
                date,
                amounts: None,
                rate: None,
                fee: None,
                method: None,
                reference: None,
                allocations: Vec::new(),
            }
        } else {
            let movement = Entries {
                client: Some(self.client),
                on: on.to_owned(),
                currency: self.currency.clone(),
                amount: self.received.clone(),
                rate: self.rate.clone(),
                allocations: allocations(),
                ..Entries::default()
            }
            .movement(language)?;
            NewCashMovementDraft {
                client: movement.client,
                currency: movement.currency,
                date: movement.date,
                amounts: Some(movement.amounts),
                rate: movement.rate,
                fee: movement.fee,
                method: movement.method,
                reference: movement.reference,
                allocations: movement.allocations,
            }
        };
        Ok(PaymentBatchItem::New {
            movement: Box::new(draft),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Receipts {
    /// The received date of the new receipts.
    pub on: String,
    pub items: Vec<Item>,
}

impl Dated for Receipts {
    fn on_mut(&mut self) -> &mut String {
        &mut self.on
    }
}

impl Receipts {
    fn request(&self, language: Language) -> Result<PaymentBatchRequest, Vec<FieldError>> {
        let mut items = Vec::new();
        let mut errors = Vec::new();
        for item in &self.items {
            match item.request(&self.on, language) {
                Ok(item) => items.push(item),
                Err(found) => errors.extend(found),
            }
        }
        if errors.is_empty() {
            Ok(PaymentBatchRequest { items })
        } else {
            Err(errors)
        }
    }
}

/// A plan and the preview it carries, or neither for a report.
type Planned<P> = Result<(Option<Box<Plan>>, Option<Box<P>>), Failure>;

/// One wizard: its entries, their preview and plan, and the commit sent.
pub struct Wizard<E, P> {
    pub flow: Flow<E>,
    preview: Remote<Box<P>>,
    /// The entries the preview was asked for.
    previewed: E,
    /// The preview the plan carries.
    planned: Option<Box<P>>,
    /// The commit sent and not yet answered by a report, with the names of
    /// its items. It is sent again as it is: same key, same token.
    sent: Option<(Request, Vec<String>)>,
}

impl<E: Typed, P> Default for Wizard<E, P> {
    fn default() -> Self {
        Self {
            flow: Flow::default(),
            preview: Remote::default(),
            previewed: E::default(),
            planned: None,
            sent: None,
        }
    }
}

impl<E: Typed, P> Wizard<E, P> {
    /// The preview of the entries as they are now; the plan's once there is one.
    pub fn lines(&self) -> Option<&P> {
        let planned = self.planned.as_ref().filter(|_| self.flow.plan().is_some());
        let previewed = self.preview.value();
        let previewed = previewed.filter(|_| self.previewed == self.flow.entries);
        planned.or(previewed).map(Box::as_ref)
    }

    pub fn preview_failure(&self) -> Option<Failure> {
        self.preview.failure()
    }

    pub fn is_previewing(&self) -> bool {
        self.preview.is_loading()
    }

    /// A commit whose outcome is unknown: only the same one can follow.
    pub fn is_unfinished(&self) -> bool {
        self.sent.is_some() && !self.flow.is_pending()
    }

    pub fn is_locked(&self) -> bool {
        self.sent.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        self.flow.is_dirty() || self.sent.is_some()
    }

    pub fn stage(&self) -> Stage {
        if self.sent.is_some() || self.flow.plan().is_some() {
            Stage::Commit
        } else if self.lines().is_some() {
            Stage::Preview
        } else {
            Stage::Selection
        }
    }

    fn drop_reads(&mut self) {
        self.flow.invalidate();
        self.preview.invalidate();
        self.planned = None;
    }

    /// The reply to a commit, dry or confirmed. A refusal that stored nothing
    /// frees the entries; any other keeps the commit to be sent again.
    fn committed(&mut self, tag: RequestTag, result: Planned<P>) -> bool {
        let refused = matches!(
            result,
            Err(Failure::Backend(
                BackendError::PlanStale
                    | BackendError::Conflict
                    | BackendError::Validation(_)
                    | BackendError::Rule(_)
                    | BackendError::InvalidRequest(_)
            ))
        );
        let (plan, lines) = match result {
            Ok((plan, lines)) => (Ok(plan), lines),
            Err(failure) => (Err(failure), None),
        };
        let was_pending = self.flow.is_pending();
        match self.flow.answer(tag, plan) {
            Some(Answer::Planned(_)) => self.planned = lines,
            Some(Answer::Saved) => {
                *self = Self::default();
                return true;
            }
            None => {
                // Only the reply to this wizard's own request frees it.
                let own = was_pending && !self.flow.is_pending();
                if own && refused {
                    self.sent = None;
                }
            }
        }
        outdated(&mut self.flow);
        false
    }

    fn resolve(&mut self, reload: bool) {
        resolve(&mut self.flow, reload);
        self.preview.invalidate();
        self.planned = None;
    }
}

/// A batch committed in this session, to open its report again.
pub struct Run {
    pub id: BatchId,
    pub code: String,
    names: Vec<String>,
}

/// An open picker and what it has offered.
pub struct Picking {
    pub pick: Pick,
    client: Option<ClientId>,
    pub picker: Picker<usize>,
    offered: Vec<Found>,
    /// The payment the invoice chosen next is paid from.
    payment: Option<Found>,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Tab(Tab),
    /// Opens a picker.
    Add(Pick),
    Picker(PickerEvent<usize>),
    RemoveClient(usize),
    RemoveProject(usize),
    RemoveJob(usize),
    RemoveItem(usize),
    Preview,
    /// Asks for the plan of the commit.
    Review,
    Commit,
    /// Sends the unanswered commit again.
    Retry,
    /// Drops the unanswered commit and the entries.
    StartOver,
    Keep,
    Reload,
    /// Reads the report of a batch again.
    Open(BatchId),
    CloseReport,
}

#[derive(Default)]
pub struct Model {
    pub tab: Tab,
    pub invoicing: Wizard<Selection, InvoiceLines>,
    pub payments: Wizard<Receipts, PaymentBatchPreview>,
    pub picking: Option<Picking>,
    pub runs: Vec<Run>,
    pub tables: Tables,
    /// The report last asked for again, to retry it.
    pub asked: Option<BatchId>,
    /// The report of the last commit.
    committed: Option<Box<BatchReport>>,
    /// A report read again.
    reopened: Remote<Box<BatchReport>>,
    language: Option<Language>,
}

fn any_planned(preview: &PaymentBatchPreview) -> bool {
    let mut plans = preview.items.iter().map(|(_, plan)| plan);
    plans.any(|plan| matches!(plan, BatchItemPlan::Planned(_)))
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    pub fn report(&self) -> Option<&BatchReport> {
        let reopened = self.reopened.value();
        self.committed.as_ref().or(reopened).map(Box::as_ref)
    }

    pub fn report_loading(&self) -> bool {
        self.reopened.is_loading()
    }

    pub fn report_failure(&self) -> Option<Failure> {
        self.reopened.failure()
    }

    /// The name of the item at this position of a report, counted from one.
    pub fn item_name(&self, report: &BatchReport, position: u32) -> Option<&str> {
        let run = self.runs.iter().find(|run| run.id == report.id)?;
        let index = usize::try_from(position).ok()?.checked_sub(1)?;
        run.names.get(index).map(String::as_str)
    }

    /// Whether the preview shown has anything to commit.
    pub fn has_included(&self) -> bool {
        match self.tab {
            Tab::Invoicing => self.invoicing.lines().is_some_and(|l| !l.groups.is_empty()),
            Tab::Payments => self.payments.lines().is_some_and(any_planned),
        }
    }

    pub fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        let today = &mut self.payments.flow.today;
        if self.tab == Tab::Payments && today.needs_load() {
            let tag = today.begin(cx.tags, TODAY);
            cx.send(Command::Batch(tag, Request::Today));
        }
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            CHOICES => self.offer(tag, result),
            TODAY => {
                let today = result.and_then(|reply| match reply {
                    Reply::Today(today) => Ok(today),
                    _ => Err(Failure::BackendUnavailable),
                });
                let language = self.language();
                self.payments.flow.date_today(tag, today, language);
            }
            PREVIEW => match result {
                Ok(Reply::Invoices(lines)) => {
                    self.invoicing.preview.accept(tag, Ok(lines));
                }
                Ok(Reply::Payments(preview)) => {
                    self.payments.preview.accept(tag, Ok(preview));
                }
                Ok(_) => {}
                Err(failure) => {
                    self.invoicing.preview.accept(tag, Err(failure));
                    self.payments.preview.accept(tag, Err(failure));
                }
            },
            COMMIT => self.committed_reply(tag, result),
            REPORT => {
                let report = result.and_then(|reply| match reply {
                    Reply::Report(report) => Ok(report),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.reopened.accept(tag, report);
            }
            _ => {}
        }
    }

    /// Tags are unique, so at most one of the wizards takes the reply.
    fn committed_reply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match result {
            Ok(Reply::Planned(plan, named)) => {
                let payments = match plan.financial.as_deref() {
                    Some(FinancialPreview::PaymentBatch(preview)) => {
                        Some(Box::new(preview.clone()))
                    }
                    _ => None,
                };
                if payments.is_some() {
                    self.payments.committed(tag, Ok((Some(plan), payments)));
                } else {
                    self.invoicing.committed(tag, Ok((Some(plan), named)));
                }
            }
            Ok(Reply::Done(report)) => {
                // By kind: another tab may have been chosen since.
                let names = match report.kind {
                    BatchKind::InvoiceDrafts => self.invoicing.sent.as_ref(),
                    BatchKind::Payments => self.payments.sent.as_ref(),
                };
                let names = names.map(|(_, names)| names.clone()).unwrap_or_default();
                let done = self.invoicing.committed(tag, Ok((None, None)))
                    || self.payments.committed(tag, Ok((None, None)));
                if done {
                    self.runs.push(Run {
                        id: report.id,
                        code: report.code.clone(),
                        names,
                    });
                    self.committed = Some(report);
                }
            }
            Ok(_) => {}
            Err(failure) => {
                self.invoicing.committed(tag, Err(failure));
                self.payments.committed(tag, Err(failure));
            }
        }
    }

    fn offer(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let language = self.language();
        let Some(picking) = &mut self.picking else {
            return;
        };
        let offered = &mut picking.offered;
        let page = result.and_then(|reply| match reply {
            Reply::Choices(page) => Ok(wl_backend_api::Page {
                rows: page
                    .rows
                    .into_iter()
                    .map(|found| {
                        let left = found.amount.as_ref();
                        let detail = match left {
                            Some(left) => {
                                format!("{} · {}", found.detail, amount(left, language))
                            }
                            None => found.detail.clone(),
                        };
                        let choice = Choice {
                            id: offered.len(),
                            name: found.name.clone(),
                            detail,
                        };
                        offered.push(found);
                        choice
                    })
                    .collect(),
                next: page.next,
                total: None,
            }),
            _ => Err(Failure::BackendUnavailable),
        });
        picking.picker.choices.accept(tag, page);
    }

    fn open_picker(
        &mut self,
        pick: Pick,
        client: Option<ClientId>,
        payment: Option<Found>,
        cx: &mut Context,
    ) {
        let mut picker = Picker::default();
        picker.open();
        self.picking = Some(Picking {
            pick,
            client,
            picker,
            offered: Vec::new(),
            payment,
        });
        self.pick(PickerEvent::Search, cx);
    }

    fn pick(&mut self, event: PickerEvent<usize>, cx: &mut Context) {
        let Some(picking) = &mut self.picking else {
            return;
        };
        let request = |picking: &Picking, cursor| Request::Choices {
            pick: picking.pick,
            client: picking.client,
            search: picking.picker.search.clone(),
            cursor,
        };
        match event {
            PickerEvent::Search => {
                let filtered = !picking.picker.search.is_empty();
                let tag = picking.picker.choices.refresh(cx.tags, CHOICES, filtered);
                cx.send(Command::Batch(tag, request(picking, None)));
            }
            PickerEvent::More => {
                if let Some((tag, cursor)) = picking.picker.choices.more(cx.tags, CHOICES) {
                    cx.send(Command::Batch(tag, request(picking, Some(cursor))));
                }
            }
            PickerEvent::Create => {}
            PickerEvent::Chosen(index) => self.chosen(index, cx),
        }
    }

    fn chosen(&mut self, index: usize, cx: &mut Context) {
        let Some(mut picking) = self.picking.take() else {
            return;
        };
        if index >= picking.offered.len() {
            return;
        }
        let found = picking.offered.swap_remove(index);
        let selection = &mut self.invoicing.flow.entries;
        match picking.pick {
            Pick::Clients => add(&mut selection.clients, ClientId(found.id), found.name),
            Pick::Projects => add(&mut selection.projects, ProjectId(found.id), found.name),
            Pick::Jobs => add(&mut selection.jobs, JobId(found.id), found.name),
            Pick::Payments => {
                let client = found.client.as_ref().map(|(id, _)| *id);
                self.open_picker(Pick::Invoices, client, Some(found), cx);
            }
            Pick::Invoices => {
                let Some((client, client_name)) = found.client else {
                    return;
                };
                let existing = picking.payment.and_then(|payment| {
                    Some(Existing {
                        id: PaymentId(payment.id),
                        name: payment.name,
                        currency: payment.currency,
                        unallocated: payment.amount?,
                    })
                });
                let document = DocumentTarget::Invoice(InvoiceId(found.id));
                self.payments.flow.entries.items.push(Item {
                    client,
                    client_name,
                    existing,
                    received: String::new(),
                    currency: found.currency.clone(),
                    rate: String::new(),
                    allocation: AllocationRow::new(document, found.name, found.currency),
                });
            }
        }
    }

    pub fn preview(&mut self, cx: &mut Context) {
        let wizard = &mut self.invoicing;
        if self.tab == Tab::Invoicing {
            if wizard.flow.entries.is_empty() || wizard.is_locked() {
                return;
            }
            wizard.flow.withdraw();
            wizard.previewed = wizard.flow.entries.clone();
            let request = Request::PreviewInvoices(wizard.previewed.request());
            let tag = wizard.preview.begin(cx.tags, PREVIEW);
            cx.send(Command::Batch(tag, request));
            return;
        }
        let wizard = &mut self.payments;
        if wizard.flow.entries.items.is_empty() || wizard.is_locked() {
            return;
        }
        match wizard.flow.entries.request(cx.language) {
            Ok(batch) => {
                wizard.flow.withdraw();
                wizard.flow.errors.clear();
                wizard.previewed = wizard.flow.entries.clone();
                let tag = wizard.preview.begin(cx.tags, PREVIEW);
                cx.send(Command::Batch(tag, Request::PreviewPayments(batch)));
            }
            Err(errors) => wizard.flow.unreadable(errors),
        }
    }

    /// Asks for the plan, or confirms the one shown.
    pub fn send(&mut self, confirm: bool, cx: &mut Context) {
        match self.tab {
            Tab::Invoicing => {
                let wizard = &mut self.invoicing;
                if wizard.flow.entries.is_empty() || wizard.is_locked() {
                    return;
                }
                let Some(execution) = wizard.flow.execution(confirm) else {
                    return;
                };
                let batch = wizard.flow.entries.request();
                let names = wizard.lines().map(invoice_names).unwrap_or_default();
                let request = Request::CommitInvoices(batch, new_key(), execution);
                let tag = cx.tags.next(COMMIT);
                wizard.flow.sent(tag, confirm);
                wizard.sent = confirm.then(|| (request.clone(), names));
                cx.send(Command::Batch(tag, request));
            }
            Tab::Payments => {
                let wizard = &mut self.payments;
                if wizard.flow.entries.items.is_empty() || wizard.is_locked() {
                    return;
                }
                let Some(execution) = wizard.flow.execution(confirm) else {
                    return;
                };
                let batch = match wizard.flow.entries.request(cx.language) {
                    Ok(batch) => batch,
                    Err(errors) => return wizard.flow.unreadable(errors),
                };
                let names = wizard.flow.entries.items.iter();
                let names = names
                    .map(|item| format!("{} · {}", item.client_name, item.allocation.name))
                    .collect();
                let request = Request::CommitPayments(batch, new_key(), execution);
                let tag = cx.tags.next(COMMIT);
                wizard.flow.sent(tag, confirm);
                wizard.sent = confirm.then(|| (request.clone(), names));
                cx.send(Command::Batch(tag, request));
            }
        }
    }

    fn retry(&mut self, cx: &mut Context) {
        let sent = match self.tab {
            Tab::Invoicing => self.invoicing.sent.as_ref(),
            Tab::Payments => self.payments.sent.as_ref(),
        };
        let Some((request, _)) = sent else {
            return;
        };
        let request = request.clone();
        let tag = cx.tags.next(COMMIT);
        match self.tab {
            Tab::Invoicing => self.invoicing.flow.sent(tag, true),
            Tab::Payments => self.payments.flow.sent(tag, true),
        }
        cx.send(Command::Batch(tag, request));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Tab(tab) => self.tab = tab,
            Intent::Add(pick) => self.open_picker(pick, None, None, cx),
            Intent::Picker(event) => self.pick(event, cx),
            Intent::RemoveClient(index) => remove(&mut self.invoicing.flow.entries.clients, index),
            Intent::RemoveProject(index) => {
                remove(&mut self.invoicing.flow.entries.projects, index);
            }
            Intent::RemoveJob(index) => remove(&mut self.invoicing.flow.entries.jobs, index),
            Intent::RemoveItem(index) => remove(&mut self.payments.flow.entries.items, index),
            Intent::Preview => self.preview(cx),
            Intent::Review => self.send(false, cx),
            Intent::Commit => self.send(true, cx),
            Intent::Retry => self.retry(cx),
            Intent::StartOver => self.start_over(),
            Intent::Keep => self.resolve(false),
            Intent::Reload => self.resolve(true),
            Intent::Open(id) => {
                self.asked = Some(id);
                let tag = self.reopened.begin(cx.tags, REPORT);
                cx.send(Command::Batch(tag, Request::Report(id)));
            }
            Intent::CloseReport => {
                self.committed = None;
                self.reopened.invalidate();
            }
        }
    }

    pub fn start_over(&mut self) {
        match self.tab {
            Tab::Invoicing => self.invoicing = Wizard::default(),
            Tab::Payments => self.payments = Wizard::default(),
        }
    }

    fn resolve(&mut self, reload: bool) {
        match self.tab {
            Tab::Invoicing => self.invoicing.resolve(reload),
            Tab::Payments => self.payments.resolve(reload),
        }
    }

    pub fn drop_reads(&mut self) {
        self.invoicing.drop_reads();
        self.payments.drop_reads();
        self.picking = None;
        self.reopened.invalidate();
    }
}

fn invoice_names(lines: &InvoiceLines) -> Vec<String> {
    let groups = lines.groups.iter();
    let drafts = groups.map(|group| format!("{} · {}", group.client, group.currency));
    let excluded = lines.excluded.iter().map(|(_, job, _)| job.clone());
    drafts.chain(excluded).collect()
}

fn add<Id: PartialEq>(list: &mut Vec<(Id, String)>, id: Id, name: String) {
    if !list.iter().any(|(found, _)| *found == id) {
        list.push((id, name));
    }
}

fn remove<T>(list: &mut Vec<T>, index: usize) {
    if index < list.len() {
        list.remove(index);
    }
}
