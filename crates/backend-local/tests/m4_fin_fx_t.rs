//! FIN-FX-T01 to T05 and T07 to T20 through application operations over a local
//! profile. Inputs and expected values are read from the hand-written oracle
//! `tests/fixtures/financial/fin_fx_t.json`; each test compares what the
//! operations return with the whole `expected` object of its id.
//!
//! The oracle dates of T16, T17 and T19 lie in 2027. Current views count a
//! settlement only from its effective date (ALG-8), so every case here is dated
//! in 2026, in the same order. No expected value depends on the dates.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{collections::BTreeMap, iter::Peekable, str::Chars};

use profile::{Profile, isolated};
use wl_backend_api::{
    AdjustmentKind, AllocationInput, Amount, Availability, BackendError, CashAmounts, CashView,
    CivilDate, CivilDateTime, ClientId, ComponentInput, ComponentKind, ComponentValue,
    CreditLineInput, CreditNoteId, CreditNoteView, CreditScope, CrmBackend, DifferenceKind,
    DocumentStatus, DocumentTarget, ExchangeRateId, Execution, ExportFormat, ExportRequest,
    FeeInput, FinanceBackend, FinancialSummaryView, InvoiceDetail, IssueCreditNote, IssueInvoice,
    ItemPricing, JobId, LegRole, LegView, NewAdjustment, NewCashMovement, NewClient,
    NewCreditNoteDraft, NewExchangeRate, NewInvoiceDraft, NewJob, Outcome, PageRequest, PartyKind,
    PositionKind, PricingMode, RateChoice, RateDirection, RateInput, RateSnapshotView, RateSource,
    ReportKind, Result, Reversal, SettlementState, SettlementView, SummaryQuery, UnavailableReason,
    ValuationPosition, ValuationQuery, ValuationView, WorkBackend,
};
use wl_backend_local::GuiBackend;

// The oracle. This crate has no JSON dependency, and the file holds only
// objects, arrays, booleans, counts and strings without escapes.

const ORACLE: &str = include_str!("../../../tests/fixtures/financial/fin_fx_t.json");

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
            first if first.is_ascii_digit() => {
                let mut digits = String::from(first);
                while let Some(digit) = input.next_if(char::is_ascii_digit) {
                    digits.push(digit);
                }
                Self::Text(digits)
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

fn unavailable(reason: UnavailableReason) -> Json {
    let reason = match reason {
        UnavailableReason::NetOnlyMovement => "NetOnlyMovement",
        UnavailableReason::NoValuationRate => "NoValuationRate",
        other => panic!("unmapped reason {other:?}"),
    };
    object([("unavailable", text(reason))])
}

fn figure(value: &Availability<Amount>) -> Json {
    match value {
        Availability::Available(amount) => money(amount),
        Availability::Unavailable(reason) => unavailable(*reason),
    }
}

/// The amount of a figure that must be known.
fn known(value: &Availability<Amount>) -> String {
    match value {
        Availability::Available(amount) => amount.amount.clone(),
        Availability::Unavailable(reason) => panic!("unavailable: {reason:?}"),
    }
}

// Sums of observed amounts, in minor units, for figures no view states.

fn minor(amount: &str) -> i64 {
    amount.replace('.', "").parse().unwrap()
}

fn cents(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.unsigned_abs();
    format!("{sign}{}.{:02}", value / 100, value % 100)
}

fn sum(amounts: impl IntoIterator<Item = String>) -> String {
    cents(amounts.into_iter().map(|amount| minor(&amount)).sum())
}

// Dates. All past, in the order the oracle gives them.

const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-01";
const CREDITED_ON: &str = "2026-02-15";
const REFUNDED_ON: &str = "2026-02-20";
const VALUED_ON: &str = "2026-03-31";
const PAID_LATER_ON: &str = "2026-04-15";
const VALUED_LATER_ON: &str = "2026-04-30";

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

// Operations.

fn applied<T: std::fmt::Debug>(outcome: Result<Outcome<T>>) -> T {
    match outcome {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

/// Plans, then confirms what the plan showed.
fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    match run(Execution::DryRun) {
        Ok(Outcome::Planned(plan)) => applied(run(Execution::Confirm(plan.token))),
        other => panic!("no plan: {other:?}"),
    }
}

/// The reason code a planned operation is refused with.
fn refusal<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> &'static str {
    match run(Execution::DryRun) {
        Err(error @ BackendError::Rule(_)) => error.reason_code().expect("a rule"),
        other => panic!("not refused by a rule: {other:?}"),
    }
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

/// A completed job with the flat amount `amount`.
fn completed_job(gui: &GuiBackend, client: ClientId, currency: &str, amount: &str) -> JobId {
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
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(amount.into()),
        },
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

fn entered_rate(rate: &str, on: &str) -> RateInput {
    RateInput {
        rate: rate.into(),
        rate_on: day(on),
        catalogue_rate: None,
    }
}

fn draft(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    total: &str,
    components: Vec<ComponentInput>,
) -> InvoiceDetail {
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs: vec![completed_job(gui, client, currency, total)],
        components,
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

fn issue_request(rate: Option<&str>) -> IssueInvoice {
    IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: rate.map(|rate| entered_rate(rate, ISSUE_ON)),
    }
}

fn issue(gui: &GuiBackend, draft: &InvoiceDetail, rate: Option<&str>) -> InvoiceDetail {
    let request = issue_request(rate);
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

/// An issued invoice of one flat job of `total`. `rate` is `None` in EUR.
fn invoice(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    total: &str,
    rate: Option<&str>,
) -> InvoiceDetail {
    issue(gui, &draft(gui, client, currency, total, Vec::new()), rate)
}

/// The invoice an oracle input describes.
fn invoice_of(gui: &GuiBackend, client: ClientId, input: &Json) -> InvoiceDetail {
    let rate = input.find("rate").map(Json::text);
    invoice(
        gui,
        client,
        input.at("currency").text(),
        input.at("total").text(),
        rate,
    )
}

fn reload(gui: &GuiBackend, invoice: &InvoiceDetail) -> InvoiceDetail {
    gui.invoice(invoice.id).unwrap()
}

fn base_total(invoice: &InvoiceDetail) -> Json {
    money(invoice.base_total.as_ref().unwrap())
}

fn outstanding(gui: &GuiBackend, invoice: &InvoiceDetail) -> Json {
    money(&reload(gui, invoice).balance.unwrap().outstanding)
}

fn settlement_code(gui: &GuiBackend, invoice: &InvoiceDetail) -> Json {
    let state = reload(gui, invoice).settlement;
    text(match state.expect("an issued invoice") {
        SettlementState::Open => "open",
        SettlementState::PartiallySettled => "partially_settled",
        SettlementState::Settled => "settled",
    })
}

fn allocation(document: DocumentTarget, amount: &str) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: amount.into(),
        cash_amount: None,
        effective_on: None,
    }
}

/// An allocation that states both native amounts.
fn crossed(document: DocumentTarget, document_amount: &str, cash: &str) -> AllocationInput {
    AllocationInput {
        cash_amount: Some(cash.into()),
        ..allocation(document, document_amount)
    }
}

fn to_invoice(invoice: &InvoiceDetail, amount: &str) -> AllocationInput {
    allocation(DocumentTarget::Invoice(invoice.id), amount)
}

fn movement(
    client: ClientId,
    currency: &str,
    gross: &str,
    date: &str,
    rate: Option<&str>,
    allocations: Vec<AllocationInput>,
) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: currency.into(),
        date: day(date),
        amounts: CashAmounts::Gross(gross.into()),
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

fn refund(gui: &GuiBackend, refund: &NewCashMovement) -> CashView {
    confirmed(|ex| gui.record_refund(refund, None, ex))
}

fn allocate(
    gui: &GuiBackend,
    payment: &CashView,
    allocations: &[AllocationInput],
) -> Vec<SettlementView> {
    let id = wl_backend_api::PaymentId(payment.row.id.id);
    let revision = gui.payment(id).unwrap().row.revision;
    confirmed(|ex| gui.allocate_payment(id, revision, allocations, None, ex))
}

fn current_payment(gui: &GuiBackend, payment: &CashView) -> CashView {
    gui.payment(wl_backend_api::PaymentId(payment.row.id.id))
        .unwrap()
}

/// Reverses a settlement of `invoice`.
fn reverse_on(
    gui: &GuiBackend,
    invoice: &InvoiceDetail,
    settlement: &SettlementView,
    on: &str,
) -> SettlementView {
    let request = Reversal {
        effective_on: day(on),
        reason: "Synthetic reversal".into(),
    };
    let id = settlement.id.unwrap();
    let revision = reload(gui, invoice).revision;
    confirmed(|ex| gui.reverse_settlement(id, revision, &request, ex))
}

fn leg(settlement: &SettlementView, role: LegRole) -> &LegView {
    let found = settlement.legs.iter().find(|leg| leg.role == role);
    found.expect("a leg of that role")
}

/// The base share a settlement posted on its document.
fn document_share(settlement: &SettlementView) -> String {
    known(&leg(settlement, LegRole::Target).posted_share)
}

/// The base share a settlement posted on its cash record or credit note.
fn source_share(settlement: &SettlementView) -> String {
    known(&leg(settlement, LegRole::Source).posted_share)
}

fn difference(settlement: &SettlementView) -> String {
    known(&settlement.posted_difference)
}

fn credit_id(note: &CreditNoteView) -> CreditNoteId {
    CreditNoteId(note.row.id.id)
}

/// A credit note of `total` on the only line of `invoice`.
fn credit(gui: &GuiBackend, invoice: &InvoiceDetail, total: &str) -> CreditNoteView {
    let draft = NewCreditNoteDraft {
        invoice: invoice.id,
        scope: CreditScope::Lines(vec![CreditLineInput {
            invoice_line: invoice.lines[0].id,
            amount: total.into(),
        }]),
        notes: None,
    };
    let draft = gui.create_credit_note_draft(&draft, None).unwrap();
    let request = IssueCreditNote {
        document: profile::issuing::options(),
        issue_on: day(CREDITED_ON),
    };
    let (id, revision) = (credit_id(&draft), draft.row.revision);
    confirmed(|ex| {
        gui.issue_credit_note(
            id,
            revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

/// A fully paid invoice, at its own rate so that no FX arises, then credited in
/// full: the whole amount is refundable.
fn refundable_credit(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    total: &str,
    rate: &str,
) -> (InvoiceDetail, CreditNoteView) {
    let invoice = invoice(gui, client, currency, total, Some(rate));
    let allocations = vec![to_invoice(&invoice, total)];
    let payment = movement(client, currency, total, PAID_ON, Some(rate), allocations);
    pay(gui, &payment);
    let note = credit(gui, &invoice, total);
    (invoice, note)
}

fn to_credit(note: &CreditNoteView, amount: &str) -> AllocationInput {
    allocation(DocumentTarget::CreditNote(credit_id(note)), amount)
}

fn unrefunded(gui: &GuiBackend, note: &CreditNoteView) -> Json {
    let row = gui.credit_note(credit_id(note)).unwrap().row;
    money(&row.unrefunded.unwrap())
}

fn summary(gui: &GuiBackend) -> FinancialSummaryView {
    let query = SummaryQuery {
        from: day("2026-01-01"),
        to: day("2026-12-31"),
        client: None,
    };
    gui.financial_summary(&query).unwrap()
}

fn realized_net(gui: &GuiBackend) -> Json {
    figure(&summary(gui).realized_net.base)
}

/// The realized FX rows of the year, as (settlement, movement, amount).
fn realized(gui: &GuiBackend) -> Vec<wl_backend_api::RealizedFxRow> {
    let query = SummaryQuery {
        from: day("2026-01-01"),
        to: day("2026-12-31"),
        client: None,
    };
    let page = gui.realized_fx(&query, &PageRequest::default()).unwrap();
    assert!(page.next.is_none(), "one page");
    page.rows
}

/// Reading realized FX one row a page gives the rows of the whole report, in
/// its order, as the export that reads it at once has them.
fn assert_paging_matches_export(gui: &GuiBackend) {
    let query = SummaryQuery {
        from: day("2026-01-01"),
        to: day("2026-12-31"),
        client: None,
    };
    let mut page = PageRequest {
        limit: Some(1),
        cursor: None,
    };
    let mut paged = Vec::new();
    loop {
        let found = gui.realized_fx(&query, &page).unwrap();
        paged.extend(found.rows.into_iter().map(|row| {
            let settlement = row.settlement.0.to_string();
            (settlement, row.effective_on.to_string(), known(&row.amount))
        }));
        page.cursor = found.next;
        if page.cursor.is_none() {
            break;
        }
    }
    let request = ExportRequest {
        report: ReportKind::RealizedFx(query),
        format: ExportFormat::Csv,
    };
    let csv = gui.export_report(&request).unwrap().content;
    let exported: Vec<_> = csv
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<_> = line.split(',').map(|cell| cell.trim_matches('"')).collect();
            let amount = cells[16].trim_start_matches('\'').to_owned();
            (cells[0].to_owned(), cells[3].to_owned(), amount)
        })
        .collect();
    assert!(!exported.is_empty(), "nothing to compare");
    assert_eq!(paged, exported);
}

fn add_rate(gui: &GuiBackend, currency: &str, rate: &str, on: &str) {
    let rate = exchange_rate(currency, rate, on);
    confirmed(|ex| gui.add_rate(&rate, None, ex));
}

fn exchange_rate(currency: &str, rate: &str, on: &str) -> NewExchangeRate {
    NewExchangeRate {
        currency: currency.into(),
        rate: rate.into(),
        rate_on: day(on),
        note: None,
    }
}

fn valuation(gui: &GuiBackend, as_of: &str) -> ValuationView {
    let query = ValuationQuery {
        as_of: day(as_of),
        client: None,
        overrides: Vec::new(),
    };
    gui.valuation(&query).unwrap()
}

fn position<'a>(
    view: &'a ValuationView,
    record: &str,
    kind: PositionKind,
) -> &'a ValuationPosition {
    let found = view.positions.iter().find(|position| {
        position.kind == kind && position.record.number.as_deref() == Some(record)
    });
    found.unwrap_or_else(|| panic!("no position of {record}"))
}

fn base_position(position: &ValuationPosition) -> Json {
    object([
        ("historical_base", money(&position.historical_base)),
        ("current_base", figure(&position.current_base)),
        ("potential", figure(&position.potential)),
    ])
}

fn number(invoice: &InvoiceDetail) -> &str {
    invoice.number.as_deref().expect("an issued invoice")
}

/// Runs the oracle case `id` over a new profile and compares the whole
/// expected object.
fn acceptance(test: &str, id: &str, run: impl FnOnce(&Profile, &Json) -> Json) {
    isolated(test, |profile| {
        let case = case(id);

        let observed = run(profile, case.at("inputs"));

        assert_eq!(&observed, case.at("expected"));
    });
}

// Payment FX: FIN-FX-T01 to T04.

#[test]
fn fr_fin_08_fin_fx_t01_a_higher_payment_rate_realizes_a_gain() {
    acceptance(
        "fr_fin_08_fin_fx_t01_a_higher_payment_rate_realizes_a_gain",
        "FIN-FX-T01",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoice = invoice_of(gui, client, inputs.at("invoice"));
            let paid = inputs.at("payment");
            let allocations = vec![to_invoice(&invoice, inputs.at("allocation").text())];

            let payment = pay(
                gui,
                &movement(
                    client,
                    paid.at("currency").text(),
                    paid.at("gross").text(),
                    PAID_ON,
                    Some(paid.at("rate").text()),
                    allocations,
                ),
            );

            let after = reload(gui, &invoice);
            assert_eq!(after.base_total, invoice.base_total, "the snapshot");
            assert_eq!(after.rate, invoice.rate, "the snapshot");
            object([
                ("invoice_base", base_total(&after)),
                ("payment_base", figure(&payment.base_gross)),
                ("realized_fx", text(difference(&payment.settlements[0]))),
                ("outstanding", outstanding(gui, &invoice)),
            ])
        },
    );
}

#[test]
fn fr_fin_08_fin_fx_t02_a_lower_rate_loses_and_an_equal_rate_realizes_nothing() {
    acceptance(
        "fr_fin_08_fin_fx_t02_a_lower_rate_loses_and_an_equal_rate_realizes_nothing",
        "FIN-FX-T02",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let paid = inputs.at("payment");
            let run = |rate: &str| {
                let invoice = invoice_of(gui, client, inputs.at("invoice"));
                let allocations = vec![to_invoice(&invoice, inputs.at("allocation").text())];
                let currency = paid.at("currency").text();
                let gross = paid.at("gross").text();
                let payment = movement(client, currency, gross, PAID_ON, Some(rate), allocations);
                (invoice, pay(gui, &payment))
            };

            let (invoice, payment) = run(paid.at("rate").text());
            let equal = inputs.at("equal_rate_variant").at("payment_rate").text();
            let (_, equal) = run(equal);

            let equal = object([
                ("payment_base", figure(&equal.base_gross)),
                ("realized_fx", text(difference(&equal.settlements[0]))),
            ]);
            object([
                ("invoice_base", base_total(&invoice)),
                ("payment_base", figure(&payment.base_gross)),
                ("realized_fx", text(difference(&payment.settlements[0]))),
                ("outstanding", outstanding(gui, &invoice)),
                ("settlement", settlement_code(gui, &invoice)),
                ("equal_rate_variant", equal),
            ])
        },
    );
}

#[test]
fn fr_fin_08_fin_fx_t03_partial_payments_realize_a_gain_and_a_loss_once_each() {
    acceptance(
        "fr_fin_08_fin_fx_t03_partial_payments_realize_a_gain_and_a_loss_once_each",
        "FIN-FX-T03",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let input = inputs.at("invoice");
            let invoice = invoice_of(gui, client, input);

            let steps = inputs.at("payments").list().iter().map(|paid| {
                let allocations = vec![to_invoice(&invoice, paid.at("allocation").text())];
                let payment = movement(
                    client,
                    input.at("currency").text(),
                    paid.at("gross").text(),
                    PAID_ON,
                    Some(paid.at("rate").text()),
                    allocations,
                );
                let settlement = pay(gui, &payment).settlements.remove(0);
                object([
                    ("invoice_share", text(document_share(&settlement))),
                    ("payment_share", text(source_share(&settlement))),
                    ("realized_fx", text(difference(&settlement))),
                    ("outstanding", outstanding(gui, &invoice)),
                ])
            });
            let steps = Json::List(steps.collect());

            assert_eq!(realized(gui).len(), 2, "each counted once");
            let summary = summary(gui);
            object([
                ("steps", steps),
                ("realized_gains", figure(&summary.realized_gains.base)),
                ("realized_losses", figure(&summary.realized_losses.base)),
                ("fx_net", figure(&summary.realized_net.base)),
                ("settlement", settlement_code(gui, &invoice)),
            ])
        },
    );
}

#[test]
fn fr_fin_08_fin_fx_t04_one_payment_over_two_invoices_realizes_each_difference() {
    acceptance(
        "fr_fin_08_fin_fx_t04_one_payment_over_two_invoices_realizes_each_difference",
        "FIN-FX-T04",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoices: BTreeMap<&str, InvoiceDetail> = inputs
                .at("invoices")
                .list()
                .iter()
                .map(|input| (input.at("ref").text(), invoice_of(gui, client, input)))
                .collect();
            let allocations = inputs.at("allocations").list().iter();
            let allocations = allocations
                .map(|entry| {
                    let invoice = &invoices[entry.at("invoice").text()];
                    to_invoice(invoice, entry.at("amount").text())
                })
                .collect();
            let paid = inputs.at("payment");

            let payment = pay(
                gui,
                &movement(
                    client,
                    paid.at("currency").text(),
                    paid.at("gross").text(),
                    PAID_ON,
                    Some(paid.at("rate").text()),
                    allocations,
                ),
            );

            let settlements = &payment.settlements;
            assert_eq!(realized(gui).len(), 2, "each counted once");
            object([
                (
                    "invoice_shares",
                    texts(settlements.iter().map(document_share)),
                ),
                (
                    "payment_shares",
                    texts(settlements.iter().map(source_share)),
                ),
                ("realized_fx", texts(settlements.iter().map(difference))),
                ("fx_net", realized_net(gui)),
                (
                    "allocated_base_receipt",
                    text(sum(settlements.iter().map(source_share))),
                ),
                ("unallocated", money(&payment.row.unallocated)),
            ])
        },
    );
}

// Conservation and reversal: FIN-FX-T05, T07 and T08.

/// The state FIN-FX-T05 shows after a step: what the settlement posted and
/// where the invoice and the advance stand.
fn after_allocation(
    gui: &GuiBackend,
    invoice: &InvoiceDetail,
    advance: &CashView,
    settlement: &SettlementView,
) -> Json {
    object([
        ("invoice_share", text(document_share(settlement))),
        ("payment_share", text(source_share(settlement))),
        ("realized_fx", text(difference(settlement))),
        ("outstanding", outstanding(gui, invoice)),
        (
            "unallocated",
            money(&current_payment(gui, advance).row.unallocated),
        ),
        ("fx_net", realized_net(gui)),
    ])
}

#[test]
fn fr_fin_07_fin_fx_t05_a_run_with_reversals_and_a_new_rate_conserves_both_sides() {
    acceptance(
        "fr_fin_07_fin_fx_t05_a_run_with_reversals_and_a_new_rate_conserves_both_sides",
        "FIN-FX-T05",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoice = invoice_of(gui, client, inputs.at("invoice"));
            let input = inputs.at("advance");
            let currency = input.at("currency").text();
            let advance = movement(
                client,
                currency,
                input.at("gross").text(),
                PAID_ON,
                Some(input.at("rate").text()),
                Vec::new(),
            );
            let advance = pay(gui, &advance);
            let advance_recorded = object([
                ("base", figure(&advance.base_gross)),
                ("unallocated", money(&advance.row.unallocated)),
                ("realized_fx", realized_net(gui)),
            ]);

            let mut posted: BTreeMap<&str, SettlementView> = BTreeMap::new();
            let mut after_step = BTreeMap::new();
            for step in inputs.at("steps").list() {
                let id = step.at("id").text();
                let state = match step.at("op").text() {
                    "allocate" => {
                        let amount = step.at("amount").text();
                        let mut made = allocate(gui, &advance, &[to_invoice(&invoice, amount)]);
                        let settlement = made.remove(0);
                        let state = after_allocation(gui, &invoice, &advance, &settlement);
                        posted.insert(id, settlement);
                        state
                    }
                    "write_off" => {
                        let request = NewAdjustment {
                            invoice: invoice.id,
                            kind: AdjustmentKind::WriteOff,
                            amount: step.at("amount").text().into(),
                            effective_on: day(PAID_ON),
                            reason: "Synthetic write-off".into(),
                        };
                        let settlement = confirmed(|ex| gui.record_adjustment(&request, None, ex));
                        let advance = current_payment(gui, &advance);
                        let state = object([
                            ("invoice_share", text(document_share(&settlement))),
                            ("outstanding", outstanding(gui, &invoice)),
                            ("unallocated", money(&advance.row.unallocated)),
                            ("fx_net", realized_net(gui)),
                        ]);
                        posted.insert(id, settlement);
                        state
                    }
                    "reverse" => {
                        let reversed = &posted[step.at("ref").text()];
                        let view = reverse_on(gui, &invoice, reversed, PAID_ON);
                        let balance = reload(gui, &invoice).balance.unwrap();
                        let advance = current_payment(gui, &advance);
                        let name = |settlement| {
                            let found = posted.iter().find(|(_, v)| v.id == Some(settlement));
                            *found.expect("a posted settlement").0
                        };
                        let deltas = |role: LegRole| {
                            let own = view.adjustments.iter().filter(|a| a.leg == role);
                            Json::Map(
                                own.map(|a| (name(a.settlement).to_owned(), money(&a.base_delta)))
                                    .collect(),
                            )
                        };
                        // Both legs of a settlement move its difference. A
                        // write-off has none.
                        let not_fx = Availability::Unavailable(UnavailableReason::NotApplicable);
                        let fx = view.adjustments.iter();
                        let fx = fx.filter(|a| a.difference_delta != not_fx);
                        let fx = fx.map(|a| known(&a.difference_delta));
                        object([
                            ("invoice_deltas", deltas(LegRole::Target)),
                            ("payment_deltas", deltas(LegRole::Source)),
                            ("fx_delta", text(sum(fx))),
                            ("outstanding", money(&balance.outstanding)),
                            (
                                "historical_base_remaining",
                                money(&balance.historical_base_remaining),
                            ),
                            ("unallocated", money(&advance.row.unallocated)),
                            ("fx_net", realized_net(gui)),
                        ])
                    }
                    other => panic!("unmapped step {other}"),
                };
                after_step.insert(id.to_owned(), state);
            }

            assert_paging_matches_export(gui);
            let later = inputs.at("later_catalogue_rate");
            let (currency, rate) = (later.at("currency").text(), later.at("rate").text());
            add_rate(gui, currency, rate, VALUED_ON);
            let after = reload(gui, &invoice);
            assert_eq!(after.base_total, invoice.base_total, "the snapshot");
            assert_eq!(after.rate, invoice.rate, "the snapshot");

            let balance = after.balance.clone().unwrap();
            let settled = current_payment(gui, &advance);
            let active = settled.settlements.iter().filter(|s| s.reversal.is_none());
            let shares = active.map(|s| known(&leg(s, LegRole::Source).effective_share));
            let allocated = sum(shares);
            let consumed = cents(
                minor(&after.base_total.as_ref().unwrap().amount)
                    - minor(&balance.historical_base_remaining.amount),
            );
            let fx_net = realized_net(gui);
            // What the ledger of the advance still holds is what allocating all
            // of its open amount would take.
            let open = settled.row.unallocated.amount.clone();
            let sink = self::invoice(gui, client, "USD", &open, Some("0.92"));
            let rest = allocate(gui, &advance, &[to_invoice(&sink, &open)]);
            let final_state = object([
                ("invoice_base", base_total(&after)),
                ("consumed_base", text(consumed)),
                ("payment_base", figure(&settled.base_gross)),
                ("allocated_payment_base", text(allocated)),
                ("unallocated_base", text(source_share(&rest[0]))),
                ("written_off", money(&balance.adjusted)),
                ("fx_net", fx_net),
            ]);
            object([
                ("advance_recorded", advance_recorded),
                ("after_step", Json::Map(after_step)),
                ("final", final_state),
            ])
        },
    );
}

/// The shares the invoice and payment ledgers give when one payment settles the
/// invoice in the stated parts.
fn settle_in_parts(
    gui: &GuiBackend,
    currency: &str,
    total: &str,
    rate: &str,
    parts: &[Json],
) -> (InvoiceDetail, Vec<SettlementView>, Vec<String>) {
    let client = client(gui);
    let invoice = invoice(gui, client, currency, total, Some(rate));
    let advance = movement(client, currency, total, PAID_ON, Some(rate), Vec::new());
    let advance = pay(gui, &advance);
    let mut made = Vec::new();
    let mut remaining = Vec::new();
    for part in parts {
        let allocations = [to_invoice(&invoice, part.text())];
        made.extend(allocate(gui, &advance, &allocations));
        let balance = reload(gui, &invoice).balance.unwrap();
        remaining.push(balance.historical_base_remaining.amount);
    }
    (invoice, made, remaining)
}

/// The shares the credit note and refund ledgers give when one refund pays back
/// a fully refundable credit in the stated parts.
fn refund_in_parts(
    gui: &GuiBackend,
    currency: &str,
    total: &str,
    rate: &str,
    parts: &[Json],
) -> Vec<SettlementView> {
    let client = client(gui);
    let (_, note) = refundable_credit(gui, client, currency, total, rate);
    let request = movement(client, currency, total, REFUNDED_ON, Some(rate), Vec::new());
    let refunded = refund(gui, &request);
    let id = wl_backend_api::RefundId(refunded.row.id.id);
    let mut made = Vec::new();
    for part in parts {
        let allocations = [to_credit(&note, part.text())];
        let revision = gui.refund(id).unwrap().row.revision;
        made.extend(confirmed(|ex| {
            gui.allocate_refund(id, revision, &allocations, None, ex)
        }));
    }
    made
}

#[test]
fn fr_fin_07_fin_fx_t07_cumulative_shares_conserve_on_the_four_ledgers_and_three_scales() {
    acceptance(
        "fr_fin_07_fin_fx_t07_cumulative_shares_conserve_on_the_four_ledgers_and_three_scales",
        "FIN-FX-T07",
        |profile, inputs| {
            let gui = &profile.gui;
            let stated = |input: &Json| {
                (
                    input.at("currency").text().to_owned(),
                    input.at("total").text().to_owned(),
                    input.at("rate").text().to_owned(),
                    input.at("allocations").list().to_vec(),
                )
            };
            let (currency, total, rate, parts) = stated(inputs);
            let kinds = inputs.at("ledger_kinds").list();
            let kinds: Vec<&str> = kinds.iter().map(|k| k.at("kind").text()).collect();
            assert_eq!(kinds, ["invoice", "credit_note", "payment", "refund"]);

            let (invoice, settled, remaining) =
                settle_in_parts(gui, &currency, &total, &rate, &parts);
            let shares: Vec<String> = settled.iter().map(document_share).collect();
            for (index, settlement) in settled.iter().enumerate() {
                let id = settlement.id.unwrap();
                let now = gui.settlement(id).unwrap();
                let now = known(&leg(&now, LegRole::Target).effective_share);
                assert_eq!(now, shares[index], "appending changed no earlier share");
            }
            let refunded = refund_in_parts(gui, &currency, &total, &rate, &parts);
            let other_ledgers = [
                ("payment", settled.iter().map(source_share).collect()),
                ("credit_note", refunded.iter().map(document_share).collect()),
                (
                    "refund",
                    refunded.iter().map(source_share).collect::<Vec<_>>(),
                ),
            ];
            for (kind, observed) in other_ledgers {
                assert_eq!(observed, shares, "{kind} ledger");
            }
            for input in inputs.at("other_scales").list() {
                let (currency, total, rate, parts) = stated(input);
                let (_, settled, left) = settle_in_parts(gui, &currency, &total, &rate, &parts);
                let refunded = refund_in_parts(gui, &currency, &total, &rate, &parts);
                for observed in [
                    settled.iter().map(document_share).collect::<Vec<_>>(),
                    settled.iter().map(source_share).collect(),
                    refunded.iter().map(document_share).collect(),
                    refunded.iter().map(source_share).collect(),
                ] {
                    assert_eq!(observed, shares, "{currency}");
                }
                assert_eq!(left, remaining, "{currency}");
            }

            let cumulative = (1..=shares.len()).map(|end| sum(shares[..end].to_vec()));
            object([
                ("base_total", base_total(&invoice)),
                ("shares", texts(shares.clone())),
                ("cumulative_base", texts(cumulative)),
                ("base_remaining", texts(remaining)),
            ])
        },
    );
}

#[test]
fn fr_fin_02_fin_fx_t08_reversing_the_middle_allocation_adjusts_the_later_share() {
    acceptance(
        "fr_fin_02_fin_fx_t08_reversing_the_middle_allocation_adjusts_the_later_share",
        "FIN-FX-T08",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoice = invoice_of(gui, client, inputs.at("invoice"));
            let paid = inputs.at("payment");
            let advance = movement(
                client,
                paid.at("currency").text(),
                paid.at("gross").text(),
                PAID_ON,
                Some(paid.at("rate").text()),
                Vec::new(),
            );
            let advance = pay(gui, &advance);
            let posted: Vec<SettlementView> = inputs
                .at("allocations")
                .list()
                .iter()
                .map(|part| {
                    let allocations = [to_invoice(&invoice, part.text())];
                    allocate(gui, &advance, &allocations).remove(0)
                })
                .collect();
            let before = object([
                ("invoice_shares", texts(posted.iter().map(document_share))),
                ("payment_shares", texts(posted.iter().map(source_share))),
                ("realized_fx", texts(posted.iter().map(difference))),
                ("fx_net", realized_net(gui)),
            ]);
            let position: usize = inputs.at("reverse_position").text().parse().unwrap();
            let (middle, third) = (&posted[position - 1], &posted[2]);

            let reversal = reverse_on(gui, &invoice, middle, PAID_ON);
            assert_paging_matches_export(gui);

            let adjustment = |of: &SettlementView, role: LegRole| {
                let found = reversal
                    .adjustments
                    .iter()
                    .find(|a| Some(a.settlement) == of.id && a.leg == role);
                found.expect("an adjustment of that leg")
            };
            let deltas = |role: LegRole| {
                object([
                    ("reversed", money(&adjustment(middle, role).base_delta)),
                    ("third", money(&adjustment(third, role).base_delta)),
                ])
            };
            // The difference of a settlement changes by what both of its legs
            // change (ALG-6).
            let fx_delta = |of: &SettlementView| {
                let legs = [LegRole::Target, LegRole::Source];
                let deltas = legs.map(|role| known(&adjustment(of, role).difference_delta));
                text(sum(deltas))
            };
            let current: Vec<SettlementView> = posted
                .iter()
                .map(|s| gui.settlement(s.id.unwrap()).unwrap())
                .collect();
            let effective =
                |role: LegRole| texts(current.iter().map(|s| known(&leg(s, role).effective_share)));
            let linked = &current[2].adjustments;
            assert!(!linked.is_empty(), "before and after stay visible");
            assert_eq!(current[2].posted_difference, third.posted_difference);
            let balance = reload(gui, &invoice).balance.unwrap();
            let paid = current_payment(gui, &advance);
            let active = paid.settlements.iter().filter(|s| s.reversal.is_none());
            let allocated = sum(active.map(|s| known(&leg(s, LegRole::Source).effective_share)));
            let unallocated_base = cents(minor(&known(&paid.base_gross)) - minor(&allocated));
            let after = object([
                ("invoice_shares", effective(LegRole::Target)),
                ("payment_shares", effective(LegRole::Source)),
                ("fx_net", realized_net(gui)),
                ("remaining_native", money(&balance.outstanding)),
                ("remaining_base", money(&balance.historical_base_remaining)),
                ("unallocated", money(&paid.row.unallocated)),
                ("unallocated_base", text(unallocated_base)),
            ]);
            object([
                ("before", before),
                ("invoice_deltas", deltas(LegRole::Target)),
                ("payment_deltas", deltas(LegRole::Source)),
                (
                    "fx_deltas",
                    object([("reversed", fx_delta(middle)), ("third", fx_delta(third))]),
                ),
                ("after", after),
            ])
        },
    );
}

// Exactness: FIN-FX-T09.

fn percentage(kind: ComponentKind, percent: &str) -> ComponentInput {
    ComponentInput {
        kind,
        label: "Synthetic component".into(),
        value: ComponentValue::Percent(percent.into()),
        taxable: false,
    }
}

/// The amount of the component that takes `percent` of `amount`: a tax for a
/// positive result, a discount for a negative one.
fn percent_of(gui: &GuiBackend, currency: &str, amount: &str, percent: &str) -> String {
    let (kind, line) = match amount.strip_prefix('-') {
        Some(line) => (ComponentKind::Discount, line),
        None => (ComponentKind::Tax, amount),
    };
    let components = vec![percentage(kind, percent)];
    let draft = draft(gui, client(gui), currency, line, components);
    draft.totals.components[0].amount.amount.clone()
}

#[test]
fn fr_fin_07_fin_fx_t09_half_ties_round_away_from_zero_and_overflow_writes_nothing() {
    acceptance(
        "fr_fin_07_fin_fx_t09_half_ties_round_away_from_zero_and_overflow_writes_nothing",
        "FIN-FX-T09",
        |profile, inputs| {
            let gui = &profile.gui;
            let percents: Vec<String> = inputs
                .at("percent_of")
                .list()
                .iter()
                .map(|input| {
                    let currency = input.at("currency").text();
                    let amount = input.at("amount").text();
                    percent_of(gui, currency, amount, input.at("percent").text())
                })
                .collect();
            // 10% of 10.05 and of -10.05 are the exact ties 1.005 and -1.005.
            let rounded = percents[..2].to_vec();

            // Posted amounts are positive, so the negative base value is the one
            // reversing the settlement of the whole document takes back.
            let converted = &inputs.at("to_base").list()[0];
            let owner = client(gui);
            let (currency, amount) = (
                converted.at("currency").text(),
                converted.at("amount").text(),
            );
            let rate = converted.at("rate").text();
            let kwd = invoice(gui, owner, currency, amount, Some(rate));
            let allocations = vec![to_invoice(&kwd, amount)];
            let payment = movement(owner, currency, amount, PAID_ON, Some(rate), allocations);
            let paid = pay(gui, &payment);
            let reversal = reverse_on(gui, &kwd, &paid.settlements[0], PAID_ON);
            let taken_back = reversal
                .adjustments
                .iter()
                .find(|a| a.leg == LegRole::Target)
                .expect("the reversed share");
            let to_base = texts([
                kwd.base_total.clone().unwrap().amount,
                taken_back.base_delta.amount.clone(),
            ]);

            let overflow = inputs.at("overflow");
            assert_eq!(overflow.at("amount_minor").text(), i64::MAX.to_string());
            let huge = draft(
                gui,
                client(gui),
                overflow.at("currency").text(),
                "92233720368547758.07",
                Vec::new(),
            );
            let request = issue_request(Some(overflow.at("rate").text()));
            let refused = gui.issue_invoice(
                huge.id,
                huge.revision,
                &request,
                None,
                Execution::DryRun,
                &wl_backend_api::CancelToken::default(),
            );
            assert_eq!(refused.err(), Some(BackendError::ArithmeticOverflow));
            let unwritten = reload(gui, &huge);
            assert_eq!(unwritten.status, DocumentStatus::Draft);
            assert_eq!(unwritten.revision, huge.revision);
            assert_eq!(unwritten.number, None);

            object([
                ("rounded", texts(rounded)),
                ("percent_of", texts(percents)),
                ("to_base", to_base),
                ("overflow", object([("code", text("Overflow"))])),
            ])
        },
    );
}

// Refunds: FIN-FX-T10 to T12.

fn credit_and_refund(gui: &GuiBackend, inputs: &Json) -> Json {
    let client = client(gui);
    let (credited, paid) = (inputs.at("credit"), inputs.at("refund"));
    let currency = credited.at("currency").text();
    let total = credited.at("refundable").text();
    let rate = credited.at("rate").text();
    let (_, note) = refundable_credit(gui, client, currency, total, rate);

    let refunded = refund(
        gui,
        &movement(
            client,
            paid.at("currency").text(),
            paid.at("gross").text(),
            REFUNDED_ON,
            Some(paid.at("rate").text()),
            vec![to_credit(&note, paid.at("gross").text())],
        ),
    );

    object([
        ("credit_base", money(note.base_total.as_ref().unwrap())),
        ("refund_base", figure(&refunded.base_gross)),
        ("realized_fx", text(difference(&refunded.settlements[0]))),
        ("unrefunded", unrefunded(gui, &note)),
    ])
}

#[test]
fn fr_fin_08_fin_fx_t10_a_cheaper_refund_realizes_a_gain() {
    acceptance(
        "fr_fin_08_fin_fx_t10_a_cheaper_refund_realizes_a_gain",
        "FIN-FX-T10",
        |profile, inputs| credit_and_refund(&profile.gui, inputs),
    );
}

#[test]
fn fr_fin_08_fin_fx_t11_a_dearer_refund_realizes_a_loss() {
    acceptance(
        "fr_fin_08_fin_fx_t11_a_dearer_refund_realizes_a_loss",
        "FIN-FX-T11",
        |profile, inputs| credit_and_refund(&profile.gui, inputs),
    );
}

/// The T12 invoice with its payment allocated.
fn partly_paid(gui: &GuiBackend, client: ClientId, inputs: &Json) -> (InvoiceDetail, CashView) {
    let (input, paid) = (inputs.at("invoice"), inputs.at("payment"));
    let invoice = invoice_of(gui, client, input);
    let allocations = vec![to_invoice(&invoice, paid.at("allocation").text())];
    let payment = movement(
        client,
        paid.at("currency").text(),
        paid.at("gross").text(),
        PAID_ON,
        Some(paid.at("rate").text()),
        allocations,
    );
    let payment = pay(gui, &payment);
    (invoice, payment)
}

/// The realized FX of one settlement, over every row it has.
fn realized_of(gui: &GuiBackend, settlement: &SettlementView) -> String {
    let rows = realized(gui).into_iter();
    let own = rows.filter(|row| Some(row.settlement) == settlement.id);
    sum(own.map(|row| known(&row.amount)))
}

fn main_credit(gui: &GuiBackend, inputs: &Json) -> Vec<(&'static str, Json)> {
    let client = client(gui);
    let (invoice, payment) = partly_paid(gui, client, inputs);
    let paid = &payment.settlements[0];
    let note = credit(gui, &invoice, inputs.at("credit_total").text());
    let reduction_id = note.reduction_settlement.as_ref().unwrap().id;
    let reduction = gui
        .settlement(wl_backend_api::SettlementId(reduction_id))
        .unwrap();
    let residual = difference(&reduction);
    assert_eq!(reduction.difference_kind, DifferenceKind::RoundingResidual);
    let mut observed = vec![
        ("invoice_base", base_total(&invoice)),
        ("payment_invoice_share", text(document_share(paid))),
        ("payment_base", figure(&payment.base_gross)),
        ("payment_fx", text(difference(paid))),
        ("reduction", money(note.row.reduction.as_ref().unwrap())),
        ("refundable", money(note.row.refundable.as_ref().unwrap())),
        ("credit_base", money(note.base_total.as_ref().unwrap())),
        ("reduction_invoice_share", text(document_share(&reduction))),
        ("reduction_credit_share", text(source_share(&reduction))),
        ("rounding_residual", text(residual)),
        ("reduction_fx", text(realized_of(gui, &reduction))),
        ("outstanding", outstanding(gui, &invoice)),
    ];

    let refunds: Vec<Json> = inputs
        .at("refunds")
        .list()
        .iter()
        .map(|entry| {
            let gross = entry.at("gross").text();
            let request = movement(
                client,
                "USD",
                gross,
                REFUNDED_ON,
                Some(entry.at("rate").text()),
                vec![to_credit(&note, gross)],
            );
            let refunded = refund(gui, &request);
            let settlement = &refunded.settlements[0];
            object([
                ("refund_base", figure(&refunded.base_gross)),
                ("credit_share", text(document_share(settlement))),
                ("realized_fx", text(difference(settlement))),
            ])
        })
        .collect();

    observed.push(("refunds", Json::List(refunds)));
    observed.push(("unrefunded", unrefunded(gui, &note)));
    observed.push(("payment_fx_after_refunds", text(realized_of(gui, paid))));
    observed
}

fn residual_credit(gui: &GuiBackend, inputs: &Json) -> Json {
    let client = client(gui);
    let (total, rate) = (inputs.at("invoice_total").text(), inputs.at("rate").text());
    let invoice = invoice(gui, client, "USD", total, Some(rate));
    let part = inputs.at("paid").text();
    let allocations = vec![to_invoice(&invoice, part)];
    let payment = movement(client, "USD", part, PAID_ON, Some(rate), allocations);
    let payment = pay(gui, &payment);
    let note = credit(gui, &invoice, inputs.at("credit_total").text());
    let reduction_id = note.reduction_settlement.as_ref().unwrap().id;
    let reduction = gui
        .settlement(wl_backend_api::SettlementId(reduction_id))
        .unwrap();
    object([
        (
            "payment_invoice_share",
            text(document_share(&payment.settlements[0])),
        ),
        ("reduction", money(note.row.reduction.as_ref().unwrap())),
        ("refundable", money(note.row.refundable.as_ref().unwrap())),
        ("credit_base", money(note.base_total.as_ref().unwrap())),
        ("reduction_invoice_share", text(document_share(&reduction))),
        ("reduction_credit_share", text(source_share(&reduction))),
        ("rounding_residual", text(difference(&reduction))),
        ("realized_fx", text(realized_of(gui, &reduction))),
    ])
}

/// One refund over two credit notes of different currencies (EC-33).
fn multi_credit_refund(gui: &GuiBackend, inputs: &Json) -> Json {
    let client = client(gui);
    let notes: BTreeMap<&str, CreditNoteView> = inputs
        .at("credits")
        .list()
        .iter()
        .map(|input| {
            let currency = input.at("currency").text();
            let total = input.at("refundable").text();
            let rate = input.at("rate").text();
            let (_, note) = refundable_credit(gui, client, currency, total, rate);
            (input.at("ref").text(), note)
        })
        .collect();
    let input = inputs.at("refund");
    let entries = input.at("allocations").list();
    let allocations = entries
        .iter()
        .map(|entry| {
            let note = &notes[entry.at("credit_note").text()];
            crossed(
                DocumentTarget::CreditNote(credit_id(note)),
                entry.at("document_amount").text(),
                entry.at("cash_amount").text(),
            )
        })
        .collect();
    let request = movement(
        client,
        input.at("currency").text(),
        input.at("gross").text(),
        REFUNDED_ON,
        None,
        allocations,
    );
    // The payments of both credits are at the invoice rates, so all FX here is
    // the refund's.

    let refunded = refund(gui, &request);

    let settlements = &refunded.settlements;
    let open = entries
        .iter()
        .map(|entry| unrefunded(gui, &notes[entry.at("credit_note").text()]));
    object([
        ("refund_base", figure(&refunded.base_gross)),
        (
            "credit_shares",
            texts(settlements.iter().map(document_share)),
        ),
        ("refund_shares", texts(settlements.iter().map(source_share))),
        ("realized_fx", texts(settlements.iter().map(difference))),
        ("fx_net", realized_net(gui)),
        ("unrefunded", Json::List(open.collect())),
        ("refund_unallocated", money(&refunded.row.unallocated)),
    ])
}

#[test]
fn fr_fin_05_fin_fx_t12_a_credit_splits_and_each_refund_realizes_its_own_fx() {
    isolated(
        "fr_fin_05_fin_fx_t12_a_credit_splits_and_each_refund_realizes_its_own_fx",
        |profile| {
            let case = case("FIN-FX-T12");

            let observed = main_credit(&profile.gui, case.at("inputs"));

            let mut expected = case.at("expected").clone();
            let Json::Map(entries) = &mut expected else {
                panic!("an expected object");
            };
            entries.remove("residual_variant");
            entries.remove("multi_credit_variant");
            let observed = observed.into_iter();
            let observed = observed.map(|(key, value)| (key.to_owned(), value));
            assert_eq!(Json::Map(observed.collect()), expected);
        },
    );
}

#[test]
fn fr_fin_05_fin_fx_t12_the_rounding_residual_of_a_reduction_is_not_fx() {
    isolated(
        "fr_fin_05_fin_fx_t12_the_rounding_residual_of_a_reduction_is_not_fx",
        |profile| {
            let case = case("FIN-FX-T12");

            let observed = residual_credit(&profile.gui, case.at("inputs").at("residual_variant"));

            assert_eq!(&observed, case.at("expected").at("residual_variant"));
        },
    );
}

#[test]
fn fr_fin_05_fin_fx_t12_one_refund_over_credits_in_two_currencies() {
    isolated(
        "fr_fin_05_fin_fx_t12_one_refund_over_credits_in_two_currencies",
        |profile| {
            let case = case("FIN-FX-T12");

            let observed =
                multi_credit_refund(&profile.gui, case.at("inputs").at("multi_credit_variant"));

            assert_eq!(&observed, case.at("expected").at("multi_credit_variant"));
        },
    );
}

#[test]
fn fr_fin_02_fin_fx_t12_a_payment_backing_refundable_credit_cannot_be_reversed() {
    isolated(
        "fr_fin_02_fin_fx_t12_a_payment_backing_refundable_credit_cannot_be_reversed",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-FX-T12");
            let inputs = case.at("inputs");
            let (invoice, payment) = partly_paid(gui, client(gui), inputs);
            credit(gui, &invoice, inputs.at("credit_total").text());
            let id = payment.settlements[0].id.unwrap();
            let revision = reload(gui, &invoice).revision;
            let request = Reversal {
                effective_on: day(REFUNDED_ON),
                reason: "Synthetic reversal".into(),
            };

            let code = refusal(|ex| gui.reverse_settlement(id, revision, &request, ex));

            assert_eq!(code, "CREDIT_DEPENDS_ON_PAYMENT");
        },
    );
}

// Cross-currency: FIN-FX-T13 and T14.

#[test]
fn fr_fin_08_fin_fx_t13_two_native_amounts_give_the_implied_rate_and_the_fx() {
    acceptance(
        "fr_fin_08_fin_fx_t13_two_native_amounts_give_the_implied_rate_and_the_fx",
        "FIN-FX-T13",
        |profile, inputs| {
            let gui = &profile.gui;
            let input = inputs.at("invoice");
            let paid = inputs.at("payment");
            let (currency, gross) = (paid.at("currency").text(), paid.at("gross").text());
            let rate = paid.at("rate").text();
            let receive = |amounts: &Json| {
                let client = client(gui);
                let invoice = invoice_of(gui, client, input);
                let allocations = vec![crossed(
                    DocumentTarget::Invoice(invoice.id),
                    amounts.at("document_amount").text(),
                    amounts.at("cash_amount").text(),
                )];
                let payment = movement(client, currency, gross, PAID_ON, Some(rate), allocations);
                (invoice, pay(gui, &payment))
            };

            let (invoice, payment) = receive(inputs.at("allocation"));
            let (partial_invoice, partial) = receive(inputs.at("partial_variant"));

            let variant = inputs.at("refund_variant");
            let owner = client(gui);
            let (_, note) = refundable_credit(
                gui,
                owner,
                input.at("currency").text(),
                variant.at("refundable").text(),
                variant.at("credit_rate").text(),
            );
            let allocations = vec![crossed(
                DocumentTarget::CreditNote(credit_id(&note)),
                variant.at("document_amount").text(),
                variant.at("cash_amount").text(),
            )];
            let request = movement(
                owner,
                currency,
                variant.at("refund_gross").text(),
                REFUNDED_ON,
                Some(variant.at("refund_rate").text()),
                allocations,
            );
            let refunded = refund(gui, &request);

            let settled = &payment.settlements[0];
            assert_eq!(settled.rates.len(), 2, "both rate snapshots are stored");
            let implied = |s: &SettlementView| text(s.implied_rate.clone().unwrap());
            let back = &refunded.settlements[0];
            let refund_variant = object([
                ("credit_base", money(note.base_total.as_ref().unwrap())),
                ("refund_base", figure(&refunded.base_gross)),
                ("implied_rate", implied(back)),
                ("realized_fx", text(difference(back))),
                ("unrefunded", unrefunded(gui, &note)),
            ]);
            let part = &partial.settlements[0];
            let left = reload(gui, &partial_invoice).balance.unwrap();
            let partial_variant = object([
                ("invoice_share", text(document_share(part))),
                ("payment_share", text(source_share(part))),
                ("implied_rate", implied(part)),
                ("realized_fx", text(difference(part))),
                ("outstanding", money(&left.outstanding)),
                ("unallocated", money(&partial.row.unallocated)),
                (
                    "historical_base_remaining",
                    money(&left.historical_base_remaining),
                ),
            ]);
            object([
                ("invoice_base", base_total(&invoice)),
                ("payment_base", figure(&payment.base_gross)),
                ("implied_rate", implied(settled)),
                ("realized_fx", text(difference(settled))),
                ("outstanding", outstanding(gui, &invoice)),
                ("unallocated", money(&payment.row.unallocated)),
                ("refund_variant", refund_variant),
                ("partial_variant", partial_variant),
            ])
        },
    );
}

#[test]
fn fr_fin_04_fin_fx_t14_one_receipt_over_two_currencies_refuses_excess_and_other_clients() {
    acceptance(
        "fr_fin_04_fin_fx_t14_one_receipt_over_two_currencies_refuses_excess_and_other_clients",
        "FIN-FX-T14",
        |profile, inputs| {
            let gui = &profile.gui;
            let owner = client(gui);
            let mut invoices: BTreeMap<&str, InvoiceDetail> = inputs
                .at("invoices")
                .list()
                .iter()
                .map(|input| (input.at("ref").text(), invoice_of(gui, owner, input)))
                .collect();
            invoices.insert("C", invoice(gui, client(gui), "EUR", "1.00", None));
            let paid = inputs.at("payment");
            let receipt = movement(
                owner,
                paid.at("currency").text(),
                paid.at("gross").text(),
                PAID_ON,
                Some(paid.at("rate").text()),
                Vec::new(),
            );
            let receipt = pay(gui, &receipt);
            let stated = |entry: &Json| {
                let invoice = &invoices[entry.at("invoice").text()];
                crossed(
                    DocumentTarget::Invoice(invoice.id),
                    entry.at("document_amount").text(),
                    entry.at("cash_amount").text(),
                )
            };
            let id = wl_backend_api::PaymentId(receipt.row.id.id);
            let revision = receipt.row.revision;
            let refused = inputs.at("refused_probes").list().iter().map(|probe| {
                let allocations = [stated(probe)];
                let code = refusal(|ex| gui.allocate_payment(id, revision, &allocations, None, ex));
                (
                    probe.at("id").text().to_owned(),
                    object([("code", text(code))]),
                )
            });
            let refused = Json::Map(refused.collect());
            let allocations: Vec<AllocationInput> =
                inputs.at("allocations").list().iter().map(stated).collect();

            let settled = allocate(gui, &receipt, &allocations);

            object([
                ("payment_base", figure(&receipt.base_gross)),
                ("invoice_shares", texts(settled.iter().map(document_share))),
                ("payment_shares", texts(settled.iter().map(source_share))),
                ("realized_fx", texts(settled.iter().map(difference))),
                ("fx_net", realized_net(gui)),
                ("refused", refused),
            ])
        },
    );
}

// Fees and net-only receipts: FIN-FX-T15.

#[test]
fn fr_fin_12_fin_fx_t15_a_bank_fee_stays_apart_from_fx() {
    isolated(
        "fr_fin_12_fin_fx_t15_a_bank_fee_stays_apart_from_fx",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-FX-T15");
            let inputs = case.at("inputs");
            let client = client(gui);
            let invoice = invoice_of(gui, client, inputs.at("invoice"));
            let paid = inputs.at("payment");
            let amounts = inputs.at("allocation");
            let allocations = vec![crossed(
                DocumentTarget::Invoice(invoice.id),
                amounts.at("document_amount").text(),
                amounts.at("cash_amount").text(),
            )];
            let (currency, gross) = (paid.at("currency").text(), paid.at("gross").text());
            let mut request = movement(client, currency, gross, PAID_ON, None, allocations);
            request.fee = Some(FeeInput {
                currency: currency.into(),
                amount: paid.at("fee").text().into(),
                rate: None,
                fee_on: day(PAID_ON),
            });

            let payment = pay(gui, &request);

            let summary = summary(gui);
            let observed = object([
                ("invoice_base", base_total(&invoice)),
                ("gross_base", figure(&payment.base_gross)),
                ("realized_fx", text(difference(&payment.settlements[0]))),
                ("fee", money(&payment.fee.as_ref().unwrap().amount)),
                ("net_receipt", figure(&payment.row.net)),
                ("turnover", figure(&summary.net_turnover.base)),
                ("outstanding", outstanding(gui, &invoice)),
            ]);
            let mut expected = case.at("expected").clone();
            let Json::Map(entries) = &mut expected else {
                panic!("an expected object");
            };
            entries.remove("net_only_variant");
            assert_eq!(observed, expected);
        },
    );
}

#[test]
fn fr_fin_12_fin_fx_t15_a_net_only_receipt_leaves_gross_fee_and_fx_unknown() {
    isolated(
        "fr_fin_12_fin_fx_t15_a_net_only_receipt_leaves_gross_fee_and_fx_unknown",
        |profile| {
            let gui = &profile.gui;
            let case = case("FIN-FX-T15");
            let variant = case.at("inputs").at("net_only_variant");
            let client = client(gui);
            let invoice = invoice_of(gui, client, variant.at("invoice"));
            let net = variant.at("observed_net").text();
            let mut request = movement(client, "EUR", net, PAID_ON, None, Vec::new());
            request.amounts = CashAmounts::NetOnly(net.into());
            let receipt = pay(gui, &request);
            let id = wl_backend_api::PaymentId(receipt.row.id.id);
            let excess = variant.at("refused_allocation").text();
            let excess = [to_invoice(&invoice, excess)];
            let code =
                refusal(|ex| gui.allocate_payment(id, receipt.row.revision, &excess, None, ex));
            let part = variant.at("allocation").text();

            let settled = allocate(gui, &receipt, &[to_invoice(&invoice, part)]);

            let receipt = current_payment(gui, &receipt);
            let summary = summary(gui);
            assert_eq!(receipt.fee, None);
            let observed = object([
                ("refused_allocation", object([("code", text(code))])),
                ("outstanding", outstanding(gui, &invoice)),
                ("net_receipt", figure(&receipt.row.net)),
                ("gross", figure(&receipt.row.gross)),
                ("fee", figure(&summary.bank_fees.base)),
                ("realized_fx", figure(&settled[0].posted_difference)),
                ("complete", Json::Flag(summary.complete)),
            ]);
            assert_eq!(&observed, case.at("expected").at("net_only_variant"));
        },
    );
}

// Potential FX: FIN-FX-T16 to T19.

#[test]
fn fr_fin_11_fin_fx_t16_valuation_shows_potential_fx_on_receivables_and_credit() {
    acceptance(
        "fr_fin_11_fin_fx_t16_valuation_shows_potential_fx_on_receivables_and_credit",
        "FIN-FX-T16",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let receivable = invoice_of(gui, client, inputs.at("invoice"));
            let credited = inputs.at("refundable_credit");
            let currency = credited.at("currency").text();
            let total = credited.at("unrefunded").text();
            let rate = credited.at("rate").text();
            let (_, note) = refundable_credit(gui, client, currency, total, rate);
            let at = inputs.at("valuation").at("rate").text();
            add_rate(gui, currency, at, VALUED_ON);

            let view = valuation(gui, VALUED_ON);

            assert_eq!(view.positions.len(), 2);
            let credit_number = note.number.as_deref().unwrap();
            let owed = position(&view, number(&receivable), PositionKind::Receivable);
            let owing = position(&view, credit_number, PositionKind::RefundableCredit);
            let summary = summary(gui);
            object([
                ("receivable", base_position(owed)),
                ("refundable_credit", base_position(owing)),
                ("realized_fx", figure(&summary.realized_net.base)),
                ("turnover_unchanged", figure(&summary.net_turnover.base)),
            ])
        },
    );
}

#[test]
fn fr_fin_11_fin_fx_t17_as_of_valuation_uses_the_residual_of_that_date() {
    acceptance(
        "fr_fin_11_fin_fx_t17_as_of_valuation_uses_the_residual_of_that_date",
        "FIN-FX-T17",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let input = inputs.at("invoice");
            let currency = input.at("currency").text();
            let invoice = invoice_of(gui, client, input);
            let receive = |index: usize, on: &str| {
                let paid = &inputs.at("payments").list()[index];
                let gross = paid.at("gross").text();
                let allocations = vec![to_invoice(&invoice, gross)];
                let rate = Some(paid.at("rate").text());
                pay(
                    gui,
                    &movement(client, currency, gross, on, rate, allocations),
                )
            };
            let first = receive(0, PAID_ON);
            add_rate(gui, currency, inputs.at("valuation_rate").text(), VALUED_ON);
            let before = valuation(gui, VALUED_ON);

            receive(1, PAID_LATER_ON);

            let after = valuation(gui, VALUED_LATER_ON);
            let historical = valuation(gui, VALUED_ON);
            let open = position(&before, number(&invoice), PositionKind::Receivable);
            let then = position(&historical, number(&invoice), PositionKind::Receivable);
            object([
                ("realized_fx_first", text(difference(&first.settlements[0]))),
                (
                    "before_settlement",
                    object([
                        ("native_exposure", money(&open.native_exposure)),
                        ("historical_base", money(&open.historical_base)),
                        ("current_base", figure(&open.current_base)),
                        ("potential", figure(&open.potential)),
                    ]),
                ),
                (
                    "after_settlement",
                    object([
                        ("potential", figure(&after.totals.potential)),
                        ("positions", text(after.positions.len().to_string())),
                    ]),
                ),
                (
                    "historical_view_after_settlement",
                    object([
                        ("native_exposure", money(&then.native_exposure)),
                        ("potential", figure(&then.potential)),
                    ]),
                ),
            ])
        },
    );
}

#[test]
fn fr_fin_11_fin_fx_t18_a_currency_without_a_rate_is_unavailable_and_flagged() {
    acceptance(
        "fr_fin_11_fin_fx_t18_a_currency_without_a_rate_is_unavailable_and_flagged",
        "FIN-FX-T18",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoices: BTreeMap<&str, InvoiceDetail> = inputs
                .at("invoices")
                .list()
                .iter()
                .map(|input| (input.at("ref").text(), invoice_of(gui, client, input)))
                .collect();
            let unrated = valuation(gui, VALUED_ON).totals;
            for rate in inputs.at("valuation_rates").list() {
                let (currency, value) = (rate.at("currency").text(), rate.at("rate").text());
                add_rate(gui, currency, value, VALUED_ON);
            }

            let view = valuation(gui, VALUED_ON);

            let of =
                |name: &str| position(&view, number(&invoices[name]), PositionKind::Receivable);
            let unvalued = of("B");
            let totals = &view.totals;
            object([
                ("A", object([("potential", figure(&of("A").potential))])),
                (
                    "B",
                    object([
                        ("native_exposure", money(&unvalued.native_exposure)),
                        ("historical_base", money(&unvalued.historical_base)),
                        ("potential", figure(&unvalued.potential)),
                    ]),
                ),
                ("total_potential", figure(&totals.potential)),
                ("valued", text(totals.valued.to_string())),
                ("unavailable_count", text(totals.unavailable.to_string())),
                ("complete", Json::Flag(totals.complete)),
                (
                    "no_rate_at_all",
                    object([
                        ("total_potential", figure(&unrated.potential)),
                        ("complete", Json::Flag(unrated.complete)),
                    ]),
                ),
            ])
        },
    );
}

#[test]
fn fr_fin_11_fin_fx_t19_a_superseded_rate_changes_only_the_potential_valuation() {
    acceptance(
        "fr_fin_11_fin_fx_t19_a_superseded_rate_changes_only_the_potential_valuation",
        "FIN-FX-T19",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let input = inputs.at("invoice");
            let currency = input.at("currency").text();
            let invoice = invoice_of(gui, client, input);
            let paid = inputs.at("payment");
            let gross = paid.at("gross").text();
            let allocations = vec![to_invoice(&invoice, gross)];
            let rate = Some(paid.at("rate").text());
            let payment = movement(client, currency, gross, PAID_ON, rate, allocations);
            let payment = pay(gui, &payment);
            let at = |key: &str| inputs.at(key).at("rate").text();
            let first = exchange_rate(currency, at("rate_before"), VALUED_ON);
            let first = confirmed(|ex| gui.add_rate(&first, None, ex));
            let valued = || {
                let view = valuation(gui, VALUED_ON);
                let open = position(&view, number(&invoice), PositionKind::Receivable);
                object([
                    ("current_base", figure(&open.current_base)),
                    ("potential", figure(&open.potential)),
                ])
            };
            let before = valued();
            let summary_before = summary(gui);
            let second = exchange_rate(currency, at("rate_after"), VALUED_ON);

            confirmed(|ex| gui.supersede_rate(first.id, first.revision, &second, ex));

            let after = valued();
            let now = summary(gui);
            assert_eq!(now.net_turnover, summary_before.net_turnover);
            assert_eq!(now.realized_net, summary_before.realized_net);
            assert_eq!(current_payment(gui, &payment).rate, payment.rate);
            let settlement = gui.settlement(payment.settlements[0].id.unwrap()).unwrap();
            let posted = object([
                ("invoice_base", base_total(&reload(gui, &invoice))),
                (
                    "payment_base",
                    figure(&current_payment(gui, &payment).base_gross),
                ),
                ("invoice_share", text(document_share(&settlement))),
                ("realized_fx", text(difference(&settlement))),
            ]);
            object([
                ("posted_unchanged", posted),
                ("before", before),
                ("after", after),
            ])
        },
    );
}

// Stored provenance of each difference (FR-FIN-08) and the exported reports.

/// The rate of a snapshot as (currency, base, rate, date, source, catalogue rate).
type Provenance = (
    String,
    String,
    String,
    CivilDate,
    RateSource,
    Option<ExchangeRateId>,
);

fn provenance(rate: &Option<RateSnapshotView>) -> Provenance {
    let rate = rate.as_ref().expect("a stored rate");
    assert_eq!(rate.direction, RateDirection::BasePerUnit);
    (
        rate.currency.clone(),
        rate.base_currency.clone(),
        rate.rate.clone(),
        rate.rate_on,
        rate.source,
        rate.catalogue_rate,
    )
}

#[test]
fn fr_fin_08_each_realized_difference_reads_back_its_rates_provenance_and_policy() {
    isolated(
        "fr_fin_08_each_realized_difference_reads_back_its_rates_provenance_and_policy",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let listed = exchange_rate("USD", "0.92", ISSUE_ON);
            let listed = confirmed(|ex| gui.add_rate(&listed, None, ex));
            let draft = draft(gui, client, "USD", "1000.00", Vec::new());
            let mut request = issue_request(Some("0.92"));
            request.rate.as_mut().unwrap().catalogue_rate = Some(listed.id);
            let invoice = confirmed(|ex| {
                gui.issue_invoice(
                    draft.id,
                    draft.revision,
                    &request,
                    None,
                    ex,
                    &wl_backend_api::CancelToken::default(),
                )
            });
            let part = |amount: &str, rate: &str, on: &str| {
                let allocations = vec![to_invoice(&invoice, amount)];
                let payment = movement(client, "USD", amount, on, Some(rate), allocations);
                pay(gui, &payment)
            };
            let first = part("400.00", "0.95", PAID_ON);
            part("600.00", "0.9", CREDITED_ON);
            reverse_on(gui, &invoice, &first.settlements[0], REFUNDED_ON);

            let newer = exchange_rate("USD", "0.99", ISSUE_ON);
            confirmed(|ex| gui.supersede_rate(listed.id, listed.revision, &newer, ex));
            let rows = realized(gui);

            let entered = |rate: &str, on: &str| {
                let base = "EUR".to_owned();
                let rate = rate.to_owned();
                (
                    "USD".to_owned(),
                    base,
                    rate,
                    day(on),
                    RateSource::Entered,
                    None,
                )
            };
            let catalogue = (
                "USD".to_owned(),
                "EUR".to_owned(),
                "0.92".to_owned(),
                day(ISSUE_ON),
                RateSource::Catalogue,
                Some(listed.id),
            );
            let mut observed: Vec<_> = rows
                .iter()
                .map(|row| {
                    assert_eq!(row.policy, "fin-alloc/1");
                    assert_eq!(provenance(&row.document_rate), catalogue);
                    (
                        row.effective_on.to_string(),
                        format!("{:?}", row.cause),
                        known(&row.amount),
                        provenance(&row.movement_rate),
                    )
                })
                .collect();
            observed.sort_by(|a, b| (&a.0, &a.2).cmp(&(&b.0, &b.2)));
            let row = |on: &str, cause: &str, amount: &str, rate| {
                (on.to_owned(), cause.to_owned(), amount.to_owned(), rate)
            };
            assert_eq!(
                observed,
                [
                    row(PAID_ON, "Posting", "12.00", entered("0.95", PAID_ON)),
                    row(
                        CREDITED_ON,
                        "Posting",
                        "-12.00",
                        entered("0.9", CREDITED_ON)
                    ),
                    row(REFUNDED_ON, "Reversal", "-12.00", entered("0.95", PAID_ON)),
                ]
            );
            for found in &rows {
                let settlement = gui.settlement(found.settlement).unwrap();
                assert_eq!(settlement.policy, "fin-alloc/1");
                assert!(
                    settlement
                        .rates
                        .iter()
                        .any(|rate| rate.catalogue_rate == Some(listed.id))
                );
                assert!(
                    settlement
                        .rates
                        .iter()
                        .any(|rate| rate.source == RateSource::Entered)
                );
            }
        },
    );
}

/// The rows of a CSV export, each cell by its column name. No synthetic value
/// holds a comma.
fn exported(gui: &GuiBackend, report: ReportKind) -> Vec<BTreeMap<String, String>> {
    let request = ExportRequest {
        report,
        format: ExportFormat::Csv,
    };
    let csv = gui.export_report(&request).unwrap().content;
    let cells = |line: &str| -> Vec<String> {
        let cells = line.split(',').map(|cell| cell.trim_matches('"'));
        cells
            .map(|cell| cell.trim_start_matches('\'').to_owned())
            .collect()
    };
    let mut lines = csv.lines();
    let header = cells(lines.next().expect("a header"));
    lines
        .map(|line| header.iter().cloned().zip(cells(line)).collect())
        .collect()
}

fn year() -> SummaryQuery {
    SummaryQuery {
        from: day("2026-01-01"),
        to: day("2026-12-31"),
        client: None,
    }
}

#[test]
fn fr_fin_08_fin_fx_t01_the_export_states_the_gain_apart_from_the_receipt() {
    isolated(
        "fr_fin_08_fin_fx_t01_the_export_states_the_gain_apart_from_the_receipt",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoice = invoice(gui, client, "USD", "1000.00", Some("0.92"));
            let allocations = vec![to_invoice(&invoice, "1000.00")];
            let payment = movement(client, "USD", "1000.00", PAID_ON, Some("0.95"), allocations);
            pay(gui, &payment);

            let summary = exported(gui, ReportKind::Summary(year()));
            let detail = exported(gui, ReportKind::RealizedFx(year()));

            let base = |figure: &str| {
                let row = summary
                    .iter()
                    .find(|row| row["figure"] == figure && row["scope"] == "base")
                    .unwrap_or_else(|| panic!("no {figure}"));
                (row["amount"].clone(), row["currency"].clone())
            };
            let eur = |amount: &str| (amount.to_owned(), "EUR".to_owned());
            assert_eq!(base("net_turnover"), eur("920.00"));
            assert_eq!(base("gross_receipts"), eur("950.00"));
            assert_eq!(base("realized_net"), eur("30.00"));
            assert_eq!(detail.len(), 1);
            let columns = [
                "amount",
                "base_currency",
                "document_rate",
                "movement_rate",
                "policy",
            ];
            assert_eq!(
                columns.map(|column| detail[0][column].as_str()),
                ["30.00", "EUR", "0.92", "0.95", "fin-alloc/1"]
            );
        },
    );
}

#[test]
fn fr_fin_11_fin_fx_t19_the_export_states_the_valuation_date_and_rates() {
    isolated(
        "fr_fin_11_fin_fx_t19_the_export_states_the_valuation_date_and_rates",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            invoice(gui, client, "USD", "1000.00", Some("0.92"));
            let first = exchange_rate("USD", "0.98", VALUED_ON);
            let first = confirmed(|ex| gui.add_rate(&first, None, ex));
            let query = ValuationQuery {
                as_of: day(VALUED_ON),
                client: None,
                overrides: Vec::new(),
            };
            let report = || ReportKind::Valuation(query.clone());
            let stated = || {
                let rows = exported(gui, report());
                assert_eq!(rows.len(), 1);
                let columns = ["as_of", "rate", "rate_on", "rate_source", "potential"];
                columns.map(|column| rows[0][column].clone())
            };
            let before = stated();
            let second = exchange_rate("USD", "0.90", VALUED_ON);

            confirmed(|ex| gui.supersede_rate(first.id, first.revision, &second, ex));
            let after = stated();
            let request = ExportRequest {
                report: report(),
                format: ExportFormat::Json,
            };
            let json = gui.export_report(&request).unwrap().content;

            assert_eq!(before, [VALUED_ON, "0.98", VALUED_ON, "catalogue", "60.00"]);
            assert_eq!(after, [VALUED_ON, "0.9", VALUED_ON, "catalogue", "-20.00"]);
            for stated in [
                format!("\"as_of\":\"{VALUED_ON}\""),
                "\"rate\":\"0.9\"".to_owned(),
                format!("\"rate_on\":\"{VALUED_ON}\""),
            ] {
                assert!(json.contains(&stated), "{stated}: {json}");
            }
            // The old rate, as a field: the export's own timestamp can contain
            // the digits "0.98" (for example 20.986Z).
            assert!(!json.contains("\"rate\":\"0.98\""), "{json}");
        },
    );
}

#[test]
fn fr_45_the_realized_export_names_the_currency_of_the_document() {
    isolated(
        "fr_45_the_realized_export_names_the_currency_of_the_document",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let invoice = invoice(gui, client, "EUR", "920.00", None);
            let allocations = vec![crossed(
                DocumentTarget::Invoice(invoice.id),
                "920.00",
                "1000.00",
            )];
            let payment = movement(client, "USD", "1000.00", PAID_ON, Some("0.95"), allocations);
            pay(gui, &payment);

            let detail = exported(gui, ReportKind::RealizedFx(year()));

            assert_eq!(detail[0]["amount"], "30.00");
            assert_eq!(detail[0]["document_currency"], "EUR");
        },
    );
}

#[test]
fn fr_45_the_realized_export_names_the_currency_of_each_side() {
    isolated(
        "fr_45_the_realized_export_names_the_currency_of_each_side",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let in_base = invoice(gui, client, "EUR", "920.00", None);
            let allocations = vec![crossed(
                DocumentTarget::Invoice(in_base.id),
                "920.00",
                "1000.00",
            )];
            let foreign_cash =
                movement(client, "USD", "1000.00", PAID_ON, Some("0.95"), allocations);
            pay(gui, &foreign_cash);
            let foreign = invoice(gui, client, "USD", "1000.00", Some("0.92"));
            let allocations = vec![crossed(
                DocumentTarget::Invoice(foreign.id),
                "1000.00",
                "950.00",
            )];
            let base_cash = movement(client, "EUR", "950.00", PAID_ON, None, allocations);
            pay(gui, &base_cash);

            let detail = exported(gui, ReportKind::RealizedFx(year()));

            let sides: Vec<_> = detail
                .iter()
                .map(|row| {
                    (
                        row["document_currency"].as_str(),
                        row["movement_currency"].as_str(),
                        row["base_currency"].as_str(),
                    )
                })
                .collect();
            assert_eq!(sides, [("EUR", "USD", "EUR"), ("USD", "EUR", "EUR")]);
        },
    );
}

// The whole cycle: FIN-FX-T20.

#[test]
fn fr_fin_08_fin_fx_t20_invoice_credit_and_refund_net_to_no_turnover() {
    acceptance(
        "fr_fin_08_fin_fx_t20_invoice_credit_and_refund_net_to_no_turnover",
        "FIN-FX-T20",
        |profile, inputs| {
            let gui = &profile.gui;
            let client = client(gui);
            let input = inputs.at("invoice");
            let currency = input.at("currency").text();
            let invoice = invoice_of(gui, client, input);
            let movement_of = |key: &str, date: &str, allocation: AllocationInput| {
                let gross = inputs.at(key).at("gross").text();
                let rate = Some(inputs.at(key).at("rate").text());
                movement(client, currency, gross, date, rate, vec![allocation])
            };
            let gross = inputs.at("payment").at("gross").text();
            let paid = movement_of("payment", PAID_ON, to_invoice(&invoice, gross));
            let paid = pay(gui, &paid);
            let note = credit(gui, &invoice, inputs.at("credit").at("total").text());
            let gross = inputs.at("refund").at("gross").text();
            let back = movement_of("refund", REFUNDED_ON, to_credit(&note, gross));

            let back = refund(gui, &back);

            let summary = summary(gui);
            object([
                ("reduction", money(note.row.reduction.as_ref().unwrap())),
                ("refundable", money(note.row.refundable.as_ref().unwrap())),
                ("credit_base", money(note.base_total.as_ref().unwrap())),
                ("turnover", figure(&summary.net_turnover.base)),
                ("receipts", figure(&summary.gross_receipts.base)),
                ("refunds", figure(&summary.refunds.base)),
                ("payment_fx", text(realized_of(gui, &paid.settlements[0]))),
                ("refund_fx", text(realized_of(gui, &back.settlements[0]))),
                ("fx_net", figure(&summary.realized_net.base)),
                ("outstanding", outstanding(gui, &invoice)),
                ("unrefunded", unrefunded(gui, &note)),
            ])
        },
    );
}
