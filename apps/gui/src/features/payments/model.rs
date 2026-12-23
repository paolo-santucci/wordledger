//! What the payments module has loaded. Views return intents; the model turns
//! them into tagged requests and applies only the latest replies.

use wl_backend_api::{
    Amount, ClientId, ColumnId, DocumentTarget, IdempotencyKey, InvoiceId, Language, LegRole,
    LegacyPaymentId, PaymentId, RecordId, RecordKind, RecordRef, SettlementId,
};

use super::form::{AllocationEntries, AllocationRow, Entries, Flow, ReversalEntries};
use super::worker::{Line, Offered, Record, Reply, Request, Target};
use crate::features::Context;
use crate::features::handoff::PaymentStart;
use crate::forms::flow::{outdated, resolve};
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::widgets::amount::amount;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

const LIST: &str = "payments_list";
const RECORD: &str = "payments_record";
const TODAY: &str = "payments_today";
const COMMIT: &str = "payments_commit";
const PICKER: &str = "payments_picker";
const INVOICES: &str = "payments_invoices";
const REVISION: &str = "payments_revision";

/// The columns of V23 with their default widths; they fit the 750pt of AM-05.
const COLUMNS: [(&str, u16); 7] = [
    ("payment", 80),
    ("client", 144),
    ("date", 96),
    ("gross", 96),
    ("net", 96),
    ("unallocated", 96),
    ("status", 136),
];

/// The identity of a list row: the cash movement, in the schema that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKey {
    Payment(RecordId),
    Legacy(RecordId),
}

impl RowKey {
    pub fn of(record: &RecordRef) -> Self {
        match record.kind {
            RecordKind::LegacyPayment => Self::Legacy(record.id),
            _ => Self::Payment(record.id),
        }
    }

    fn target(self) -> Target {
        match self {
            Self::Payment(id) => Target::Payment(PaymentId(id)),
            Self::Legacy(id) => Target::Legacy(LegacyPaymentId(id)),
        }
    }
}

fn list_grid() -> GridCore<RowKey> {
    let columns = COLUMNS.map(|(name, width)| ColumnDef {
        id: ColumnId::new(name).expect("a valid column id"),
        min_width: 64,
        default_width: width,
    });
    GridCore::new(columns.into(), SelectionMode::Single).expect("a valid column catalogue")
}

/// The choice of an invoice to allocate to.
#[derive(Default)]
pub struct Invoices {
    pub picker: Picker<InvoiceId>,
    /// Every invoice offered so far, for the currency of the chosen one.
    offered: Vec<(InvoiceId, String, String)>,
}

impl Recording {
    fn new(flow: Flow<Entries>) -> Self {
        Self {
            flow,
            picker: Picker::default(),
            client_name: String::new(),
            invoices: Invoices::default(),
            key: new_key(),
        }
    }
}

impl Invoices {
    /// A request for the next invoices, or the row of the chosen one.
    fn handle(
        &mut self,
        event: PickerEvent<InvoiceId>,
        client: ClientId,
        cx: &mut Context,
    ) -> Option<AllocationRow> {
        let search = self.picker.search.clone();
        let asked = match event {
            PickerEvent::Search => {
                let filtered = !search.is_empty();
                let tag = self.picker.choices.refresh(cx.tags, INVOICES, filtered);
                Some((tag, None))
            }
            PickerEvent::More => {
                let more = self.picker.choices.more(cx.tags, INVOICES);
                more.map(|(tag, cursor)| (tag, Some(cursor)))
            }
            PickerEvent::Create => None,
            PickerEvent::Chosen(invoice) => {
                let found = self.offered.iter().find(|(id, ..)| *id == invoice);
                return found.map(|(id, name, currency)| {
                    let document = DocumentTarget::Invoice(*id);
                    AllocationRow::new(document, name.clone(), currency.clone())
                });
            }
        };
        if let Some((tag, cursor)) = asked {
            let request = Request::Invoices {
                client,
                search,
                cursor,
            };
            cx.send(Command::Payments(tag, request));
        }
        None
    }

    fn accept(&mut self, tag: RequestTag, result: Result<Reply, Failure>, language: Language) {
        let offered = &mut self.offered;
        let page = result.and_then(|reply| match reply {
            Reply::Invoices(page) => Ok(wl_backend_api::Page {
                rows: page
                    .rows
                    .into_iter()
                    .map(|found: Offered| {
                        offered.push((found.id, found.name.clone(), found.currency.clone()));
                        let open = found.outstanding.as_ref();
                        Choice {
                            id: found.id,
                            detail: open.map_or_else(
                                || found.currency.clone(),
                                |open| amount(open, language),
                            ),
                            name: found.name,
                        }
                    })
                    .collect(),
                next: page.next,
                total: None,
            }),
            _ => Err(Failure::BackendUnavailable),
        });
        self.picker.choices.accept(tag, page);
    }
}

/// The allocation of the payment shown, at the revision last read.
pub struct Allocating {
    id: PaymentId,
    revision: i64,
    client: ClientId,
    pub currency: String,
    pub code: String,
    pub unallocated: Amount,
    pub flow: Flow<AllocationEntries>,
    pub invoices: Invoices,
    key: IdempotencyKey,
}

/// The reversal of one allocation of the payment shown.
pub struct Undoing {
    settlement: SettlementId,
    invoice: InvoiceId,
    /// The invoice and the amount the allocation settled.
    pub name: String,
    pub amount: Amount,
    /// That of the invoice.
    pub revision: Remote<i64>,
    pub flow: Flow<ReversalEntries>,
}

/// The record form and its review.
pub struct Recording {
    pub flow: Flow<Entries>,
    pub picker: Picker<ClientId>,
    pub client_name: String,
    pub invoices: Invoices,
    /// Kept until the payment is stored, so that a retry cannot record twice.
    key: IdempotencyKey,
}

/// The reversal of the payment shown, at the revision last read.
pub struct Reversing {
    pub id: PaymentId,
    revision: i64,
    pub flow: Flow<ReversalEntries>,
}

/// The record read, with the name of its client.
pub struct Shown {
    pub record: Record,
    pub client: String,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Open(RowKey),
    More,
    Retry,
    Back,
    New,
    Reverse,
    ChooseClient,
    Picker(PickerEvent<ClientId>),
    /// Asks for the plan of a payment or a reversal.
    Plan,
    /// Confirms the plan shown.
    Commit,
    /// From the review back to the entries.
    Amend,
    /// Leaves the form or the reversal.
    Close,
    /// After a conflict, keeps the entries.
    Keep,
    /// After a conflict, drops them.
    Reload,
    /// Allocates the payment shown.
    Allocate,
    /// Reverses the allocation of the payment shown at this position.
    ReverseAllocation(usize),
    AddInvoice,
    InvoicePicker(PickerEvent<InvoiceId>),
    RemoveAllocation(usize),
}

pub struct Model {
    pub list: PagedList<Line>,
    /// Selection, cursor and column layout of the list (C38 to C42).
    pub grid: GridCore<RowKey>,
    /// A further page is on its way.
    pub loading_more: bool,
    pub shown: Option<Target>,
    pub record: Remote<Shown>,
    pub recording: Option<Recording>,
    pub reversing: Option<Reversing>,
    pub allocating: Option<Allocating>,
    pub undoing: Option<Undoing>,
    language: Option<Language>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            list: PagedList::default(),
            grid: list_grid(),
            loading_more: false,
            shown: None,
            record: Remote::default(),
            recording: None,
            reversing: None,
            allocating: None,
            undoing: None,
            language: None,
        }
    }
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    /// The list is in front: no form and no record.
    pub(super) fn lists(&self) -> bool {
        self.shown.is_none()
            && self.recording.is_none()
            && self.allocating.is_none()
            && self.reversing.is_none()
            && self.undoing.is_none()
    }

    /// Opens an empty record form (V24).
    pub fn new_payment(&mut self) {
        self.recording = Some(Recording::new(Flow::default()));
    }

    /// Opens the record form to pay one issued invoice (FR-39). The outstanding
    /// is copied only when it is in the currency of the invoice; the cash
    /// amount and the rate are always the owner's.
    pub fn start_for(&mut self, start: PaymentStart) {
        self.close_forms();
        self.shown = None;
        self.record.invalidate();
        let document = DocumentTarget::Invoice(start.invoice);
        let mut allocation =
            AllocationRow::new(document, start.invoice_name, start.currency.clone());
        if let Some(open) = start.outstanding
            && open.currency.eq_ignore_ascii_case(&start.currency)
        {
            allocation.document_amount = open.amount;
        }
        let entries = Entries {
            client: Some(start.client),
            currency: start.currency,
            allocations: vec![allocation],
            ..Entries::default()
        };
        let mut recording = Recording::new(Flow::prefilled(entries));
        recording.client_name = start.client_name;
        self.recording = Some(recording);
    }

    pub(super) fn close_forms(&mut self) {
        self.recording = None;
        self.reversing = None;
        self.allocating = None;
        self.undoing = None;
    }

    /// A page of the list arrived or failed; ids that are gone leave the grid.
    fn accept_page(&mut self, tag: RequestTag, page: Result<wl_backend_api::Page<Line>, Failure>) {
        let arrived = page.is_ok();
        if !self.list.accept(tag, page) {
            return;
        }
        self.loading_more = false;
        if arrived {
            let rows = self.list.rows();
            let ids: Vec<RowKey> = rows.iter().map(|line| RowKey::of(&line.row.id)).collect();
            self.grid.loaded(&ids, self.list.total());
        }
    }

    /// A stale tag, or a reply of another kind of request, changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        const OTHER: Failure = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let page = result.and_then(|reply| match reply {
                    Reply::Page(page) => Ok(page),
                    _ => Err(OTHER),
                });
                self.accept_page(tag, page);
            }
            RECORD => {
                let record = result.and_then(|reply| match reply {
                    Reply::Record(record, client) => Ok(Shown { record, client }),
                    _ => Err(OTHER),
                });
                self.record.accept(tag, record);
                // An open allocation shows what was read last.
                if let Some(allocating) = &mut self.allocating
                    && let Some(Shown {
                        record: Record::Payment(view),
                        ..
                    }) = self.record.value()
                {
                    allocating.unallocated = view.row.unallocated.clone();
                }
            }
            TODAY => {
                let today = result.and_then(|reply| match reply {
                    Reply::Today(today) => Ok(today),
                    _ => Err(OTHER),
                });
                let language = self.language();
                if let Some(undoing) = &mut self.undoing {
                    undoing.flow.date_today(tag, today, language);
                } else if let Some(reversing) = &mut self.reversing {
                    reversing.flow.date_today(tag, today, language);
                } else if let Some(recording) = &mut self.recording {
                    recording.flow.date_today(tag, today, language);
                }
            }
            PICKER => {
                let page = result.and_then(|reply| match reply {
                    Reply::Clients(page) => Ok(wl_backend_api::Page {
                        rows: page
                            .rows
                            .into_iter()
                            .map(|(id, name, detail)| Choice { id, name, detail })
                            .collect(),
                        next: page.next,
                        total: None,
                    }),
                    _ => Err(OTHER),
                });
                if let Some(recording) = &mut self.recording {
                    recording.picker.choices.accept(tag, page);
                }
            }
            INVOICES => {
                let language = self.language();
                let invoices = match (&mut self.allocating, &mut self.recording) {
                    (Some(allocating), _) => Some(&mut allocating.invoices),
                    (None, recording) => recording.as_mut().map(|found| &mut found.invoices),
                };
                if let Some(invoices) = invoices {
                    invoices.accept(tag, result, language);
                }
            }
            REVISION => {
                let revision = result.and_then(|reply| match reply {
                    Reply::Revision(revision) => Ok(revision),
                    _ => Err(OTHER),
                });
                if let Some(undoing) = &mut self.undoing {
                    undoing.revision.accept(tag, revision);
                }
            }
            COMMIT => self.apply_commit(tag, result),
            _ => {}
        }
    }

    fn apply_commit(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let mut saved = None;
        let mut posted = false;
        let answered = result.and_then(|reply| match reply {
            Reply::Planned(plan) => Ok(Some(plan)),
            Reply::Saved(id) => {
                saved = Some(id);
                Ok(None)
            }
            Reply::Posted => {
                posted = true;
                Ok(None)
            }
            _ => Err(Failure::BackendUnavailable),
        });
        if let Some(undoing) = &mut self.undoing {
            let answer = undoing.flow.answer(tag, answered);
            if outdated(&mut undoing.flow) {
                undoing.revision.invalidate();
                self.reread();
            } else if answer.is_some() && posted {
                self.undoing = None;
                self.reread();
            }
        } else if let Some(allocating) = &mut self.allocating {
            let answer = allocating.flow.answer(tag, answered);
            if outdated(&mut allocating.flow) {
                self.reread();
            } else if answer.is_some() && posted {
                self.allocating = None;
                self.reread();
            }
        } else if let Some(reversing) = &mut self.reversing {
            let answer = reversing.flow.answer(tag, answered);
            if outdated(&mut reversing.flow) {
                self.reread();
            } else if answer.is_some()
                && let Some(id) = saved
            {
                self.reversing = None;
                self.open_record(Target::Payment(id));
            }
        } else if let Some(recording) = &mut self.recording {
            let answer = recording.flow.answer(tag, answered);
            if !outdated(&mut recording.flow)
                && answer.is_some()
                && let Some(id) = saved
            {
                self.recording = None;
                self.open_record(Target::Payment(id));
            }
        }
    }

    /// The record and the list are read again before they are shown.
    fn reread(&mut self) {
        self.record.invalidate();
        self.list.invalidate();
        self.loading_more = false;
    }

    fn open_record(&mut self, target: Target) {
        self.shown = Some(target);
        self.reread();
    }

    /// Asks for what the current view has not loaded.
    pub(super) fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        if let Some(undoing) = &mut self.undoing
            && undoing.revision.needs_load()
        {
            let tag = undoing.revision.begin(cx.tags, REVISION);
            let invoice = undoing.invoice;
            cx.send(Command::Payments(tag, Request::Revision(invoice)));
        }
        let today = match (&mut self.undoing, &mut self.reversing, &mut self.recording) {
            (Some(undoing), ..) => Some(&mut undoing.flow.today),
            (None, Some(reversing), _) => Some(&mut reversing.flow.today),
            (None, None, Some(recording)) => Some(&mut recording.flow.today),
            (None, None, None) => None,
        };
        if let Some(today) = today {
            if today.needs_load() {
                let tag = today.begin(cx.tags, TODAY);
                cx.send(Command::Payments(tag, Request::Today));
            }
            if self.recording.is_some() {
                return;
            }
        }
        if let Some(target) = self.shown {
            if self.record.needs_load() {
                let tag = self.record.begin(cx.tags, RECORD);
                cx.send(Command::Payments(tag, Request::Record(target)));
            }
        } else if self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, false);
            cx.send(Command::Payments(tag, Request::List { cursor: None }));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Open(key) => {
                let rows = self.list.rows();
                if rows.iter().any(|line| RowKey::of(&line.row.id) == key) {
                    self.shown = Some(key.target());
                    self.record.invalidate();
                }
            }
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.loading_more = true;
                    let cursor = Some(cursor);
                    cx.send(Command::Payments(tag, Request::List { cursor }));
                }
            }
            Intent::Retry if self.undoing.is_some() => {
                if let Some(undoing) = &mut self.undoing {
                    undoing.revision.invalidate();
                }
            }
            Intent::Retry if self.shown.is_some() => self.record.invalidate(),
            Intent::Retry => self.list.invalidate(),
            Intent::Back => {
                self.shown = None;
                self.record.invalidate();
                self.grid.reveal_cursor_on_return();
            }
            Intent::New => self.new_payment(),
            Intent::Reverse => self.start_reversal(),
            Intent::Allocate => self.start_allocation(),
            Intent::ReverseAllocation(index) => self.start_undo(index),
            Intent::AddInvoice => self.add_invoice(cx),
            Intent::InvoicePicker(event) => self.invoice_picked(event, cx),
            Intent::RemoveAllocation(index) => {
                if let Some(rows) = self.rows_mut()
                    && index < rows.len()
                {
                    rows.remove(index);
                }
            }
            Intent::ChooseClient => {
                if let Some(recording) = &mut self.recording {
                    recording.picker.open();
                    self.picked(PickerEvent::Search, cx);
                }
            }
            Intent::Picker(event) => self.picked(event, cx),
            Intent::Plan => self.send(false, cx),
            Intent::Commit => self.send(true, cx),
            Intent::Amend => {
                if let Some(allocating) = &mut self.allocating {
                    allocating.flow.withdraw();
                }
                if let Some(recording) = &mut self.recording {
                    recording.flow.withdraw();
                }
            }
            Intent::Close => cx.leave_editor(),
            Intent::Keep | Intent::Reload => {
                let reload = matches!(intent, Intent::Reload);
                if let Some(undoing) = &mut self.undoing {
                    resolve(&mut undoing.flow, reload);
                } else if let Some(allocating) = &mut self.allocating {
                    resolve(&mut allocating.flow, reload);
                } else if let Some(reversing) = &mut self.reversing {
                    resolve(&mut reversing.flow, reload);
                } else if let Some(recording) = &mut self.recording {
                    resolve(&mut recording.flow, reload);
                }
            }
        }
    }

    fn start_reversal(&mut self) {
        let Some(Shown {
            record: Record::Payment(view),
            ..
        }) = self.record.value()
        else {
            return;
        };
        self.reversing = Some(Reversing {
            id: PaymentId(view.row.id.id),
            revision: view.row.revision,
            flow: Flow::default(),
        });
    }

    fn start_allocation(&mut self) {
        let Some(Shown {
            record: Record::Payment(view),
            ..
        }) = self.record.value()
        else {
            return;
        };
        self.allocating = Some(Allocating {
            id: PaymentId(view.row.id.id),
            revision: view.row.revision,
            client: view.row.client,
            currency: view.row.currency.clone(),
            code: view.code.clone(),
            unallocated: view.row.unallocated.clone(),
            flow: Flow::default(),
            invoices: Invoices::default(),
            key: new_key(),
        });
    }

    fn start_undo(&mut self, index: usize) {
        let Some(Shown {
            record: Record::Payment(view),
            ..
        }) = self.record.value()
        else {
            return;
        };
        let Some(settlement) = view.settlements.get(index) else {
            return;
        };
        let target = settlement
            .legs
            .iter()
            .find(|leg| leg.role == LegRole::Target && leg.record.kind == RecordKind::Invoice);
        if let (Some(id), Some(leg)) = (settlement.id, target) {
            let name = leg.record.number.as_ref().or(leg.record.code.as_ref());
            self.undoing = Some(Undoing {
                settlement: id,
                invoice: InvoiceId(leg.record.id),
                name: name.cloned().unwrap_or_default(),
                amount: leg.amount.clone(),
                revision: Remote::default(),
                flow: Flow::default(),
            });
        }
    }

    /// The allocation rows of the form that is open.
    fn rows_mut(&mut self) -> Option<&mut Vec<AllocationRow>> {
        match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => Some(&mut allocating.flow.entries.rows),
            (None, Some(recording)) => Some(&mut recording.flow.entries.allocations),
            (None, None) => None,
        }
    }

    fn add_invoice(&mut self, cx: &mut Context) {
        let invoices = match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => &mut allocating.invoices,
            (None, Some(recording)) => &mut recording.invoices,
            (None, None) => return,
        };
        invoices.picker.open();
        self.invoice_picked(PickerEvent::Search, cx);
    }

    fn invoice_picked(&mut self, event: PickerEvent<InvoiceId>, cx: &mut Context) {
        let chosen = match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => allocating.invoices.handle(event, allocating.client, cx),
            (None, Some(recording)) => recording
                .flow
                .entries
                .client
                .and_then(|client| recording.invoices.handle(event, client, cx)),
            (None, None) => None,
        };
        if let Some(row) = chosen
            && let Some(rows) = self.rows_mut()
            && rows.iter().all(|found| found.document != row.document)
        {
            rows.push(row);
        }
    }

    fn picked(&mut self, event: PickerEvent<ClientId>, cx: &mut Context) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        let picker = &mut recording.picker;
        let search = picker.search.clone();
        let asked = match event {
            PickerEvent::Search => {
                let filtered = !search.is_empty();
                let tag = picker.choices.refresh(cx.tags, PICKER, filtered);
                Some((tag, None))
            }
            PickerEvent::More => {
                let more = picker.choices.more(cx.tags, PICKER);
                more.map(|(tag, cursor)| (tag, Some(cursor)))
            }
            PickerEvent::Create => None,
            PickerEvent::Chosen(client) => {
                let rows = picker.choices.rows();
                let name = rows.iter().find(|choice| choice.id == client);
                recording.client_name = name.map(|c| c.name.clone()).unwrap_or_default();
                // Allocations belong to the client they were chosen for.
                if recording.flow.entries.client != Some(client) {
                    recording.flow.entries.allocations.clear();
                    recording.invoices = Invoices::default();
                }
                recording.flow.entries.client = Some(client);
                None
            }
        };
        if let Some((tag, cursor)) = asked {
            cx.send(Command::Payments(tag, Request::Clients { search, cursor }));
        }
    }

    /// A dry run, or the confirmation of the plan now shown.
    pub(super) fn send(&mut self, confirm: bool, cx: &mut Context) {
        // The record names the revision a reversal is checked against.
        let revision = match self.record.value() {
            Some(Shown {
                record: Record::Payment(view),
                ..
            }) => Some(view.row.revision),
            _ => None,
        };
        let language = cx.language;
        if let Some(undoing) = &mut self.undoing {
            // The reversal waits for the revision of its invoice.
            let Some(&revision) = undoing.revision.value() else {
                return;
            };
            let Some(execution) = undoing.flow.execution(confirm) else {
                return;
            };
            match undoing.flow.entries.reversal(language) {
                Ok(reversal) => {
                    let tag = cx.tags.next(COMMIT);
                    undoing.flow.sent(tag, confirm);
                    let request = Request::ReverseAllocation(
                        undoing.settlement,
                        revision,
                        reversal,
                        execution,
                    );
                    cx.send(Command::Payments(tag, request));
                }
                Err(errors) => undoing.flow.unreadable(errors),
            }
        } else if let Some(allocating) = &mut self.allocating {
            allocating.revision = revision.unwrap_or(allocating.revision);
            let Some(execution) = allocating.flow.execution(confirm) else {
                return;
            };
            let entries = &allocating.flow.entries;
            match entries.inputs(&allocating.currency, language) {
                Ok(inputs) => {
                    let tag = cx.tags.next(COMMIT);
                    allocating.flow.sent(tag, confirm);
                    let request = Request::Allocate(
                        allocating.id,
                        allocating.revision,
                        inputs,
                        allocating.key.clone(),
                        execution,
                    );
                    cx.send(Command::Payments(tag, request));
                }
                Err(errors) => allocating.flow.unreadable(errors),
            }
        } else if let Some(reversing) = &mut self.reversing {
            reversing.revision = revision.unwrap_or(reversing.revision);
            let Some(execution) = reversing.flow.execution(confirm) else {
                return;
            };
            match reversing.flow.entries.reversal(language) {
                Ok(reversal) => {
                    let tag = cx.tags.next(COMMIT);
                    reversing.flow.sent(tag, confirm);
                    let request =
                        Request::Reverse(reversing.id, reversing.revision, reversal, execution);
                    cx.send(Command::Payments(tag, request));
                }
                Err(errors) => reversing.flow.unreadable(errors),
            }
        } else if let Some(recording) = &mut self.recording {
            let Some(execution) = recording.flow.execution(confirm) else {
                return;
            };
            match recording.flow.entries.movement(language) {
                Ok(movement) => {
                    let tag = cx.tags.next(COMMIT);
                    recording.flow.sent(tag, confirm);
                    let key = recording.key.clone();
                    let request = Request::Pay(Box::new(movement), key, execution);
                    cx.send(Command::Payments(tag, request));
                }
                Err(errors) => recording.flow.unreadable(errors),
            }
        }
    }

    pub(super) fn drop_reads(&mut self) {
        self.reread();
        if let Some(recording) = &mut self.recording {
            recording.flow.invalidate();
        }
        if let Some(reversing) = &mut self.reversing {
            reversing.flow.invalidate();
        }
        if let Some(allocating) = &mut self.allocating {
            allocating.flow.invalidate();
        }
        if let Some(undoing) = &mut self.undoing {
            undoing.revision.invalidate();
            undoing.flow.invalidate();
        }
    }
}
