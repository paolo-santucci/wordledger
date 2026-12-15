// MC-01 end to end through application operations over a local profile:
// quote, jobs, invoices, partial payments, credit, refund, reversal, void and
// correction, then the audit trail. Every input and expected value is read from
// the hand-written oracle `tests/fixtures/financial/mc01.json`.
//
// The oracle is dated 2027. Current views count a settlement only from its
// effective date (ALG-8), so the run moves every date one year back. No amount
// depends on the year.
//
// `m4_mc03.rs` includes this file to start MC-03 from the same run, so these
// comments are not inner documentation.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    iter::Peekable,
    path::Path,
    str::Chars,
};

use profile::isolated;
use wl_application::{DatasetFiles, DatasetLocation, ProfileCatalog};
use wl_backend_api::{
    AccountQuery, AllocationInput, Amount, Availability, BillableQuery, CashAmounts, CashView,
    CivilDate, CivilDateTime, ClientId, ComponentInput, ComponentKind, ComponentKindView,
    ComponentValue, ConversionTarget, CreditLineInput, CreditNoteId, CreditScope, CrmBackend,
    DocumentStatus, DocumentTarget, ExchangeRateView, Execution, FeeInput, Figure, FinanceBackend,
    FinancialPreview, InvoiceDetail, InvoiceId, IssueCreditNote, IssueInvoice, ItemPricing, JobId,
    LegRole, NewCashMovement, NewClient, NewCreditNoteDraft, NewExchangeRate, NewInvoiceDraft,
    NewPrice, NewQuote, NewService, NewServiceGroup, NewUnit, OperationId, Outcome, PageRequest,
    PartyKind, PaymentId, PositionKind, PriceView, PricingBackend, PricingMode, QuoteBackend,
    QuoteDecision, QuoteItemInput, RateChoice, RateInput, RealizedCause, RefundId, Result,
    Reversal, SettlementId, SettlementState, SettlementView, SummaryQuery, UnitKind, UserConfirmed,
    ValuationPosition, ValuationQuery, VoidDocument, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

// The oracle. This crate has no JSON dependency, and the file holds only
// objects, arrays, whole numbers and strings without escapes.

const ORACLE: &str = include_str!("../../../tests/fixtures/financial/mc01.json");

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Flag(bool),
    Text(String),
    List(Vec<Json>),
    Map(BTreeMap<String, Json>),
}

impl Json {
    fn parse(text: &str) -> Self {
        Self::value(&mut text.chars().peekable())
    }

    fn value(input: &mut Peekable<Chars<'_>>) -> Self {
        match Self::token(input) {
            '"' => Self::Text(Self::string(input)),
            '[' => {
                let mut items = Vec::new();
                while !Self::closes(input, ']') {
                    items.push(Self::value(input));
                }
                Self::List(items)
            }
            '{' => {
                let mut entries = BTreeMap::new();
                while !Self::closes(input, '}') {
                    assert_eq!(Self::token(input), '"', "a key");
                    let key = Self::string(input);
                    entries.insert(key, Self::value(input));
                }
                Self::Map(entries)
            }
            first @ ('t' | 'f') => {
                while input.next_if(char::is_ascii_alphabetic).is_some() {}
                Self::Flag(first == 't')
            }
            first @ '0'..='9' => {
                let mut number = String::from(first);
                while let Some(digit) = input.next_if(char::is_ascii_digit) {
                    number.push(digit);
                }
                Self::Text(number)
            }
            other => panic!("unexpected {other} in the oracle"),
        }
    }

    /// The next character that is neither blank nor a separator.
    fn token(input: &mut Peekable<Chars<'_>>) -> char {
        Self::skip(input);
        input.next().expect("a complete oracle")
    }

    fn skip(input: &mut Peekable<Chars<'_>>) {
        while input
            .next_if(|c| c.is_whitespace() || *c == ',' || *c == ':')
            .is_some()
        {}
    }

    fn closes(input: &mut Peekable<Chars<'_>>, end: char) -> bool {
        Self::skip(input);
        input.next_if_eq(&end).is_some()
    }

    fn string(input: &mut Peekable<Chars<'_>>) -> String {
        let text: String = input.by_ref().take_while(|c| *c != '"').collect();
        assert!(!text.contains('\\'), "no escapes in the oracle");
        text
    }

    fn at(&self, key: &str) -> &Json {
        match self {
            Self::Map(entries) => entries.get(key).unwrap_or_else(|| panic!("no {key}")),
            other => panic!("{key} asked of {other:?}"),
        }
    }

    fn text(&self) -> &str {
        match self {
            Self::Text(text) => text,
            other => panic!("not a string: {other:?}"),
        }
    }

    fn list(&self) -> &[Json] {
        match self {
            Self::List(items) => items,
            other => panic!("not a list: {other:?}"),
        }
    }
}

fn oracle() -> Json {
    Json::parse(&ORACLE.replace("2027", "2026"))
        .at("MC-01")
        .clone()
}

fn text(value: impl Into<String>) -> Json {
    Json::Text(value.into())
}

fn texts<T: Into<String>>(values: impl IntoIterator<Item = T>) -> Json {
    Json::List(values.into_iter().map(text).collect())
}

fn object<const N: usize>(entries: [(&str, Json); N]) -> Json {
    Json::Map(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn money(amount: &Amount) -> Json {
    text(amount.amount.clone())
}

fn known(value: &Availability<Amount>) -> String {
    match value {
        Availability::Available(amount) => amount.amount.clone(),
        Availability::Unavailable(reason) => panic!("unavailable: {reason:?}"),
    }
}

fn figure(value: &Availability<Amount>) -> Json {
    text(known(value))
}

fn date(value: Option<CivilDate>) -> Json {
    text(value.expect("a date").to_string())
}

fn minor(amount: &str) -> i64 {
    amount.replace('.', "").parse().unwrap()
}

/// What a reversal took back from a leg: its effective share less the posted
/// one, in a currency of two decimals.
fn taken_back(settlement: &SettlementView, role: LegRole) -> Json {
    let value = minor(&effective_share(settlement, role)) - minor(&posted_share(settlement, role));
    let sign = if value < 0 { "-" } else { "" };
    let (units, cents) = (value.abs() / 100, value.abs() % 100);
    text(format!("{sign}{units}.{cents:02}"))
}

fn settlement_code(state: Option<SettlementState>) -> Json {
    text(match state.expect("an issued invoice") {
        SettlementState::Open => "open",
        SettlementState::PartiallySettled => "partially_settled",
        SettlementState::Settled => "settled",
    })
}

// Operations.

const COMPLETED_AT: &str = "2025-12-15T09:00";

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn applied<T: std::fmt::Debug>(outcome: Result<Outcome<T>>) -> T {
    match outcome {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

/// Plans, then confirms what the plan showed.
fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    applied(run(Execution::Confirm(plan.token)))
}

fn owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn client(gui: &GuiBackend, input: &Json) -> ClientId {
    let client = NewClient {
        kind: PartyKind::Client,
        name: input.at("name").text().into(),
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
        currency: Some(input.at("currency").text().into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: Some(input.at("payment_terms_days").text().parse().unwrap()),
    };
    gui.create_client(&client, None).unwrap().id
}

/// One quote line per job of the oracle. A job stated as a quantity is priced
/// from a catalogue price, which is returned so that MC-03 can change it.
fn quote_items(
    gui: &GuiBackend,
    currency: &str,
    jobs: &[Json],
) -> (Vec<QuoteItemInput>, PriceView) {
    let group = NewServiceGroup {
        parent: None,
        name: "Synthetic group".into(),
    };
    let group = gui.create_service_group(&group, None).unwrap().id;
    let service = NewService {
        group,
        name: "Synthetic service".into(),
        service_type: "translation".into(),
        source_language: None,
        target_language: None,
    };
    let service = gui.create_service(&service, None).unwrap().id;
    let unit = NewUnit {
        kind: UnitKind::Words,
        name: "Synthetic words".into(),
    };
    let unit = applied(gui.create_unit(&unit, None, owner())).id;
    let mut price = None;
    let items = jobs
        .iter()
        .map(|job| {
            let by_unit = matches!(job, Json::Map(fields) if fields.contains_key("quantity"));
            let pricing = if by_unit {
                let new = NewPrice {
                    client: None,
                    service,
                    unit,
                    currency: currency.into(),
                    unit_price: job.at("rate").text().into(),
                };
                price = Some(applied(gui.create_price(&new, None, owner())));
                ItemPricing {
                    mode: PricingMode::PerUnit,
                    unit: Some(unit),
                    quantity: Some(job.at("quantity").text().into()),
                    conversion: None,
                    rate: RateChoice::Resolve,
                }
            } else {
                ItemPricing {
                    mode: PricingMode::Flat,
                    unit: None,
                    quantity: None,
                    conversion: None,
                    rate: RateChoice::Manual(job.at("amount").text().into()),
                }
            };
            QuoteItemInput {
                id: None,
                name: format!("Synthetic {}", job.at("ref").text()),
                service_group: by_unit.then_some(group),
                service: by_unit.then_some(service),
                pricing: Some(pricing),
                notes: None,
            }
        })
        .collect();
    (items, price.expect("a job priced by unit"))
}

fn component(input: &Json) -> ComponentInput {
    let kind = match input.at("kind").text() {
        "discount" => ComponentKind::Discount,
        "tax" => ComponentKind::Tax,
        other => panic!("unmapped component kind {other}"),
    };
    ComponentInput {
        kind,
        label: input.at("label").text().into(),
        value: ComponentValue::Percent(input.at("percent").text().into()),
        taxable: false,
    }
}

fn entered_rate(rate: &str, on: &str) -> RateInput {
    RateInput {
        rate: rate.into(),
        rate_on: day(on),
        catalogue_rate: None,
    }
}

fn allocation(document: DocumentTarget, amount: &str) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: amount.into(),
        cash_amount: None,
        effective_on: None,
    }
}

fn leg_record(settlement: &SettlementView, role: LegRole) -> String {
    let leg = settlement.legs.iter().find(|leg| leg.role == role);
    leg.expect("a leg of that role").record.id.to_string()
}

fn posted_share(settlement: &SettlementView, role: LegRole) -> String {
    let leg = settlement.legs.iter().find(|leg| leg.role == role);
    known(&leg.expect("a leg of that role").posted_share)
}

fn effective_share(settlement: &SettlementView, role: LegRole) -> String {
    let leg = settlement.legs.iter().find(|leg| leg.role == role);
    known(&leg.expect("a leg of that role").effective_share)
}

fn balance_figures(gui: &GuiBackend, id: InvoiceId) -> (Json, Json) {
    let balance = gui.invoice(id).unwrap().balance.expect("a balance");
    (
        money(&balance.outstanding),
        money(&balance.historical_base_remaining),
    )
}

// The run.

/// What MC-01 left behind.
struct Run {
    /// Oracle reference to record id: quote, jobs, documents, movements, rate.
    ids: BTreeMap<String, String>,
    invoices: BTreeMap<String, InvoiceId>,
    credit: Option<CreditNoteId>,
    payments: BTreeMap<String, PaymentId>,
    refund: Option<RefundId>,
    /// The catalogue price the job stated as a quantity was quoted at.
    price: Option<PriceView>,
    valuation_rate: Option<ExchangeRateView>,
    /// Settlement id to the step that posted it and the document it settled.
    settlements: BTreeMap<SettlementId, (&'static str, String)>,
    /// What the operations answered, under the oracle's step ids.
    observed: BTreeMap<String, Json>,
}

impl Run {
    fn id(&self, name: &str) -> String {
        self.ids[name].clone()
    }

    /// The record id of the settlement `step` posted on `document`.
    fn settlement(&self, step: &str, document: &str) -> String {
        let found = self
            .settlements
            .iter()
            .find(|(_, (by, on))| *by == step && on == document);
        found.expect("a posted settlement").0.0.to_string()
    }
}

/// The script's steps by id.
fn steps(case: &Json) -> BTreeMap<&str, &Json> {
    let steps = case.at("inputs").at("steps").list().iter();
    steps.map(|step| (step.at("id").text(), step)).collect()
}

struct Script<'a> {
    gui: &'a GuiBackend,
    client: ClientId,
    currency: String,
    jobs: BTreeMap<String, JobId>,
    run: Run,
}

impl Script<'_> {
    fn observe(&mut self, step: &str, value: Json) {
        self.run.observed.insert(step.to_owned(), value);
    }

    fn remember(&mut self, name: &str, id: impl ToString) {
        self.run.ids.insert(name.to_owned(), id.to_string());
    }

    fn invoice(&self, name: &str) -> InvoiceDetail {
        self.gui.invoice(self.run.invoices[name]).unwrap()
    }

    fn keep(&mut self, name: &str, invoice: &InvoiceDetail) {
        self.run.invoices.insert(name.to_owned(), invoice.id);
        self.remember(name, invoice.id.0);
    }

    fn issue(&self, draft: &InvoiceDetail, step: &Json) -> InvoiceDetail {
        let on = step.at("issue_on").text();
        let request = IssueInvoice {
            document: profile::issuing::options(),
            issue_on: day(on),
            due_on: None,
            rate: Some(entered_rate(step.at("rate").text(), on)),
        };
        confirmed(|ex| {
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

    fn draft_and_issue(&mut self, step: &Json) -> InvoiceDetail {
        let jobs = step.at("jobs").list().iter();
        let draft = NewInvoiceDraft {
            client: self.client,
            currency: self.currency.clone(),
            jobs: jobs.map(|name| self.jobs[name.text()]).collect(),
            components: step.at("components").list().iter().map(component).collect(),
            notes: None,
            due_on: None,
        };
        let draft = self.gui.create_invoice_draft(&draft, None).unwrap();
        let invoice = self.issue(&draft, step);
        self.keep(step.at("ref").text(), &invoice);
        invoice
    }

    /// Quote, acceptance, conversion and completion.
    fn accept(&mut self, quote_input: &Json) {
        let items = quote_input.at("jobs").list();
        let (items_in, price) = quote_items(self.gui, &self.currency, items);
        self.run.price = Some(price);
        let quote = NewQuote {
            client: self.client,
            contact: None,
            title: "Synthetic quote".into(),
            currency: None,
            requested_on: None,
            answered_on: None,
            notes: None,
            items: items_in,
        };
        let quote = self.gui.create_quote(&quote, None).unwrap();
        let accepted = self
            .gui
            .decide_quote(quote.id, quote.revision, QuoteDecision::Accept)
            .unwrap();
        let conversion = self
            .gui
            .convert_quote(
                quote.id,
                accepted.revision,
                ConversionTarget::Independent,
                None,
            )
            .unwrap();
        self.remember("quote", quote.id.0);
        let at = CivilDateTime::parse(COMPLETED_AT).unwrap();
        for (item, id) in items.iter().zip(conversion.jobs) {
            let job = self.gui.job(id).unwrap();
            assert_eq!(job.pricing.total.amount, item.at("amount").text());
            self.gui.complete_job(id, job.revision, at).unwrap();
            let name = item.at("ref").text();
            self.jobs.insert(name.to_owned(), id);
            self.remember(name, id.0);
        }
        let eligible = self.eligible_jobs();
        self.observe(
            "accept",
            object([("eligible_jobs", object([("jobs", eligible)]))]),
        );
    }

    fn eligible_jobs(&self) -> Json {
        let rows = self
            .gui
            .billable_jobs(&BillableQuery::default(), &PageRequest::default())
            .unwrap()
            .rows;
        let eligible = self
            .jobs
            .iter()
            .filter(|(_, id)| rows.iter().any(|row| row.job == **id && row.eligible));
        texts(eligible.map(|(name, _)| name.clone()))
    }

    fn issue_a(&mut self, step: &Json) {
        let invoice = self.draft_and_issue(step);
        let totals = &invoice.totals;
        let discount = totals
            .components
            .iter()
            .find(|component| component.kind == ComponentKindView::Discount)
            .expect("the discount");
        let observed = object([
            ("number", text(invoice.number.clone().unwrap())),
            ("lines_total", money(&totals.lines_total)),
            ("discount", money(&discount.amount)),
            ("net", money(&totals.net)),
            ("tax_total", money(&totals.tax_total)),
            ("total", money(&totals.total)),
            ("base_total", money(invoice.base_total.as_ref().unwrap())),
            ("due_on", date(invoice.due_on)),
        ]);
        self.observe("issue_a", observed);
    }

    fn issue_b(&mut self, step: &Json) {
        let invoice = self.draft_and_issue(step);
        let observed = object([
            ("number", text(invoice.number.clone().unwrap())),
            ("lines_total", money(&invoice.totals.lines_total)),
            ("total", money(&invoice.totals.total)),
            ("base_total", money(invoice.base_total.as_ref().unwrap())),
            ("due_on", date(invoice.due_on)),
        ]);
        self.observe("issue_b", observed);
    }

    /// Records the receipt of `step` with its fee and allocations.
    fn pay(&mut self, id: &'static str, step: &Json) -> CashView {
        let on = step.at("date").text();
        let allocations: Vec<_> = step.at("allocations").list().to_vec();
        let fee = match step {
            Json::Map(fields) => fields.get("fee"),
            _ => None,
        };
        let movement = NewCashMovement {
            client: self.client,
            currency: step.at("currency").text().into(),
            date: day(on),
            amounts: CashAmounts::Gross(step.at("gross").text().into()),
            rate: Some(entered_rate(step.at("rate").text(), on)),
            fee: fee.map(|fee| FeeInput {
                currency: fee.at("currency").text().into(),
                amount: fee.at("amount").text().into(),
                rate: Some(entered_rate(fee.at("rate").text(), on)),
                fee_on: day(on),
            }),
            method: None,
            reference: None,
            notes: None,
            allocations: allocations
                .iter()
                .map(|entry| {
                    let invoice = self.run.invoices[entry.at("invoice").text()];
                    allocation(DocumentTarget::Invoice(invoice), entry.at("amount").text())
                })
                .collect(),
        };
        let payment = confirmed(|ex| self.gui.record_payment(&movement, None, ex));
        let reference = step.at("ref").text();
        self.run
            .payments
            .insert(reference.to_owned(), PaymentId(payment.row.id.id));
        self.remember(reference, payment.row.id.id);
        for entry in &allocations {
            let name = entry.at("invoice").text();
            let settlement = self.settlement_of(&payment.settlements, name);
            let posted = (id, name.to_owned());
            self.run.settlements.insert(settlement.id.unwrap(), posted);
        }
        payment
    }

    fn settlement_of<'s>(&self, among: &'s [SettlementView], name: &str) -> &'s SettlementView {
        let document = self.run.id(name);
        let found = among
            .iter()
            .find(|settlement| leg_record(settlement, LegRole::Target) == document);
        found.expect("a settlement of the document")
    }

    fn settled(&self, payment: &CashView, name: &str) -> Json {
        let settlement = self.settlement_of(&payment.settlements, name);
        let (outstanding, remaining) = balance_figures(self.gui, self.run.invoices[name]);
        object([
            (
                "invoice_share",
                text(posted_share(settlement, LegRole::Target)),
            ),
            (
                "payment_share",
                text(posted_share(settlement, LegRole::Source)),
            ),
            ("realized_fx", figure(&settlement.posted_difference)),
            ("outstanding", outstanding),
            ("historical_base_remaining", remaining),
        ])
    }

    fn pay_1(&mut self, step: &Json) {
        let payment = self.pay("pay_1", step);
        let fee = payment.fee.as_ref().expect("the bank fee");
        let observed = object([
            ("base_gross", figure(&payment.base_gross)),
            ("fee", money(&fee.amount)),
            ("fee_base", money(&fee.base)),
            ("net", figure(&payment.row.net)),
            ("unallocated", money(&payment.row.unallocated)),
            ("A", self.settled(&payment, "A")),
            ("B", self.settled(&payment, "B")),
        ]);
        self.observe("pay_1", observed);
    }

    fn pay_2(&mut self, step: &Json) {
        let payment = self.pay("pay_2", step);
        let observed = object([
            ("base_gross", figure(&payment.base_gross)),
            ("unallocated", money(&payment.row.unallocated)),
            ("A", self.settled(&payment, "A")),
        ]);
        self.observe("pay_2", observed);
    }

    fn credit(&mut self, step: &Json) {
        let invoice = self.invoice(step.at("invoice").text());
        let lines = step.at("lines").list().iter().map(|entry| {
            let job = self.jobs[entry.at("ref").text()];
            let line = invoice.lines.iter().find(|line| line.job == job);
            CreditLineInput {
                invoice_line: line.expect("a line of the job").id,
                amount: entry.at("amount").text().into(),
            }
        });
        let draft = NewCreditNoteDraft {
            invoice: invoice.id,
            scope: CreditScope::Lines(lines.collect()),
            notes: None,
        };
        let draft = self.gui.create_credit_note_draft(&draft, None).unwrap();
        let id = CreditNoteId(draft.row.id.id);
        let request = IssueCreditNote {
            document: profile::issuing::options(),
            issue_on: day(step.at("issue_on").text()),
        };
        let note = confirmed(|ex| {
            self.gui.issue_credit_note(
                id,
                draft.row.revision,
                &request,
                None,
                ex,
                &wl_backend_api::CancelToken::default(),
            )
        });
        self.run.credit = Some(id);
        self.remember("CN", id.0);
        let reduction = note.reduction_settlement.as_ref().expect("a reduction");
        let reduction = self.gui.settlement(SettlementId(reduction.id)).unwrap();
        let posted = ("credit", "A".to_owned());
        self.run.settlements.insert(reduction.id.unwrap(), posted);
        let after = self.invoice("A");
        let balance = after.balance.as_ref().unwrap();
        let observed = object([
            ("number", text(note.number.clone().unwrap())),
            ("net", money(&note.totals.net)),
            ("tax_total", money(&note.totals.tax_total)),
            ("total", money(&note.totals.total)),
            ("base_total", money(note.base_total.as_ref().unwrap())),
            ("reduction", money(note.row.reduction.as_ref().unwrap())),
            ("refundable", money(note.row.refundable.as_ref().unwrap())),
            (
                "reduction_invoice_share",
                text(posted_share(&reduction, LegRole::Target)),
            ),
            (
                "reduction_credit_share",
                text(posted_share(&reduction, LegRole::Source)),
            ),
            ("rounding_residual", figure(&reduction.posted_difference)),
            ("unrefunded", money(note.row.unrefunded.as_ref().unwrap())),
            (
                "A",
                object([
                    ("outstanding", money(&balance.outstanding)),
                    (
                        "historical_base_remaining",
                        money(&balance.historical_base_remaining),
                    ),
                    ("settlement", settlement_code(after.settlement)),
                    ("paid", money(&balance.paid)),
                    ("credited_reduction", money(&balance.credited_reduction)),
                    ("refundable_credit", money(&balance.refundable_credit)),
                ]),
            ),
        ]);
        self.observe("credit", observed);
    }

    fn refund(&mut self, step: &Json) {
        let on = step.at("date").text();
        let allocations = step.at("allocations").list().iter().map(|entry| {
            let target = DocumentTarget::CreditNote(self.credit_id());
            allocation(target, entry.at("amount").text())
        });
        let movement = NewCashMovement {
            client: self.client,
            currency: step.at("currency").text().into(),
            date: day(on),
            amounts: CashAmounts::Gross(step.at("gross").text().into()),
            rate: Some(entered_rate(step.at("rate").text(), on)),
            fee: None,
            method: None,
            reference: None,
            notes: None,
            allocations: allocations.collect(),
        };
        let refund = confirmed(|ex| self.gui.record_refund(&movement, None, ex));
        self.run.refund = Some(RefundId(refund.row.id.id));
        self.remember("R1", refund.row.id.id);
        let settlement = &refund.settlements[0];
        let posted = ("refund", "CN".to_owned());
        self.run.settlements.insert(settlement.id.unwrap(), posted);
        let note = self.gui.credit_note(self.credit_id()).unwrap();
        let account = self.account(day(on));
        let observed = object([
            ("base_gross", figure(&refund.base_gross)),
            (
                "credit_share",
                text(posted_share(settlement, LegRole::Target)),
            ),
            ("realized_fx", figure(&settlement.posted_difference)),
            ("unrefunded", money(note.row.unrefunded.as_ref().unwrap())),
            (
                "credit_base_remaining",
                money(&account.balances[0].base_unrefunded_credit),
            ),
        ]);
        self.observe("refund", observed);
    }

    fn reverse_b(&mut self, step: &Json) {
        let name = step.at("invoice").text();
        let id: SettlementId = *self
            .run
            .settlements
            .iter()
            .find(|(_, (by, on))| *by == "pay_1" && on == name)
            .expect("the settlement of P1")
            .0;
        let before = self.invoice(name);
        let before_base = before.balance.unwrap().historical_base_remaining;
        let request = Reversal {
            effective_on: day(step.at("date").text()),
            reason: step.at("reason").text().into(),
        };
        let view = confirmed(|ex| {
            self.gui
                .reverse_settlement(id, before.revision, &request, ex)
        });
        let after = self.invoice(name);
        let balance = after.balance.as_ref().unwrap();
        let payment = self.payment(step.at("payment").text());
        let rows = self.realized_rows();
        let reversed: Vec<_> = rows
            .iter()
            .filter(|row| row.cause == RealizedCause::Reversal)
            .collect();
        assert_eq!(reversed.len(), 1, "one reversal row");
        // What the reversal takes back from the two ledgers.
        let observed = object([
            ("invoice_delta", taken_back(&view, LegRole::Target)),
            ("payment_delta", taken_back(&view, LegRole::Source)),
            ("fx_delta", figure(&reversed[0].amount)),
            ("unallocated", money(&payment.row.unallocated)),
            (
                "B",
                object([
                    ("outstanding", money(&balance.outstanding)),
                    (
                        "historical_base_remaining",
                        money(&balance.historical_base_remaining),
                    ),
                    ("settlement", settlement_code(after.settlement)),
                ]),
            ),
        ]);
        assert_ne!(before_base, balance.historical_base_remaining);
        self.observe("reverse_b", observed);
    }

    fn void_b(&mut self, step: &Json) {
        let name = step.at("invoice").text();
        let invoice = self.invoice(name);
        let request = VoidDocument {
            voided_on: day(step.at("date").text()),
            reason: step.at("reason").text().into(),
        };
        let run = |ex| {
            self.gui
                .void_invoice(invoice.id, invoice.revision, &request, ex)
        };
        let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
            panic!("no plan");
        };
        let Some(FinancialPreview::InvoiceVoid(preview)) = plan.financial.map(|boxed| *boxed)
        else {
            panic!("no void preview");
        };
        let voided = applied(run(Execution::Confirm(plan.token)));
        let released = self
            .jobs
            .iter()
            .filter(|(_, id)| preview.released_jobs.contains(id));
        let observed = object([
            (
                "status",
                text(match voided.status {
                    DocumentStatus::Draft => "draft",
                    DocumentStatus::Issued => "issued",
                    DocumentStatus::Void => "void",
                }),
            ),
            ("retained_number", text(voided.number.clone().unwrap())),
            (
                "released_jobs",
                texts(released.map(|(name, _)| name.clone())),
            ),
            ("turnover_removed", money(&preview.turnover_removed)),
            ("base_removed", money(&preview.base_removed)),
        ]);
        self.observe("void_b", observed);
    }

    fn correct_b(&mut self, step: &Json) {
        let original = self.invoice(step.at("invoice").text());
        let draft = self
            .gui
            .correct_invoice(original.id, original.revision, None)
            .unwrap();
        let mut billed: Vec<JobId> = draft.lines.iter().map(|line| line.job).collect();
        let mut stated: Vec<JobId> = step
            .at("jobs")
            .list()
            .iter()
            .map(|name| self.jobs[name.text()])
            .collect();
        billed.sort_by_key(|job| job.0.to_string());
        stated.sort_by_key(|job| job.0.to_string());
        assert_eq!(billed, stated, "the correction holds the released jobs");
        let invoice = self.issue(&draft, step);
        self.keep(step.at("ref").text(), &invoice);
        let observed = object([
            ("number", text(invoice.number.clone().unwrap())),
            ("total", money(&invoice.totals.total)),
            ("base_total", money(invoice.base_total.as_ref().unwrap())),
            ("due_on", date(invoice.due_on)),
        ]);
        self.observe("correct_b", observed);
    }

    fn allocate_c(&mut self, step: &Json) {
        let name = step.at("invoice").text();
        let payment = self.payment(step.at("payment").text());
        let id = PaymentId(payment.row.id.id);
        let target = DocumentTarget::Invoice(self.run.invoices[name]);
        let allocations = [allocation(target, step.at("amount").text())];
        let made = confirmed(|ex| {
            self.gui
                .allocate_payment(id, payment.row.revision, &allocations, None, ex)
        });
        let settlement = &made[0];
        let posted = ("allocate_c", name.to_owned());
        self.run.settlements.insert(settlement.id.unwrap(), posted);
        let after = self.invoice(name);
        let balance = after.balance.as_ref().unwrap();
        let payment = self.payment(step.at("payment").text());
        let observed = object([
            ("effective_on", text(settlement.effective_on.to_string())),
            (
                "invoice_share",
                text(posted_share(settlement, LegRole::Target)),
            ),
            (
                "payment_share",
                text(posted_share(settlement, LegRole::Source)),
            ),
            ("realized_fx", figure(&settlement.posted_difference)),
            ("unallocated", money(&payment.row.unallocated)),
            (
                name,
                object([
                    ("outstanding", money(&balance.outstanding)),
                    (
                        "historical_base_remaining",
                        money(&balance.historical_base_remaining),
                    ),
                    ("settlement", settlement_code(after.settlement)),
                ]),
            ),
        ]);
        self.observe("allocate_c", observed);
    }

    fn credit_id(&self) -> CreditNoteId {
        self.run.credit.expect("the credit note")
    }

    fn payment(&self, name: &str) -> CashView {
        self.gui.payment(self.run.payments[name]).unwrap()
    }

    fn account(&self, as_of: CivilDate) -> wl_backend_api::ClientAccountView {
        let query = AccountQuery {
            client: self.client,
            as_of: Some(as_of),
        };
        self.gui.client_account(&query).unwrap()
    }

    fn realized_rows(&self) -> Vec<wl_backend_api::RealizedFxRow> {
        let query = SummaryQuery {
            from: day("2026-01-01"),
            to: day("2026-12-31"),
            client: None,
        };
        let page = self
            .gui
            .realized_fx(&query, &PageRequest::default())
            .unwrap();
        assert!(page.next.is_none(), "one page");
        page.rows
    }

    fn valuation_rate(&mut self, step: &Json) {
        let rate = NewExchangeRate {
            currency: step.at("currency").text().into(),
            rate: step.at("rate").text().into(),
            rate_on: day(step.at("date").text()),
            note: None,
        };
        let rate = confirmed(|ex| self.gui.add_rate(&rate, None, ex));
        self.remember("rate", rate.id.0);
        self.run.valuation_rate = Some(rate);
    }

    // The end state reads.

    fn read_account(&mut self, reads: &Json) {
        let account = self.account(day(reads.at("as_of").text()));
        assert_eq!(account.balances.len(), 1, "one currency");
        let balance = &account.balances[0];
        let observed = object([
            ("currency", text(balance.currency.clone())),
            ("open_receivable", money(&balance.open_receivable)),
            ("base_open_receivable", money(&balance.base_open_receivable)),
            ("overdue", money(&balance.overdue)),
            ("unallocated_cash", money(&balance.unallocated_cash)),
            ("unrefunded_credit", money(&balance.unrefunded_credit)),
            (
                "base_unrefunded_credit",
                money(&balance.base_unrefunded_credit),
            ),
            ("complete", Json::Flag(account.complete && balance.complete)),
        ]);
        self.observe("account", observed);
    }

    fn read_summary(&mut self, reads: &Json) {
        let query = SummaryQuery {
            from: day(reads.at("from").text()),
            to: day(reads.at("to").text()),
            client: None,
        };
        let summary = self.gui.financial_summary(&query).unwrap();
        let both = |figure_of: &Figure| {
            assert_eq!(figure_of.by_currency.len(), 1, "one currency");
            let native = &figure_of.by_currency[0];
            object([
                ("currency", text(native.currency.clone())),
                ("amount", money(native)),
                ("base", figure(&figure_of.base)),
            ])
        };
        let observed = object([
            ("net_turnover", both(&summary.net_turnover)),
            ("gross_receipts", both(&summary.gross_receipts)),
            ("net_receipts", both(&summary.net_receipts)),
            ("refunds", both(&summary.refunds)),
            ("bank_fees", both(&summary.bank_fees)),
            (
                "non_cash_adjustments",
                object([("base", figure(&summary.non_cash_adjustments.base))]),
            ),
            ("realized_gains", figure(&summary.realized_gains.base)),
            ("realized_losses", figure(&summary.realized_losses.base)),
            ("realized_net", figure(&summary.realized_net.base)),
            (
                "credit_rounding_residual",
                figure(&summary.credit_rounding_residual.base),
            ),
            ("complete", Json::Flag(summary.complete)),
        ]);
        self.observe("summary", observed);
    }

    /// The realized FX rows, in the order of the steps that posted them.
    fn read_realized_fx(&mut self, case: &Json) {
        let order: Vec<&str> = case
            .at("inputs")
            .at("steps")
            .list()
            .iter()
            .map(|step| step.at("id").text())
            .collect();
        let mut rows: Vec<(usize, String, String, String)> = self
            .realized_rows()
            .iter()
            .map(|row| {
                let (posted_by, document) = &self.run.settlements[&row.settlement];
                let by = match row.cause {
                    RealizedCause::Reversal => "reverse_b",
                    _ => posted_by,
                };
                assert_eq!(row.document.id.to_string(), self.run.id(document));
                let at = order.iter().position(|step| *step == by).unwrap();
                (at, document.clone(), by.to_owned(), known(&row.amount))
            })
            .collect();
        rows.sort();
        let rows = rows.into_iter().map(|(_, document, by, amount)| {
            object([
                ("ref", text(by)),
                ("document", text(document)),
                ("amount", text(amount)),
            ])
        });
        let rows = Json::List(rows.collect());
        self.observe("realized_fx_rows", rows);
    }

    fn read_valuation(&mut self, reads: &Json) {
        let view = self
            .gui
            .valuation(&valuation_query(reads.at("as_of").text()))
            .unwrap();
        let position = |kind: PositionKind| {
            let found: Vec<&ValuationPosition> = view
                .positions
                .iter()
                .filter(|position| position.kind == kind)
                .collect();
            assert_eq!(found.len(), 1, "one position of each kind");
            let position = found[0];
            let number = position.record.number.as_deref();
            let names = self.run.invoices.keys().cloned().chain(["CN".to_owned()]);
            let document = names
                .into_iter()
                .find(|name| position.record.id.to_string() == self.run.id(name))
                .unwrap_or_else(|| panic!("unknown position {number:?}"));
            object([
                ("document", text(document)),
                ("native_exposure", money(&position.native_exposure)),
                ("historical_base", money(&position.historical_base)),
                ("current_base", figure(&position.current_base)),
                ("potential", figure(&position.potential)),
            ])
        };
        let totals = &view.totals;
        let observed = object([
            ("receivable", position(PositionKind::Receivable)),
            (
                "refundable_credit",
                position(PositionKind::RefundableCredit),
            ),
            ("total_potential", figure(&totals.potential)),
            ("valued", text(totals.valued.to_string())),
            ("unavailable_count", text(totals.unavailable.to_string())),
            ("complete", Json::Flag(totals.complete)),
        ]);
        self.observe("valuation", observed);
    }
}

fn valuation_query(as_of: &str) -> ValuationQuery {
    ValuationQuery {
        as_of: day(as_of),
        client: None,
        overrides: Vec::new(),
    }
}

/// Runs the whole script of `case` and reads the end state.
fn mc01(gui: &GuiBackend, case: &Json) -> Run {
    let inputs = case.at("inputs");
    let client_input = inputs.at("client");
    let client = client(gui, client_input);
    let steps = steps(case);
    let mut script = Script {
        gui,
        client,
        currency: client_input.at("currency").text().into(),
        jobs: BTreeMap::new(),
        run: Run {
            ids: BTreeMap::new(),
            invoices: BTreeMap::new(),
            credit: None,
            payments: BTreeMap::new(),
            refund: None,
            price: None,
            valuation_rate: None,
            settlements: BTreeMap::new(),
            observed: BTreeMap::new(),
        },
    };
    script.accept(inputs.at("quote"));
    script.issue_a(steps["issue_a"]);
    script.issue_b(steps["issue_b"]);
    script.pay_1(steps["pay_1"]);
    script.pay_2(steps["pay_2"]);
    script.credit(steps["credit"]);
    script.refund(steps["refund"]);
    script.reverse_b(steps["reverse_b"]);
    script.void_b(steps["void_b"]);
    script.correct_b(steps["correct_b"]);
    script.allocate_c(steps["allocate_c"]);
    script.valuation_rate(steps["valuation_rate"]);
    let reads = inputs.at("reads");
    script.read_account(reads);
    script.read_summary(reads);
    script.read_realized_fx(case);
    script.read_valuation(reads);
    script.run
}

// The stored dataset, for what no operation shows.

/// One stored row by column name; an absent value reads as empty.
type Row = BTreeMap<String, String>;

/// The records of an RFC 4180 text.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let (mut records, mut record, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => field.extend(letters.next()),
            '"' => quoted = !quoted,
            ',' if !quoted => record.push(std::mem::take(&mut field)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            other => field.push(other),
        }
    }
    records
}

/// Every table of the active dataset, read through an export of a snapshot.
struct Stored(tempfile::TempDir);

impl Stored {
    fn read(root: &Path) -> Self {
        let active = SqliteProfileCatalog::new(root).active().unwrap().unwrap();
        let out = tempfile::tempdir().unwrap();
        let snapshot = out.path().join("snapshot.sqlite");
        let location = DatasetLocation::new(active.location.directory());
        SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
        SqliteDatasetFiles
            .export(&snapshot, out.path(), SUPPORTED_SCHEMA)
            .unwrap();
        Self(out)
    }

    /// The export of one table, byte for byte.
    fn text(&self, name: &str) -> String {
        let path = self.0.path().join(format!("export/csv/{name}.csv"));
        fs::read_to_string(path).unwrap()
    }

    fn table(&self, name: &str) -> Vec<Row> {
        let mut records = parse_csv(&self.text(name)).into_iter();
        let header = records.next().expect("a header");
        records
            .map(|record| header.iter().cloned().zip(record).collect())
            .collect()
    }
}

// Audit.

/// Whether some audit row of `operation` names the record `id`.
fn audited(rows: &[Row], operation: OperationId, id: &str) -> bool {
    rows.iter()
        .any(|row| row["action"] == operation.code() && row["subject_id"] == id)
}

/// Each step of the script, with the records it wrote or changed. The reduction
/// settlement of the credit note has its own test.
fn affected_records(run: &Run) -> Vec<(OperationId, String)> {
    use OperationId as Op;
    let settled = |step, document| run.settlement(step, document);
    let mut expected = Vec::new();
    let mut name = |operation, ids: &[String]| {
        expected.extend(ids.iter().map(|id| (operation, id.clone())));
    };
    let ids = |names: &[&str]| -> Vec<String> { names.iter().map(|n| run.id(n)).collect() };
    name(Op::QuoteCreate, &ids(&["quote"]));
    name(Op::QuoteDecide, &ids(&["quote"]));
    name(Op::QuoteConvert, &ids(&["quote"]));
    name(Op::JobComplete, &ids(&["J1", "J2", "J3", "J4"]));
    name(Op::InvoiceCreateDraft, &ids(&["A", "B"]));
    name(Op::InvoiceIssue, &ids(&["A", "B", "C"]));
    name(Op::PaymentRecord, &ids(&["P1", "P2", "A", "B"]));
    name(
        Op::PaymentRecord,
        &[
            settled("pay_1", "A"),
            settled("pay_1", "B"),
            settled("pay_2", "A"),
        ],
    );
    name(Op::CreditNoteCreateDraft, &ids(&["CN"]));
    name(Op::CreditNoteIssue, &ids(&["CN", "A"]));
    name(Op::RefundRecord, &ids(&["R1", "CN"]));
    name(Op::RefundRecord, &[settled("refund", "CN")]);
    name(Op::SettlementReverse, &ids(&["B", "P1"]));
    name(Op::SettlementReverse, &[settled("pay_1", "B")]);
    name(Op::InvoiceVoid, &ids(&["B", "J3", "J4"]));
    name(Op::InvoiceCorrect, &ids(&["C"]));
    name(Op::PaymentAllocate, &ids(&["P1", "C"]));
    name(Op::PaymentAllocate, &[settled("allocate_c", "C")]);
    name(Op::FxRateAdd, &ids(&["rate"]));
    expected
}

/// Every column of an audit row comes from a closed set, a time or an
/// identifier, so no amount, name or reason can be in one.
fn assert_identifiers_only(row: &Row) {
    let columns: BTreeSet<&str> = row.keys().map(String::as_str).collect();
    let stated = [
        "action",
        "actor",
        "category",
        "detail_code",
        "occurred_at",
        "outcome",
        "seq",
        "subject_id",
        "subject_kind",
    ];
    assert_eq!(columns, BTreeSet::from(stated), "a new column");
    assert!(
        !row.values().any(|value| value.contains("Synthetic")),
        "{row:?}"
    );
    if row["category"] == "maintenance" {
        return;
    }
    assert_eq!(row["actor"], "gui", "{row:?}");
    assert_eq!(row["outcome"], "succeeded", "{row:?}");
    let action = row["action"].as_str();
    let operation = OperationId::ALL.iter().any(|op| op.code() == action);
    assert!(
        operation || ["code.allocate", "number.allocate"].contains(&action),
        "{row:?}"
    );
    let word = |value: &str| value.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    assert!(word(&row["subject_kind"]), "{row:?}");
    assert!(word(&row["detail_code"]), "{row:?}");
    let id = &row["subject_id"];
    let hex = id.bytes().all(|b| b.is_ascii_hexdigit());
    assert!(
        hex && (id.len() == 32 || action == "code.allocate"),
        "{row:?}"
    );
}

// MC-01.

#[test]
fn fr_07_mc01_every_balance_base_fx_summary_and_number_equals_the_oracle() {
    isolated(
        "fr_07_mc01_every_balance_base_fx_summary_and_number_equals_the_oracle",
        |profile| {
            let case = oracle();

            let run = mc01(&profile.gui, &case);

            let Json::Map(expected) = case.at("expected") else {
                panic!("an expected object");
            };
            for (step, expected) in expected {
                assert_eq!(&run.observed[step], expected, "{step}");
            }
            assert_eq!(run.observed.len(), expected.len());
        },
    );
}

#[test]
fn fr_11_mc01_the_voided_invoice_and_its_correction_link_to_each_other() {
    isolated(
        "fr_11_mc01_the_voided_invoice_and_its_correction_link_to_each_other",
        |profile| {
            let gui = &profile.gui;

            let run = mc01(gui, &oracle());

            let voided = gui.invoice(run.invoices["B"]).unwrap();
            let correction = gui.invoice(run.invoices["C"]).unwrap();
            let corrects = correction.corrects.map(|record| record.id);
            assert_eq!(corrects.map(|id| id.to_string()), Some(run.id("B")));
            let corrected_by: Vec<String> = voided
                .corrected_by
                .iter()
                .map(|record| record.id.to_string())
                .collect();
            assert_eq!(corrected_by, [run.id("C")]);
        },
    );
}

#[test]
fn fr_48_mc01_audit_names_each_step_and_record_and_no_business_text() {
    isolated(
        "fr_48_mc01_audit_names_each_step_and_record_and_no_business_text",
        |profile| {
            let run = mc01(&profile.gui, &oracle());

            let rows = Stored::read(&profile.root).table("audit_event");

            let missing: Vec<_> = affected_records(&run)
                .into_iter()
                .filter(|(operation, id)| !audited(&rows, *operation, id))
                .collect();
            assert_eq!(missing, [], "records without an audit row");
            let numbered: BTreeSet<String> = rows
                .iter()
                .filter(|row| row["action"] == "number.allocate")
                .map(|row| row["subject_id"].clone())
                .collect();
            assert_eq!(numbered.len(), 4, "one number each for A, B, CN and C");
            rows.iter().for_each(assert_identifiers_only);
        },
    );
}

#[test]
fn fr_48_mc01_issuing_a_credit_note_audits_its_reduction_settlement() {
    isolated(
        "fr_48_mc01_issuing_a_credit_note_audits_its_reduction_settlement",
        |profile| {
            let run = mc01(&profile.gui, &oracle());

            let rows = Stored::read(&profile.root).table("audit_event");

            let reduction = run.settlement("credit", "A");
            assert!(
                audited(&rows, OperationId::CreditNoteIssue, &reduction),
                "credit_note.issue wrote settlement {reduction} without an audit row"
            );
        },
    );
}
