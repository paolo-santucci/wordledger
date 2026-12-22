//! What the quotes module has loaded and is editing. Views return intents; the
//! model turns them into tagged requests and applies only the latest replies.

use wl_backend_api::{
    BackendError, ClientId, Coded, ColumnId, ContactId, ConversionKind, ConversionTarget, Cursor,
    FieldReason, ItemPreview, Language, Page, QuoteDecision, QuoteId, QuoteQuery, QuoteStatus,
    QuoteView, RecordId, RuleViolation, WorkflowMode,
};

use super::form::{ItemErrors, ItemForm, QuoteForm};
use super::worker::{Listed, Record, Refs, Reply, Request, Write};
use crate::features::Context;
use crate::features::catalog::editing::{EditIntent, Editing, Finished, Target};
use crate::forms::pricing_editor::{Item, PricingEditor};
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::widgets::state::Panel;
use crate::worker::{Command, RequestTag};

const LIST: &str = "quotes_list";
const RECORD: &str = "quotes_record";
const REFS: &str = "quotes_refs";
const UNITS: &str = "quotes_units";
const CURRENCY: &str = "quotes_currency";
const PICKER: &str = "quotes_picker";
const PREVIEW: &str = "quotes_preview";
const WORKFLOW: &str = "quotes_workflow";
const WRITE: &str = "quotes_write";
const ACTION: &str = "quotes_action";
const CURRENT: &str = "quotes_current";

/// The list columns (V15): identifier and default width.
pub const COLUMNS: [(&str, u16); 5] = [
    ("code", 110),
    ("title", 200),
    ("client", 180),
    ("total", 120),
    ("status", 130),
];

/// The list's grid state: one quote at a time, selected by id.
pub struct ListGrid(GridCore<QuoteId>);

impl Default for ListGrid {
    fn default() -> Self {
        let columns = COLUMNS.iter().map(|&(name, width)| ColumnDef {
            id: ColumnId::new(name).expect("a fixed column id"),
            min_width: width / 2,
            default_width: width,
        });
        let core = GridCore::new(columns.collect(), SelectionMode::Single);
        Self(core.expect("a fixed column catalogue"))
    }
}

impl std::ops::Deref for ListGrid {
    type Target = GridCore<QuoteId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ListGrid {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// What narrows the list.
#[derive(Default)]
pub struct Filter {
    pub status: Option<QuoteStatus>,
    pub client: Option<(ClientId, String)>,
}

/// The V74 review of a conversion. Nothing is written while it is open.
pub struct Review {
    /// Absent until the owner chooses: the first target of the mode applies.
    pub target: Option<ConversionKind>,
    pub project_name: String,
    pub error: Option<FieldReason>,
    pub focus: bool,
}

/// The item open over the quote draft (V17, V62).
pub struct ItemEditor {
    /// Absent for a new item.
    pub index: Option<usize>,
    original: ItemForm,
    pub form: ItemForm,
    pub errors: ItemErrors,
    /// The first field, or the first refused one, takes the focus once.
    pub focus: bool,
}

/// Why the picker is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Filter,
    Client,
    Contact,
}

#[derive(Debug, Clone)]
pub enum Intent {
    Select(QuoteId),
    Open(QuoteId),
    More,
    Retry,
    Status(Option<QuoteStatus>),
    AllClients,
    ClearFilters,
    New,
    Back,
    Edit,
    Choose(Pick),
    Picker(PickerEvent<RecordId>),
    ClearContact,
    AddItem,
    EditItem(usize),
    RemoveItem(usize),
    Reprice,
    ApplyItem,
    CancelItem,
    Editor(EditIntent),
    Decide(QuoteDecision),
    Clone,
    AskConvert,
    Target(ConversionKind),
    ApplyConvert,
    ClosePanel,
    OpenJobs,
}

/// Whether the quote waits for its conversion.
fn convertible(quote: &QuoteView) -> bool {
    let status = quote.status.value.filter(|_| !quote.status.needs_review);
    quote.conversion.is_none() && status == Some(QuoteStatus::Accepted)
}

/// The actions a quote allows, by catalog name. The backend still decides.
pub fn actions(quote: &QuoteView) -> Vec<(&'static str, Intent)> {
    let mut offered = Vec::new();
    let status = quote.status.value.filter(|_| !quote.status.needs_review);
    if quote.conversion.is_none() {
        offered.push(("quotes.edit", Intent::Edit));
        if status.is_some() {
            if status != Some(QuoteStatus::Accepted) {
                let accept = Intent::Decide(QuoteDecision::Accept);
                offered.push(("quotes.accept", accept));
            }
            if status != Some(QuoteStatus::Rejected) {
                let reject = Intent::Decide(QuoteDecision::Reject);
                offered.push(("quotes.reject", reject));
            }
        }
    }
    if convertible(quote) {
        offered.push(("quotes.convert", Intent::AskConvert));
    }
    offered.push(("quotes.clone", Intent::Clone));
    offered
}

/// What the workflow mode lets a quote become (V74); none for an unknown mode.
pub fn targets(mode: &Coded<WorkflowMode>) -> &'static [ConversionKind] {
    match mode.value.filter(|_| !mode.needs_review) {
        Some(WorkflowMode::Mixed) => &[ConversionKind::Project, ConversionKind::Independent],
        Some(WorkflowMode::Project) => &[ConversionKind::Project],
        Some(WorkflowMode::Independent) => &[ConversionKind::Independent],
        None => &[],
    }
}

#[derive(Default)]
pub struct Model {
    pub filter: Filter,
    pub list: PagedList<Listed>,
    pub grid: ListGrid,
    /// The next page is on its way.
    pub paging: bool,
    /// The quote whose record is shown.
    pub shown: Option<QuoteId>,
    pub record: Remote<Box<Record>>,
    pub refs: Remote<Box<Refs>>,
    pub edit: Editing<QuoteForm>,
    pub item: Option<ItemEditor>,
    pub pricing: PricingEditor,
    pub review: Option<Review>,
    pub workflow: Remote<Coded<WorkflowMode>>,
    pub picker: Picker<RecordId>,
    pub pick: Option<Pick>,
    /// Why the last lifecycle action failed.
    pub failure: Option<Failure>,
    /// The currency of the client of a new quote.
    currency: Remote<String>,
    action: Option<RequestTag>,
    current: Remote<Box<Record>>,
    wanted: Option<QuoteId>,
    language: Option<Language>,
}

/// A reply of the wrong kind is a failure of the worker, never data.
fn expect<T>(
    result: Result<Reply, Failure>,
    pick: impl FnOnce(Reply) -> Option<T>,
) -> Result<T, Failure> {
    pick(result?).ok_or(Failure::BackendUnavailable)
}

fn record_of(result: Result<Reply, Failure>) -> Result<Box<Record>, Failure> {
    expect(result, |reply| match reply {
        Reply::Record(record) => Some(record),
        _ => None,
    })
}

fn saved_of(result: Result<Reply, Failure>) -> Result<QuoteId, Failure> {
    expect(result, |reply| match reply {
        Reply::Saved(id) => Some(id),
        _ => None,
    })
}

fn target_of(record: &Record) -> Target {
    Target {
        id: record.quote.id.0,
        revision: record.quote.revision,
    }
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    pub fn is_acting(&self) -> bool {
        self.action.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        let item = self.item.as_ref();
        self.edit.is_dirty() || item.is_some_and(|item| item.form != item.original)
    }

    /// The currency the open draft is priced in.
    pub fn currency(&self) -> Option<&str> {
        let form = self.edit.open.as_ref()?.draft.value();
        match &form.saved {
            Some(saved) => Some(&saved.currency),
            None => form
                .typed_currency()
                .or_else(|| self.currency.value().map(String::as_str)),
        }
    }

    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                let page = expect(result, |reply| match reply {
                    Reply::Page(page) => Some(page),
                    _ => None,
                });
                self.apply_page(tag, page);
            }
            RECORD => self.apply_record(tag, result),
            REFS => {
                let refs = expect(result, |reply| match reply {
                    Reply::Refs(refs) => Some(refs),
                    _ => None,
                });
                self.refs.accept(tag, refs);
            }
            UNITS => {
                let units = expect(result, |reply| match reply {
                    Reply::Units(units) => Some(*units),
                    _ => None,
                });
                self.pricing.choices.accept(tag, units);
            }
            CURRENCY => {
                let currency = expect(result, |reply| match reply {
                    Reply::Currency(currency) => Some(currency),
                    _ => None,
                });
                self.currency.accept(tag, currency);
            }
            WORKFLOW => {
                let mode = expect(result, |reply| match reply {
                    Reply::Workflow(mode) => Some(mode),
                    _ => None,
                });
                self.workflow.accept(tag, mode);
            }
            PICKER => self.apply_choices(tag, result),
            PREVIEW => {
                let preview = expect(result, |reply| match reply {
                    Reply::Preview(view) => Some(*view),
                    _ => None,
                });
                self.pricing.accept_preview(tag, preview);
            }
            WRITE => self.apply_write(tag, result),
            ACTION => self.apply_action(tag, result),
            CURRENT => self.apply_current(tag, result),
            _ => {}
        }
    }

    /// Selected ids that the pages no longer hold are dropped; a failed page
    /// keeps them.
    fn apply_page(&mut self, tag: RequestTag, page: Result<Page<Listed>, Failure>) {
        if !self.list.accept(tag, page) {
            return;
        }
        self.paging = false;
        if self.list.failure().is_some() {
            self.grid.load_failed();
        } else if self.list.panel() != Some(Panel::Loading) {
            let ids: Vec<_> = self
                .list
                .rows()
                .iter()
                .map(|listed| listed.row.id)
                .collect();
            self.grid.loaded(&ids, self.list.total());
        }
    }

    /// The selected quote, while its row is loaded.
    pub fn selected(&self) -> Option<QuoteId> {
        let id = self.grid.selection().ids().next().copied()?;
        let loaded = self.list.rows().iter().any(|listed| listed.row.id == id);
        loaded.then_some(id)
    }

    /// The list is what the module shows.
    pub fn is_listing(&self) -> bool {
        self.shown.is_none() && self.edit.open.is_none() && self.item.is_none()
    }

    /// A review stays only while the quote read can still be converted.
    fn apply_record(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if !self.record.accept(tag, record_of(result)) {
            return;
        }
        let record = self.record.value();
        if record.is_some_and(|record| !convertible(&record.quote)) {
            self.review = None;
        }
    }

    /// Only the client search is the backend's; contacts are narrowed here.
    fn apply_choices(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let search = match self.pick {
            Some(Pick::Contact) => self.picker.search.to_lowercase(),
            _ => String::new(),
        };
        let page = expect(result, |reply| match reply {
            Reply::Choices(mut page) => {
                page.rows
                    .retain(|(_, name, _)| name.to_lowercase().contains(&search));
                let rows = page.rows.into_iter();
                Some(Page {
                    rows: rows
                        .map(|(id, name, detail)| Choice { id, name, detail })
                        .collect(),
                    next: page.next,
                    total: None,
                })
            }
            _ => None,
        });
        self.picker.choices.accept(tag, page);
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let saved = saved_of(result);
        match self.edit.finished(tag, saved.map(drop)) {
            Finished::Stale => {}
            Finished::Done => {
                if let Ok(id) = saved {
                    self.show_record(id);
                }
                self.list.invalidate();
            }
            Finished::Conflict(target) => {
                self.wanted = Some(QuoteId(target.id));
                self.current.invalidate();
            }
            Finished::Failed => {}
        }
    }

    fn apply_action(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.action != Some(tag) {
            return;
        }
        self.action = None;
        match saved_of(result) {
            Ok(id) => self.show_record(id),
            Err(Failure::Backend(BackendError::Validation(refused))) if self.review.is_some() => {
                if let Some(review) = &mut self.review {
                    review.error = Some(refused.reason);
                }
                return;
            }
            Err(failure) => {
                self.failure = Some(failure);
                let converted = BackendError::Rule(RuleViolation::QuoteAlreadyConverted);
                match failure {
                    Failure::Backend(error) if error == converted => self.review = None,
                    // The review stays open over the record read again.
                    Failure::Backend(BackendError::Conflict) => {}
                    _ => return,
                }
                self.record.invalidate();
            }
        }
        self.list.invalidate();
    }

    fn apply_current(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if !self.current.accept(tag, record_of(result)) {
            return;
        }
        self.wanted = None;
        // Saving again meets the conflict again, which reads the record again.
        self.edit.failure = self.current.failure().or(self.edit.failure);
        if let Some(record) = self.current.value() {
            let target = target_of(record);
            let form = self.form_of(record);
            self.edit.compare(target, form);
        }
    }

    fn form_of(&self, record: &Record) -> QuoteForm {
        let choices = self.pricing.choices.value();
        let ratios = choices.map_or(&[][..], |choices| &choices.ratios);
        QuoteForm::of(record, ratios, self.language())
    }

    fn show_record(&mut self, id: QuoteId) {
        self.shown = Some(id);
        self.record.invalidate();
        self.review = None;
        self.failure = None;
        self.action = None;
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate_reads(&mut self) {
        self.list.invalidate();
        self.record.invalidate();
        self.refs.invalidate();
        self.pricing.invalidate();
        self.currency.invalidate();
        self.workflow.invalidate();
        self.current.invalidate();
        self.picker = Picker::default();
        self.review = None;
        self.action = None;
        self.failure = None;
        self.edit.invalidate();
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        if self.edit.open.is_some() || self.shown.is_some() {
            self.load_references(cx);
        } else if self.list.needs_load() {
            let filtered = self.filter.status.is_some() || self.filter.client.is_some();
            let tag = self.list.refresh(cx.tags, LIST, filtered);
            self.send_list(tag, None, cx);
        }
        self.load_records(cx);
        self.load_price(cx);
    }

    fn load_records(&mut self, cx: &mut Context) {
        if let Some(id) = self.shown
            && self.record.needs_load()
        {
            let tag = self.record.begin(cx.tags, RECORD);
            cx.send(Command::Quotes(tag, Request::Record(id)));
        }
        if let Some(id) = self.wanted
            && self.current.needs_load()
        {
            let tag = self.current.begin(cx.tags, CURRENT);
            cx.send(Command::Quotes(tag, Request::Record(id)));
        }
        if self.review.is_some() && self.workflow.needs_load() {
            let tag = self.workflow.begin(cx.tags, WORKFLOW);
            cx.send(Command::Quotes(tag, Request::Workflow));
        }
    }

    fn load_references(&mut self, cx: &mut Context) {
        if self.refs.needs_load() {
            let tag = self.refs.begin(cx.tags, REFS);
            cx.send(Command::Quotes(tag, Request::Refs));
        }
        if self.pricing.choices.needs_load() {
            let tag = self.pricing.choices.begin(cx.tags, UNITS);
            cx.send(Command::Quotes(tag, Request::Units));
        }
    }

    /// The client currency of a new quote and the preview of the open item.
    fn load_price(&mut self, cx: &mut Context) {
        let Some(open) = &self.edit.open else {
            return;
        };
        let quote = open.draft.value();
        let Some((client, _)) = quote.client else {
            return;
        };
        if quote.saved.is_none() && self.currency.needs_load() {
            let tag = self.currency.begin(cx.tags, CURRENCY);
            cx.send(Command::Quotes(tag, Request::Currency(client)));
        }
        let currency = match &quote.saved {
            Some(saved) => Some(saved.currency.as_str()),
            None => quote
                .typed_currency()
                .or_else(|| self.currency.value().map(String::as_str)),
        };
        let item = self.item.as_ref().filter(|item| item.form.prices());
        let (Some(currency), Some(item)) = (currency, item) else {
            return;
        };
        let priced = Item {
            client,
            currency,
            service: item.form.service,
        };
        let request =
            self.pricing
                .preview_request(cx.tags, PREVIEW, priced, &item.form.pricing, cx.language);
        if let Some((tag, request)) = request {
            let request: ItemPreview = request;
            cx.send(Command::Quotes(tag, Request::Preview(Box::new(request))));
        }
    }

    fn send_list(&self, tag: RequestTag, cursor: Option<Cursor>, cx: &mut Context) {
        let query = QuoteQuery {
            client: self.filter.client.as_ref().map(|(id, _)| *id),
            status: self.filter.status,
        };
        cx.send(Command::Quotes(tag, Request::List { query, cursor }));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Select(id) => {
                // A single list never refuses a selection.
                let _ = self.grid.select(id);
            }
            Intent::Open(id) => self.show_record(id),
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.paging = true;
                    self.send_list(tag, Some(cursor), cx);
                }
            }
            Intent::Retry => self.retry(),
            Intent::Status(status) => {
                self.filter.status = status;
                self.list.invalidate();
            }
            Intent::AllClients => {
                self.filter.client = None;
                self.list.invalidate();
            }
            Intent::ClearFilters => {
                self.filter = Filter::default();
                self.list.invalidate();
            }
            Intent::New => self.start_new(),
            Intent::Back => {
                self.shown = None;
                self.review = None;
                self.failure = None;
                self.action = None;
                self.grid.reveal_cursor_on_return();
            }
            Intent::Edit => self.edit_shown(),
            Intent::Choose(pick) => self.choose(pick, cx),
            Intent::Picker(event) => self.picked(event, cx),
            Intent::ClearContact => {
                if let Some(form) = self.form_mut() {
                    form.contact = None;
                }
            }
            Intent::AddItem => self.open_item(None),
            Intent::EditItem(index) => self.open_item(Some(index)),
            Intent::RemoveItem(index) => self.remove_item(index),
            Intent::Reprice => {
                if let Some(item) = &mut self.item {
                    item.form.reprice = true;
                }
            }
            Intent::ApplyItem => {
                self.keep_item();
            }
            Intent::CancelItem => self.item = None,
            Intent::Editor(intent) => self.editor(intent, cx),
            Intent::Decide(decision) => {
                self.run(cx, |id, revision| Write::Decide(id, revision, decision));
            }
            Intent::Clone => self.run(cx, |id, _| Write::Clone(id)),
            Intent::AskConvert => self.ask_convert(),
            Intent::Target(target) => {
                if let Some(review) = &mut self.review {
                    review.target = Some(target);
                }
            }
            Intent::ApplyConvert => self.convert(cx),
            Intent::ClosePanel => {
                self.review = None;
                self.failure = None;
            }
            Intent::OpenJobs => cx.navigate(Route::Jobs),
        }
    }

    /// Saving the quote first keeps the item still open in it.
    fn editor(&mut self, intent: EditIntent, cx: &mut Context) {
        if intent == EditIntent::Save && !self.keep_item() {
            return;
        }
        if let Some((tag, write)) = self.edit.act(intent, cx, WRITE) {
            cx.send(Command::Quotes(tag, Request::Write(write)));
        }
    }

    fn retry(&mut self) {
        self.failure = None;
        self.refs.invalidate();
        self.workflow.invalidate();
        if self.shown.is_some() {
            self.record.invalidate();
        } else {
            self.list.invalidate();
        }
    }

    pub fn start_new(&mut self) {
        self.start(None, QuoteForm::default());
    }

    fn start(&mut self, target: Option<Target>, form: QuoteForm) {
        self.currency.invalidate();
        self.item = None;
        self.review = None;
        self.failure = None;
        self.edit.start(target, form);
    }

    fn edit_shown(&mut self) {
        let Some(record) = self.record.value() else {
            return;
        };
        let (target, form) = (target_of(record), self.form_of(record));
        self.start(Some(target), form);
    }

    fn form_mut(&mut self) -> Option<&mut QuoteForm> {
        let open = self.edit.open.as_mut()?;
        Some(open.draft.value_mut())
    }

    fn open_item(&mut self, index: Option<usize>) {
        let Some(open) = &self.edit.open else {
            return;
        };
        let form = open.draft.value();
        if !form.items_editable() || form.client.is_none() {
            return;
        }
        let item = match index {
            Some(index) => form.items.get(index).cloned(),
            None => Some(ItemForm::default()),
        };
        self.item = item.map(|item| ItemEditor {
            index,
            original: item.clone(),
            form: item,
            errors: ItemErrors::default(),
            focus: true,
        });
    }

    fn remove_item(&mut self, index: usize) {
        if let Some(form) = self.form_mut()
            && form.items_editable()
            && index < form.items.len()
        {
            form.items.remove(index);
        }
    }

    /// Puts the open item into the quote draft. `false` when it is refused and
    /// stays open.
    fn keep_item(&mut self) -> bool {
        let language = self.language();
        let Some(mut item) = self.item.take() else {
            return true;
        };
        if let Err(errors) = item.form.check(language) {
            item.errors = errors;
            item.focus = true;
            self.item = Some(item);
            return false;
        }
        if let Some(form) = self.form_mut() {
            match item.index.and_then(|index| form.items.get_mut(index)) {
                Some(held) => *held = item.form,
                None => form.items.push(item.form),
            }
        }
        true
    }

    /// The V74 review; it reads the mode and writes nothing.
    fn ask_convert(&mut self) {
        let record = self.record.value();
        if self.is_acting() || !record.is_some_and(|record| convertible(&record.quote)) {
            return;
        }
        self.failure = None;
        self.workflow.invalidate();
        self.review = Some(Review {
            target: None,
            project_name: String::new(),
            error: None,
            focus: true,
        });
    }

    fn convert(&mut self, cx: &mut Context) {
        let (Some(review), Some(mode)) = (&mut self.review, self.workflow.value()) else {
            return;
        };
        let allowed = targets(mode);
        let chosen = review.target.filter(|target| allowed.contains(target));
        let Some(target) = chosen.or_else(|| allowed.first().copied()) else {
            return;
        };
        let to = match target {
            ConversionKind::Project => ConversionTarget::Project {
                name: Some(review.project_name.clone()).filter(|name| !name.is_empty()),
            },
            ConversionKind::Independent => ConversionTarget::Independent,
        };
        review.error = None;
        self.run(cx, |id, revision| Write::Convert(id, revision, to));
    }

    /// Sends one lifecycle write about the shown record.
    fn run(&mut self, cx: &mut Context, write: impl FnOnce(QuoteId, i64) -> Write) {
        if self.is_acting() {
            return;
        }
        let Some(record) = self.record.value() else {
            return;
        };
        let write = write(record.quote.id, record.quote.revision);
        let tag = cx.tags.next(ACTION);
        self.action = Some(tag);
        self.failure = None;
        cx.send(Command::Quotes(tag, Request::Write(write)));
    }

    /// The client of the draft.
    fn client(&self) -> Option<ClientId> {
        let form = self.edit.open.as_ref()?.draft.value();
        form.client.as_ref().map(|(id, _)| *id)
    }

    fn choose(&mut self, pick: Pick, cx: &mut Context) {
        self.pick = Some(pick);
        if pick == Pick::Contact && self.client().is_none() {
            return;
        }
        self.picker.open();
        self.search(cx);
    }

    fn picker_request(&self, cursor: Option<Cursor>) -> Option<Request> {
        let search = self.picker.search.clone();
        Some(match self.pick? {
            Pick::Filter | Pick::Client => Request::Clients { search, cursor },
            Pick::Contact => Request::Contacts {
                client: self.client()?,
                cursor,
            },
        })
    }

    fn search(&mut self, cx: &mut Context) {
        if let Some(request) = self.picker_request(None) {
            let filtered = !self.picker.search.is_empty();
            let tag = self.picker.choices.refresh(cx.tags, PICKER, filtered);
            cx.send(Command::Quotes(tag, request));
        }
    }

    fn picked(&mut self, event: PickerEvent<RecordId>, cx: &mut Context) {
        match event {
            PickerEvent::Search => self.search(cx),
            PickerEvent::More => {
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, PICKER)
                    && let Some(request) = self.picker_request(Some(cursor))
                {
                    cx.send(Command::Quotes(tag, request));
                }
            }
            // Each record is created in its own module.
            PickerEvent::Create => {}
            PickerEvent::Chosen(id) => self.chosen(id),
        }
    }

    fn chosen(&mut self, id: RecordId) {
        let found = self.picker.choices.rows().iter().find(|row| row.id == id);
        let name = found.map(|row| row.name.clone()).unwrap_or_default();
        match self.pick {
            Some(Pick::Filter) => {
                self.filter.client = Some((ClientId(id), name));
                self.list.invalidate();
            }
            Some(Pick::Client) => self.choose_client(ClientId(id), name),
            Some(Pick::Contact) => {
                if let Some(form) = self.form_mut() {
                    form.contact = Some((ContactId(id), name));
                }
            }
            None => {}
        }
    }

    /// Another client drops the contact of the previous one.
    fn choose_client(&mut self, id: ClientId, name: String) {
        let Some(form) = self.form_mut() else {
            return;
        };
        if form.client.as_ref().is_some_and(|(old, _)| *old == id) {
            return;
        }
        form.client = Some((id, name));
        form.contact = None;
        self.currency.invalidate();
    }
}
