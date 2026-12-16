//! FIN-T01 to FIN-T09A through application operations over a local profile.
//! Every input and expected value is read from the hand-written oracle
//! `tests/fixtures/financial/fin_t.json`. Each test compares what the
//! operations return with the whole `expected` object of its id.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{collections::BTreeMap, iter::Peekable, str::Chars};

use profile::isolated;
use wl_backend_api::{
    AdjustmentKind, AllocationInput, Amount, Availability, BillableQuery, CashAmounts, CashView,
    CivilDate, CivilDateTime, ClientId, ComponentInput, ComponentKind, ComponentValue,
    CreditLineInput, CreditNoteId, CreditNoteView, CreditScope, CrmBackend, DocumentStatus,
    DocumentTarget, Execution, FinanceBackend, FinancialSummaryView, InvoiceDetail,
    IssueCreditNote, IssueInvoice, ItemPricing, JobId, NewAdjustment, NewCashMovement, NewClient,
    NewCreditNoteDraft, NewExchangeRate, NewInvoiceDraft, NewJob, NewUnit, Outcome, PageRequest,
    PartyKind, PricingBackend, PricingMode, RateChoice, RateInput, Result, SettlementKindView,
    SettlementState, SummaryQuery, UnavailableReason, UnitId, UnitKind, UserConfirmed,
    VoidDocument, WorkBackend,
};
use wl_backend_local::GuiBackend;

// The oracle. This crate has no JSON dependency, and the file holds only
// objects, arrays, booleans and strings without escapes.

const ORACLE: &str = include_str!("../../../tests/fixtures/financial/fin_t.json");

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

    fn find(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Map(entries) => entries.get(key),
            _ => None,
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

fn case(id: &str) -> Json {
    Json::parse(ORACLE).at(id).clone()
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

fn available(value: &Availability<Amount>) -> Json {
    match value {
        Availability::Available(amount) => money(amount),
        Availability::Unavailable(reason) => panic!("unavailable: {reason:?}"),
    }
}

fn settlement_code(state: Option<SettlementState>) -> Json {
    text(match state.expect("an issued invoice") {
        SettlementState::Open => "open",
        SettlementState::PartiallySettled => "partially_settled",
        SettlementState::Settled => "settled",
    })
}

// Operations.

// Current views count a settlement only from its effective date (ALG-8), so the
// cases that read a balance are dated in the past, whatever dates the oracle
// gives them. No expected value depends on these dates.
const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-10";
const CREDITED_ON: &str = "2026-02-15";
const REFUNDED_ON: &str = "2026-02-20";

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

fn client(gui: &GuiBackend) -> ClientId {
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic".into(),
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
    };
    gui.create_client(&client, None).unwrap().id
}

fn flat(amount: &str) -> ItemPricing {
    ItemPricing {
        mode: PricingMode::Flat,
        unit: None,
        quantity: None,
        conversion: None,
        rate: RateChoice::Manual(amount.into()),
    }
}

/// One unit at `price`, so that the unrounded job amount is `price`.
fn one_unit_at(unit: UnitId, price: &str) -> ItemPricing {
    ItemPricing {
        mode: PricingMode::PerUnit,
        unit: Some(unit),
        quantity: Some("1".into()),
        conversion: None,
        rate: RateChoice::Manual(price.into()),
    }
}

fn completed_job(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    pricing: ItemPricing,
) -> JobId {
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some(currency.into()),
        pricing,
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    job.id
}

fn flat_jobs(gui: &GuiBackend, client: ClientId, currency: &str, amounts: &[Json]) -> Vec<JobId> {
    amounts
        .iter()
        .map(|amount| completed_job(gui, client, currency, flat(amount.text())))
        .collect()
}

fn component(input: &Json) -> ComponentInput {
    let kind = match input.at("kind").text() {
        "discount" => ComponentKind::Discount,
        "tax" => ComponentKind::Tax,
        "expense" => ComponentKind::Expense,
        other => panic!("unmapped component kind {other}"),
    };
    let value = match input.find("percent") {
        Some(percent) => ComponentValue::Percent(percent.text().into()),
        None => ComponentValue::Fixed(input.at("fixed").text().into()),
    };
    ComponentInput {
        kind,
        label: input.at("label").text().into(),
        value,
        taxable: input.find("taxable") == Some(&Json::Flag(true)),
    }
}

/// Drafts and issues an invoice of `jobs`.
fn issued(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    jobs: Vec<JobId>,
    components: Vec<ComponentInput>,
    issue_on: &str,
    rate: Option<&str>,
) -> InvoiceDetail {
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs,
        components,
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(issue_on),
        due_on: None,
        rate: rate.map(|rate| entered_rate(rate, issue_on)),
    };
    confirmed(|ex| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

/// An invoice of one flat job of `total`.
fn issued_total(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    total: &Json,
    rate: Option<&str>,
) -> InvoiceDetail {
    let jobs = flat_jobs(gui, client, currency, std::slice::from_ref(total));
    issued(gui, client, currency, jobs, Vec::new(), ISSUE_ON, rate)
}

fn entered_rate(rate: &str, on: &str) -> RateInput {
    RateInput {
        rate: rate.into(),
        rate_on: day(on),
        catalogue_rate: None,
    }
}

fn allocation(document: DocumentTarget, amount: &Json) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: amount.text().into(),
        cash_amount: None,
        effective_on: None,
    }
}

fn movement(
    client: ClientId,
    money: &Json,
    date: &str,
    rate: Option<&str>,
    allocations: Vec<AllocationInput>,
) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: money.at("currency").text().into(),
        date: day(date),
        amounts: CashAmounts::Gross(money.at("gross").text().into()),
        rate: rate.map(|rate| entered_rate(rate, date)),
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations,
    }
}

fn pay(gui: &GuiBackend, payment: &NewCashMovement) -> CashView {
    confirmed(|ex| gui.record_payment(payment, None, ex))
}

fn summary(gui: &GuiBackend, from: &str, to: &str) -> FinancialSummaryView {
    let query = SummaryQuery {
        from: day(from),
        to: day(to),
        client: None,
    };
    gui.financial_summary(&query).unwrap()
}

fn whole_year(gui: &GuiBackend) -> FinancialSummaryView {
    summary(gui, "2026-01-01", "2026-12-31")
}

// Calculation: FIN-T01 to T04B.

/// Issues the case as one flat job per line with its components, and returns
/// the stored figures under the names the oracle uses.
fn calculated(gui: &GuiBackend, inputs: &Json) -> (InvoiceDetail, BTreeMap<String, Json>) {
    let client = client(gui);
    let currency = inputs.at("currency").text();
    let jobs = flat_jobs(gui, client, currency, inputs.at("lines").list());
    let components = inputs.at("components").list().iter().map(component);
    let invoice = issued(
        gui,
        client,
        currency,
        jobs,
        components.collect(),
        ISSUE_ON,
        None,
    );
    let figures = figures(&invoice);
    (invoice, figures)
}

fn figures(invoice: &InvoiceDetail) -> BTreeMap<String, Json> {
    let totals = &invoice.totals;
    let amounts = totals.components.iter().map(|c| c.amount.amount.clone());
    let bases = totals.components.iter().map(|c| c.basis.amount.clone());
    let lines = invoice.lines.iter().map(|line| line.amount.amount.clone());
    [
        ("lines", texts(lines)),
        ("lines_total", money(&totals.lines_total)),
        ("component_amounts", texts(amounts)),
        ("component_bases", texts(bases)),
        ("net", money(&totals.net)),
        ("tax_basis", money(&totals.tax_basis)),
        ("tax_total", money(&totals.tax_total)),
        ("total", money(&totals.total)),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}

/// The figures the oracle states, out of all those observed.
fn stated(expected: &Json, mut observed: BTreeMap<String, Json>) -> Json {
    let Json::Map(expected) = expected else {
        panic!("an expected object");
    };
    Json::Map(
        expected
            .keys()
            .map(|key| {
                let value = observed.remove(key);
                (key.clone(), value.unwrap_or_else(|| panic!("no {key}")))
            })
            .collect(),
    )
}

fn assert_calculation(test: &str, id: &str) {
    isolated(test, |profile| {
        let case = case(id);
        let expected = case.at("expected");

        let (_, observed) = calculated(&profile.gui, case.at("inputs"));

        assert_eq!(&stated(expected, observed), expected);
    });
}

#[test]
fn fr_fin_15_fin_t01_discounts_share_the_line_subtotal() {
    assert_calculation(
        "fr_fin_15_fin_t01_discounts_share_the_line_subtotal",
        "FIN-T01",
    );
}

#[test]
fn fr_fin_15_fin_t02_taxes_share_the_net_without_compounding() {
    assert_calculation(
        "fr_fin_15_fin_t02_taxes_share_the_net_without_compounding",
        "FIN-T02",
    );
}

#[test]
fn fr_fin_15_fin_t03_non_taxable_expense_is_added_after_tax() {
    assert_calculation(
        "fr_fin_15_fin_t03_non_taxable_expense_is_added_after_tax",
        "FIN-T03",
    );
}

#[test]
fn fr_fin_15_fin_t04_each_job_is_rounded_before_the_sum() {
    isolated(
        "fr_fin_15_fin_t04_each_job_is_rounded_before_the_sum",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T04");
            let (inputs, expected) = (case.at("inputs"), case.at("expected"));
            let new_unit = NewUnit {
                kind: UnitKind::Words,
                name: "Synthetic words".into(),
            };
            let owner = Execution::Owner(UserConfirmed::by_owner());
            let unit = applied(gui.create_unit(&new_unit, None, owner)).id;
            let client = client(gui);
            let currency = inputs.at("currency").text();
            let jobs = inputs.at("unrounded_job_amounts").list().iter();
            let jobs = jobs
                .map(|price| {
                    let pricing = one_unit_at(unit, price.text());
                    completed_job(gui, client, currency, pricing)
                })
                .collect();

            let invoice = issued(gui, client, currency, jobs, Vec::new(), ISSUE_ON, None);

            assert_eq!(&stated(expected, figures(&invoice)), expected);
        },
    );
}

#[test]
fn fr_fin_15_fin_t04b_each_tax_is_rounded_on_its_own() {
    assert_calculation(
        "fr_fin_15_fin_t04b_each_tax_is_rounded_on_its_own",
        "FIN-T04B",
    );
}

// Exchange rates: FIN-T05 and T05B.

#[test]
fn fr_fin_07_fin_t05_a_later_catalogue_rate_leaves_the_invoice_unchanged() {
    isolated(
        "fr_fin_07_fin_t05_a_later_catalogue_rate_leaves_the_invoice_unchanged",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T05");
            let (input, later) = (
                case.at("inputs").at("invoice"),
                case.at("inputs").at("later_catalogue_rate"),
            );
            let client = client(gui);
            let currency = input.at("currency").text();
            let jobs = flat_jobs(
                gui,
                client,
                currency,
                std::slice::from_ref(input.at("total")),
            );
            let invoice = issued(
                gui,
                client,
                currency,
                jobs,
                Vec::new(),
                input.at("issue_on").text(),
                Some(input.at("rate").text()),
            );
            let rate = NewExchangeRate {
                currency: later.at("currency").text().into(),
                rate: later.at("rate").text().into(),
                rate_on: day(later.at("rate_on").text()),
                note: None,
            };
            let before = money(invoice.base_total.as_ref().unwrap());

            confirmed(|ex| gui.add_rate(&rate, None, ex));

            let after = gui.invoice(invoice.id).unwrap();
            let observed = object([
                ("base_total_before", before),
                (
                    "base_total_after",
                    money(after.base_total.as_ref().unwrap()),
                ),
                ("rate_after", text(after.rate.unwrap().rate)),
            ]);
            assert_eq!(&observed, case.at("expected"));
        },
    );
}

#[test]
fn fr_fin_08_fin_t05b_a_payment_at_another_rate_realizes_the_difference() {
    isolated(
        "fr_fin_08_fin_t05b_a_payment_at_another_rate_realizes_the_difference",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T05B");
            let inputs = case.at("inputs");
            let (input, paid) = (inputs.at("invoice"), inputs.at("payment"));
            let client = client(gui);
            let invoice = issued_total(
                gui,
                client,
                input.at("currency").text(),
                input.at("total"),
                Some(input.at("rate").text()),
            );
            let target = DocumentTarget::Invoice(invoice.id);
            let payment = movement(
                client,
                paid,
                PAID_ON,
                Some(paid.at("rate").text()),
                vec![allocation(target, inputs.at("allocation"))],
            );

            let payment = pay(gui, &payment);

            let after = gui.invoice(invoice.id).unwrap();
            let observed = object([
                ("invoice_base", money(after.base_total.as_ref().unwrap())),
                ("payment_base", available(&payment.base_gross)),
                (
                    "realized_fx",
                    available(&payment.settlements[0].posted_difference),
                ),
                ("outstanding", money(&after.balance.unwrap().outstanding)),
                ("settlement", settlement_code(after.settlement)),
            ]);
            assert_eq!(&observed, case.at("expected"));
        },
    );
}

// Settlement: FIN-T06 to T08.

fn balance_of(invoice: &InvoiceDetail) -> Json {
    object([
        (
            "outstanding",
            money(&invoice.balance.as_ref().unwrap().outstanding),
        ),
        ("settlement", settlement_code(invoice.settlement)),
    ])
}

#[test]
fn fr_fin_04_fin_t06_one_payment_settles_one_invoice_and_part_of_another() {
    isolated(
        "fr_fin_04_fin_t06_one_payment_settles_one_invoice_and_part_of_another",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T06");
            let inputs = case.at("inputs");
            let client = client(gui);
            let invoices: BTreeMap<&str, InvoiceDetail> = inputs
                .at("invoices")
                .list()
                .iter()
                .map(|input| {
                    let currency = input.at("currency").text();
                    let invoice = issued_total(gui, client, currency, input.at("total"), None);
                    (input.at("ref").text(), invoice)
                })
                .collect();
            let allocations = inputs.at("allocations").list().iter();
            let allocations = allocations
                .map(|entry| {
                    let invoice = &invoices[entry.at("invoice").text()];
                    allocation(DocumentTarget::Invoice(invoice.id), entry.at("amount"))
                })
                .collect();
            let payment = movement(client, inputs.at("payment"), PAID_ON, None, allocations);

            let payment = pay(gui, &payment);

            let after = |name: &str| balance_of(&gui.invoice(invoices[name].id).unwrap());
            let observed = object([
                ("A", after("A")),
                ("B", after("B")),
                ("unallocated", money(&payment.row.unallocated)),
                ("realized_fx", available(&whole_year(gui).realized_net.base)),
            ]);
            assert_eq!(&observed, case.at("expected"));
        },
    );
}

/// A credit note of `total` on the only line of `invoice`.
fn issued_credit(gui: &GuiBackend, invoice: &InvoiceDetail, total: &Json) -> CreditNoteView {
    let draft = NewCreditNoteDraft {
        invoice: invoice.id,
        scope: CreditScope::Lines(vec![CreditLineInput {
            invoice_line: invoice.lines[0].id,
            amount: total.text().into(),
        }]),
        notes: None,
    };
    let draft = gui.create_credit_note_draft(&draft, None).unwrap();
    let id = credit_id(&draft);
    let request = IssueCreditNote {
        document: profile::issuing::options(),
        issue_on: day(CREDITED_ON),
    };
    confirmed(|ex| {
        gui.issue_credit_note(
            id,
            draft.row.revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

fn credit_id(note: &CreditNoteView) -> CreditNoteId {
    CreditNoteId(note.row.id.id)
}

#[test]
fn fr_fin_05_fin_t07_one_refund_covers_two_credit_notes() {
    isolated(
        "fr_fin_05_fin_t07_one_refund_covers_two_credit_notes",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T07");
            let (inputs, expected) = (case.at("inputs"), case.at("expected"));
            let client = client(gui);
            let mut invoices = BTreeMap::new();
            for input in inputs.at("invoices").list() {
                let currency = input.at("currency").text();
                let invoice = issued_total(gui, client, currency, input.at("total"), None);
                let target = DocumentTarget::Invoice(invoice.id);
                let allocations = vec![allocation(target, input.at("paid"))];
                let paid = object([
                    ("currency", text(currency)),
                    ("gross", text(input.at("paid").text())),
                ]);
                pay(gui, &movement(client, &paid, PAID_ON, None, allocations));
                invoices.insert(input.at("ref").text(), invoice);
            }
            let mut notes = BTreeMap::new();
            for input in inputs.at("credit_notes").list() {
                let invoice = &invoices[input.at("invoice").text()];
                let note = issued_credit(gui, invoice, input.at("total"));
                notes.insert(input.at("ref").text(), note);
            }
            let refund = inputs.at("refund");
            let allocations = refund.at("allocations").list().iter();
            let allocations = allocations
                .map(|entry| {
                    let note = &notes[entry.at("credit_note").text()];
                    let target = DocumentTarget::CreditNote(credit_id(note));
                    allocation(target, entry.at("amount"))
                })
                .collect();
            let refund = movement(client, refund, REFUNDED_ON, None, allocations);

            let refund = confirmed(|ex| gui.record_refund(&refund, None, ex));

            let after = |name: &str| {
                let row = gui.credit_note(credit_id(&notes[name])).unwrap().row;
                object([
                    ("reduction", money(&row.reduction.unwrap())),
                    ("refundable", money(&row.refundable.unwrap())),
                    ("unrefunded", money(&row.unrefunded.unwrap())),
                ])
            };
            let outstanding = |name: &str| {
                let invoice = gui.invoice(invoices[name].id).unwrap();
                money(&invoice.balance.unwrap().outstanding)
            };
            let observed = object([
                ("CN-A", after("CN-A")),
                ("CN-B", after("CN-B")),
                ("refund_unallocated", money(&refund.row.unallocated)),
                ("realized_fx", available(&whole_year(gui).realized_net.base)),
                (
                    "outstanding",
                    object([("A", outstanding("A")), ("B", outstanding("B"))]),
                ),
            ]);
            assert_eq!(&observed, expected);
        },
    );
}

#[test]
fn fr_fin_16_fin_t08_a_write_off_settles_without_counting_as_cash() {
    isolated(
        "fr_fin_16_fin_t08_a_write_off_settles_without_counting_as_cash",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T08");
            let inputs = case.at("inputs");
            let (input, adjustment) = (inputs.at("invoice"), inputs.at("adjustment"));
            let client = client(gui);
            let currency = input.at("currency").text();
            let invoice = issued_total(gui, client, currency, input.at("total"), None);
            let target = DocumentTarget::Invoice(invoice.id);
            let allocations = vec![allocation(target, inputs.at("allocation"))];
            let payment = movement(client, inputs.at("payment"), PAID_ON, None, allocations);
            pay(gui, &payment);
            assert_eq!(adjustment.at("kind").text(), "legacy_phantom");
            let request = NewAdjustment {
                invoice: invoice.id,
                kind: AdjustmentKind::LegacyPhantom,
                amount: adjustment.at("amount").text().into(),
                effective_on: day(PAID_ON),
                reason: adjustment.at("reason").text().into(),
            };

            confirmed(|ex| gui.record_adjustment(&request, None, ex));

            let after = gui.invoice(invoice.id).unwrap();
            let balance = after.balance.as_ref().unwrap();
            let summary = whole_year(gui);
            let observed = object([
                ("outstanding", money(&balance.outstanding)),
                ("settlement", settlement_code(after.settlement)),
                ("paid", money(&balance.paid)),
                ("adjusted", money(&balance.adjusted)),
                ("gross_receipts", available(&summary.gross_receipts.base)),
                ("turnover", available(&summary.net_turnover.base)),
                (
                    "non_cash_adjustments",
                    available(&summary.non_cash_adjustments.base),
                ),
                ("realized_fx", available(&summary.realized_net.base)),
            ]);
            assert_eq!(&observed, case.at("expected"));
        },
    );
}

// Void: FIN-T09A.

#[test]
fn fr_fin_16_a_rounding_adjustment_settles_without_cash_or_exchange_difference() {
    isolated(
        "fr_fin_16_a_rounding_adjustment_settles_without_cash_or_exchange_difference",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let job = completed_job(gui, client, "USD", flat("100.03"));
            let jobs = vec![job];
            let rate = Some("0.92");
            let invoice = issued(gui, client, "USD", jobs, Vec::new(), ISSUE_ON, rate);
            let allocations = vec![AllocationInput {
                document: DocumentTarget::Invoice(invoice.id),
                document_amount: "100.00".into(),
                cash_amount: None,
                effective_on: None,
            }];
            let payment = NewCashMovement {
                client,
                currency: "USD".into(),
                date: day(PAID_ON),
                amounts: CashAmounts::Gross("100.00".into()),
                rate: Some(entered_rate("0.95", PAID_ON)),
                fee: None,
                method: None,
                reference: None,
                notes: None,
                allocations,
            };
            pay(gui, &payment);
            let request = NewAdjustment {
                invoice: invoice.id,
                kind: AdjustmentKind::Rounding,
                amount: "0.03".into(),
                effective_on: day(PAID_ON),
                reason: "Synthetic rounding".into(),
            };

            let settlement = confirmed(|ex| gui.record_adjustment(&request, None, ex));

            let stored = gui.settlement(settlement.id.unwrap()).unwrap();
            assert_eq!(stored.kind, SettlementKindView::Rounding);
            assert_eq!(stored.reason.as_deref(), Some("Synthetic rounding"));
            assert_eq!(
                stored.posted_difference,
                Availability::Unavailable(UnavailableReason::NotApplicable)
            );
            let after = gui.invoice(invoice.id).unwrap();
            assert_eq!(after.settlement, Some(SettlementState::Settled));
            let balance = after.balance.unwrap();
            assert_eq!(balance.outstanding.amount, "0.00");
            assert_eq!(balance.paid.amount, "100.00");
            assert_eq!(balance.adjusted.amount, "0.03");
            let summary = whole_year(gui);
            let figure = |value| match value {
                Availability::Available(Amount { amount, .. }) => amount,
                other => panic!("unavailable: {other:?}"),
            };
            assert_eq!(figure(summary.gross_receipts.base), "95.00");
            assert_eq!(figure(summary.realized_net.base), "3.00");
        },
    );
}

#[test]
fn fr_fin_02_fin_t09a_a_void_keeps_the_number_and_releases_the_jobs() {
    isolated(
        "fr_fin_02_fin_t09a_a_void_keeps_the_number_and_releases_the_jobs",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-T09A");
            let inputs = case.at("inputs");
            let (input, void) = (inputs.at("invoice"), inputs.at("void"));
            let next = inputs.at("next_invoice");
            let client = client(gui);
            let currency = input.at("currency").text();
            let names = input.at("jobs").list().iter().map(Json::text);
            let ids = flat_jobs(gui, client, currency, input.at("lines").list());
            let jobs: BTreeMap<&str, JobId> = names.zip(ids.clone()).collect();
            let issue_on = input.at("issue_on").text();
            let invoice = issued(gui, client, currency, ids, Vec::new(), issue_on, None);
            let request = VoidDocument {
                voided_on: day(void.at("voided_on").text()),
                reason: void.at("reason").text().into(),
            };

            let voided =
                confirmed(|ex| gui.void_invoice(invoice.id, invoice.revision, &request, ex));

            let eligible = gui
                .billable_jobs(&BillableQuery::default(), &PageRequest::default())
                .unwrap()
                .rows;
            let released = jobs
                .iter()
                .filter(|(_, id)| eligible.iter().any(|row| row.job == **id && row.eligible))
                .map(|(name, _)| *name);
            let released = texts(released);
            let turnover = summary(gui, issue_on, void.at("voided_on").text());
            let again = next.at("jobs").list().iter();
            let again = again.map(|name| jobs[name.text()]).collect();
            let next_on = next.at("issue_on").text();
            let reissued = issued(gui, client, currency, again, Vec::new(), next_on, None);
            let observed = object([
                ("total", money(&voided.totals.total)),
                (
                    "status",
                    text(match voided.status {
                        DocumentStatus::Draft => "draft",
                        DocumentStatus::Issued => "issued",
                        DocumentStatus::Void => "void",
                    }),
                ),
                ("retained_number", text(voided.number.unwrap())),
                ("released_jobs", released),
                (
                    "turnover_after_void",
                    available(&turnover.net_turnover.base),
                ),
                ("next_number", text(reissued.number.unwrap())),
            ]);
            assert_eq!(&observed, case.at("expected"));
        },
    );
}
