//! What the accounts module has loaded. Views return intents; the model turns
//! them into tagged requests and applies only the latest replies.

use std::path::PathBuf;

use wl_backend_api::{
    AccountEntry, AccountQuery, BackendError, CivilDate, ClientAccountView, ClientId, Cursor,
    ExportFormat, ExportRequest, ExportSaved, FieldError, FieldId, FieldReason,
    FinancialSummaryView, Language, Page, RealizedFxRow, ReportKind, SummaryQuery, ValuationQuery,
    ValuationView,
};

use super::tables::Tables;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::flow::shown_date;
use crate::forms::input::Input;
use crate::messages::Failure;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag, Tags};

const TODAY: &str = "accounts_today";
const CLIENTS: &str = "accounts_clients";
const ACCOUNT: &str = "accounts_account";
const ACTIVITY: &str = "accounts_activity";
const SUMMARY: &str = "accounts_summary";
const REALIZED: &str = "accounts_realized";
const ROWS: &str = "accounts_realized_rows";
const VALUATION: &str = "accounts_valuation";
const EXPORT: &str = "accounts_export";

/// The four views of the module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Account,
    Summary,
    Realized,
    Valuation,
}

/// One report: what was asked for, kept so that it can be read again after a
/// change and exported as shown, and the answer.
pub struct Report<Q, V> {
    pub asked: Option<Q>,
    pub reply: Remote<V>,
}

impl<Q, V> Default for Report<Q, V> {
    fn default() -> Self {
        Self {
            asked: None,
            reply: Remote::default(),
        }
    }
}

impl<Q: Clone, V> Report<Q, V> {
    fn ask(&mut self, query: Q) {
        self.asked = Some(query);
        self.reply.invalidate();
    }

    /// The tag and the query of a read that is due.
    fn due(&mut self, tags: &mut Tags, view: &'static str) -> Option<(RequestTag, Q)> {
        let query = self.asked.clone()?;
        if !self.reply.needs_load() {
            return None;
        }
        Some((self.reply.begin(tags, view), query))
    }
}

/// The typed text of the filters and of the export path.
#[derive(Default)]
pub struct Entries {
    pub account_on: String,
    pub from: String,
    pub to: String,
    pub valued_on: String,
    pub path: String,
}

/// Why an entry is refused before anything is sent.
#[derive(Default)]
pub struct Refusals {
    pub account_on: Option<FieldReason>,
    pub from: Option<FieldReason>,
    pub to: Option<FieldReason>,
    pub valued_on: Option<FieldReason>,
    pub path: Option<FieldReason>,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Show(Tab),
    ChooseClient,
    AllClients,
    Picker(PickerEvent<ClientId>),
    /// Reads the report of the open view with the entries as typed.
    Ask,
    Retry,
    MoreActivity,
    MoreRows,
    Format(ExportFormat),
    Export,
    OpenRates,
}

pub struct Model {
    pub tab: Tab,
    pub client: Option<(ClientId, String)>,
    pub picker: Picker<ClientId>,
    offered: Vec<(ClientId, String)>,
    today: Remote<CivilDate>,
    pub entries: Entries,
    pub refusals: Refusals,
    pub format: ExportFormat,
    pub account: Report<AccountQuery, Box<ClientAccountView>>,
    pub activity: PagedList<AccountEntry>,
    pub summary: Report<SummaryQuery, Box<FinancialSummaryView>>,
    /// The period totals of the realized FX view.
    pub realized: Report<SummaryQuery, Box<FinancialSummaryView>>,
    pub rows: PagedList<RealizedFxRow>,
    pub tables: Tables,
    pub valuation: Report<ValuationQuery, Box<ValuationView>>,
    pub export: Remote<ExportSaved>,
    language: Language,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            client: None,
            picker: Picker::default(),
            offered: Vec::new(),
            today: Remote::default(),
            entries: Entries::default(),
            refusals: Refusals::default(),
            format: ExportFormat::Csv,
            account: Report::default(),
            activity: PagedList::default(),
            summary: Report::default(),
            realized: Report::default(),
            rows: PagedList::default(),
            tables: Tables::default(),
            valuation: Report::default(),
            export: Remote::default(),
            language: Language::It,
        }
    }
}

/// A date the backend can be asked about, or why the text is not one.
fn date(text: &str, language: Language) -> Result<CivilDate, FieldReason> {
    let mut input = Input::new(language);
    let value = input.date(FieldId::SummaryTo, text);
    let read = input.finish(()).is_ok();
    value.ok_or(if read {
        FieldReason::Required
    } else {
        FieldReason::Malformed
    })
}

/// The first day of the month of `today`, where a period starts when opened.
fn month_of(today: CivilDate) -> Option<CivilDate> {
    CivilDate::parse(&format!("{:04}-{:02}-01", today.year(), today.month())).ok()
}

/// The refusal the backend placed on the end of a period.
pub fn period_refusal(failure: Option<Failure>) -> Option<FieldReason> {
    match failure {
        Some(Failure::Backend(BackendError::Validation(FieldError {
            field: FieldId::SummaryTo,
            reason,
        }))) => Some(reason),
        _ => None,
    }
}

impl Model {
    pub fn language(&self) -> Language {
        self.language
    }

    /// Something shown may have changed: every report is read again when its
    /// view is next drawn.
    pub fn invalidate_reports(&mut self) {
        self.account.reply.invalidate();
        self.activity.invalidate();
        self.summary.reply.invalidate();
        self.realized.reply.invalidate();
        self.rows.invalidate();
        self.valuation.reply.invalidate();
    }

    /// Sends the reads that are due.
    pub(super) fn load(&mut self, cx: &mut Context) {
        self.language = cx.language;
        if self.today.needs_load() {
            let tag = self.today.begin(cx.tags, TODAY);
            cx.send(Command::Accounts(tag, Request::Today));
        }
        match self.tab {
            Tab::Account => {
                if let Some((tag, query)) = self.account.due(cx.tags, ACCOUNT) {
                    cx.send(Command::Accounts(tag, Request::Account(query.clone())));
                    self.tables.activity.reset();
                    let tag = self.activity.refresh(cx.tags, ACTIVITY, false);
                    let cursor = None;
                    cx.send(Command::Accounts(tag, Request::Activity { query, cursor }));
                }
            }
            Tab::Summary => {
                if let Some((tag, query)) = self.summary.due(cx.tags, SUMMARY) {
                    cx.send(Command::Accounts(tag, Request::Summary(query)));
                }
            }
            Tab::Realized => {
                if let Some((tag, query)) = self.realized.due(cx.tags, REALIZED) {
                    cx.send(Command::Accounts(tag, Request::Summary(query.clone())));
                    self.tables.realized.reset();
                    let tag = self.rows.refresh(cx.tags, ROWS, false);
                    let cursor = None;
                    cx.send(Command::Accounts(tag, Request::Realized { query, cursor }));
                }
            }
            Tab::Valuation => {
                if let Some((tag, query)) = self.valuation.due(cx.tags, VALUATION) {
                    self.tables.positions.reset();
                    cx.send(Command::Accounts(tag, Request::Valuation(query)));
                }
            }
        }
    }

    pub(super) fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Show(tab) => {
                if tab != self.tab {
                    self.tab = tab;
                    self.export.invalidate();
                }
            }
            Intent::ChooseClient => {
                self.picker.open();
                self.search_clients(cx, None);
            }
            Intent::AllClients => self.choose(None),
            Intent::Picker(event) => match event {
                PickerEvent::Search => self.search_clients(cx, None),
                PickerEvent::More => {
                    if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, CLIENTS) {
                        cx.send(self.clients_command(tag, Some(cursor)));
                    }
                }
                PickerEvent::Create => {}
                PickerEvent::Chosen(id) => {
                    let found = self.offered.iter().find(|(known, _)| *known == id);
                    self.choose(found.cloned());
                }
            },
            Intent::Ask => self.ask(),
            Intent::Retry => self.invalidate_reports(),
            Intent::MoreActivity => {
                if let Some(query) = self.account.asked.clone()
                    && let Some((tag, cursor)) = self.activity.more(cx.tags, ACTIVITY)
                {
                    let cursor = Some(cursor);
                    self.tables.activity.loading = true;
                    cx.send(Command::Accounts(tag, Request::Activity { query, cursor }));
                }
            }
            Intent::MoreRows => {
                if let Some(query) = self.realized.asked.clone()
                    && let Some((tag, cursor)) = self.rows.more(cx.tags, ROWS)
                {
                    let cursor = Some(cursor);
                    self.tables.realized.loading = true;
                    cx.send(Command::Accounts(tag, Request::Realized { query, cursor }));
                }
            }
            Intent::Format(format) => self.format = format,
            Intent::Export => self.send_export(cx),
            Intent::OpenRates => cx.navigate(crate::shell::Route::Rates),
        }
    }

    fn clients_command(&self, tag: RequestTag, cursor: Option<Cursor>) -> Command {
        let search = self.picker.search.clone();
        Command::Accounts(tag, Request::Clients { search, cursor })
    }

    fn search_clients(&mut self, cx: &mut Context, cursor: Option<Cursor>) {
        let filtered = !self.picker.search.is_empty();
        let tag = self.picker.choices.refresh(cx.tags, CLIENTS, filtered);
        cx.send(self.clients_command(tag, cursor));
    }

    /// Another client: what was shown was of the previous choice.
    fn choose(&mut self, client: Option<(ClientId, String)>) {
        self.client = client;
        self.account = Report::default();
        self.activity.invalidate();
        self.summary = Report::default();
        self.realized = Report::default();
        self.rows.invalidate();
        self.valuation = Report::default();
        self.export.invalidate();
        // An account is of one client, so it is shown as soon as one is chosen.
        if self.tab == Tab::Account && self.client.is_some() {
            self.ask();
        }
    }

    /// The period typed, with what is wrong in it noted beside its field.
    fn period(&mut self) -> Option<SummaryQuery> {
        let from = date(&self.entries.from, self.language);
        let to = date(&self.entries.to, self.language);
        self.refusals.from = from.err();
        self.refusals.to = to.err();
        Some(SummaryQuery {
            from: from.ok()?,
            to: to.ok()?,
            client: self.client.as_ref().map(|(id, _)| *id),
        })
    }

    fn ask(&mut self) {
        self.export.invalidate();
        let client = self.client.as_ref().map(|(id, _)| *id);
        match self.tab {
            Tab::Account => {
                let Some(client) = client else { return };
                // A blank date is today, as the backend reads it.
                let as_of = match date(&self.entries.account_on, self.language) {
                    Ok(on) => Ok(Some(on)),
                    Err(FieldReason::Required) => Ok(None),
                    Err(reason) => Err(reason),
                };
                self.refusals.account_on = as_of.err();
                if let Ok(as_of) = as_of {
                    self.account.ask(AccountQuery { client, as_of });
                }
            }
            Tab::Summary => {
                if let Some(query) = self.period() {
                    self.summary.ask(query);
                }
            }
            Tab::Realized => {
                if let Some(query) = self.period() {
                    self.realized.ask(query);
                }
            }
            Tab::Valuation => {
                let on = date(&self.entries.valued_on, self.language);
                self.refusals.valued_on = on.err();
                if let Ok(as_of) = on {
                    self.valuation.ask(ValuationQuery {
                        as_of,
                        client,
                        overrides: Vec::new(),
                    });
                }
            }
        }
    }

    /// The report of the open view, once it is on screen.
    fn shown_report(&self) -> Option<ReportKind> {
        match self.tab {
            Tab::Account => {
                self.account.reply.value()?;
                self.account.asked.clone().map(ReportKind::Account)
            }
            Tab::Summary => {
                self.summary.reply.value()?;
                self.summary.asked.clone().map(ReportKind::Summary)
            }
            Tab::Realized => {
                self.realized.reply.value()?;
                self.realized.asked.clone().map(ReportKind::RealizedFx)
            }
            Tab::Valuation => {
                self.valuation.reply.value()?;
                self.valuation.asked.clone().map(ReportKind::Valuation)
            }
        }
    }

    fn send_export(&mut self, cx: &mut Context) {
        let missing = self.entries.path.trim().is_empty();
        self.refusals.path = missing.then_some(FieldReason::Required);
        self.export.invalidate();
        let Some(report) = self.shown_report().filter(|_| !missing) else {
            return;
        };
        let request = ExportRequest {
            report,
            format: self.format,
        };
        let tag = self.export.begin(cx.tags, EXPORT);
        let destination = PathBuf::from(&self.entries.path);
        cx.send(Command::Accounts(
            tag,
            Request::Export(request, destination),
        ));
    }

    /// The dates a view starts with; typed ones are kept.
    fn date_entries(&mut self, today: CivilDate) {
        let shown = shown_date(today, self.language);
        let start = month_of(today).map(|on| shown_date(on, self.language));
        let entries = &mut self.entries;
        for (entry, value) in [
            (&mut entries.account_on, &shown),
            (&mut entries.to, &shown),
            (&mut entries.valued_on, &shown),
        ] {
            if entry.is_empty() {
                entry.clone_from(value);
            }
        }
        if entries.from.is_empty() {
            entries.from = start.unwrap_or_default();
        }
    }

    fn accept_clients(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let offered = &mut self.offered;
        let page = result.and_then(|reply| match reply {
            Reply::Clients(page) => Ok(Page {
                rows: page
                    .rows
                    .into_iter()
                    .map(|(id, name, code)| {
                        offered.retain(|(known, _)| *known != id);
                        offered.push((id, name.clone()));
                        Choice {
                            id,
                            name,
                            detail: code,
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

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        macro_rules! only {
            ($variant:ident) => {
                result.and_then(|reply| match reply {
                    Reply::$variant(value) => Ok(value),
                    _ => Err(Failure::BackendUnavailable),
                })
            };
        }
        match tag.view {
            TODAY => {
                let today = only!(Today);
                if self.today.accept(tag, today)
                    && let Some(today) = self.today.value().copied()
                {
                    self.date_entries(today);
                }
            }
            CLIENTS => self.accept_clients(tag, result),
            ACCOUNT => {
                self.account.reply.accept(tag, only!(Account));
            }
            ACTIVITY => {
                if self.activity.accept(tag, only!(Activity)) {
                    let count = self.activity.rows().len();
                    self.tables.activity.loaded(count, self.activity.total());
                }
            }
            SUMMARY => {
                self.summary.reply.accept(tag, only!(Summary));
            }
            REALIZED => {
                self.realized.reply.accept(tag, only!(Summary));
            }
            ROWS => {
                if self.rows.accept(tag, only!(Realized)) {
                    let count = self.rows.rows().len();
                    self.tables.realized.loaded(count, self.rows.total());
                }
            }
            VALUATION => {
                if self.valuation.reply.accept(tag, only!(Valuation))
                    && let Some(view) = self.valuation.reply.value()
                {
                    self.tables.positions.loaded(view.positions.len(), None);
                }
            }
            EXPORT => {
                self.export.accept(tag, only!(Exported));
            }
            _ => {}
        }
    }
}
