//! The account, report, export, batch and legacy use cases over an in-memory
//! dataset.

#[path = "support/finance_fake.rs"]
mod finance_fake;

use std::sync::Mutex;

use finance_fake::{Fake, now};
use wl_application::CsvRenderer;
use wl_application::finance::batch::{self, BatchCodec};
use wl_application::finance::export::{self, ReportCodec};
use wl_application::finance::{
    StoredLegacyInvoice, StoredLegacyLine, StoredLegacyPayment, accounts, cash, credits, invoices,
    legacy, reports, settlement,
};
use wl_application::{StoredClient, StoredJob, StoredJobPricing};
use wl_backend_api::*;
use wl_domain::{CivilDate, HumanCode, RecordId, UtcTimestamp};

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn acme() -> ClientId {
    ClientId(id(1))
}

fn job_id(n: u8) -> JobId {
    JobId(id(0x60 + n))
}

fn date(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn code(text: &str) -> HumanCode {
    HumanCode::parse(text).unwrap()
}

fn client(id: ClientId, number: u32) -> StoredClient {
    StoredClient {
        id,
        code: code(&format!("CL-{number:06}")),
        kind: "client".to_owned(),
        name: format!("Synthetic client {number}"),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        notes: None,
        locale: None,
        currency: "EUR".to_owned(),
        minimum_fee_minor: None,
        minimum_fee_scope: None,
        invoice_threshold_minor: None,
        invoice_period: None,
        payment_terms_days: None,
        pm_contact: None,
        converted_at: None,
        archived_at: None,
        created_at: now(),
        revision: 0,
    }
}

fn job(n: u8, currency: &str, amount_minor: i64) -> StoredJob {
    StoredJob {
        id: job_id(n),
        code: code(&format!("JB-{n:06}")),
        client: acme(),
        project: None,
        contact: None,
        name: format!("Synthetic job {n}"),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: currency.to_owned(),
        pricing: StoredJobPricing::Legacy {
            quantity: "1".to_owned(),
            unit_price_minor: amount_minor,
            amount_minor,
        },
        assigned_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: "delivered".to_owned(),
        work_notes: None,
        instructions: None,
        origin_quote: None,
        origin_quote_item: None,
        created_at: now(),
        revision: 0,
    }
}

fn world() -> Fake {
    let fake = Fake::default();
    fake.edit(|data| data.clients = vec![client(acme(), 1)]);
    fake
}

/// An invoice of one job, issued on 2027-01-10; `rate` for a foreign one.
fn issued(fake: &Fake, currency: &str, amount_minor: i64, rate: Option<&str>) -> InvoiceDetail {
    let n = u8::try_from(fake.data().jobs.len()).unwrap() + 1;
    fake.edit(|data| data.jobs.push(job(n, currency, amount_minor)));
    let draft = draft(fake, currency, n);
    let request = IssueInvoice {
        document: Default::default(),
        issue_on: date("2027-01-10"),
        due_on: None,
        rate: rate.map(rate_input),
    };
    confirmed(|execution| {
        let run = fake.runner();
        invoices::issue(&run, draft.id, draft.revision, &request, None, execution)
    })
    .unwrap()
}

fn draft(fake: &Fake, currency: &str, n: u8) -> InvoiceDetail {
    let request = NewInvoiceDraft {
        client: acme(),
        currency: currency.to_owned(),
        jobs: vec![job_id(n)],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    invoices::create_draft(&fake.runner(), &request, None).unwrap()
}

fn rate_input(rate: &str) -> RateInput {
    RateInput {
        rate: rate.to_owned(),
        rate_on: date("2027-01-10"),
        catalogue_rate: None,
    }
}

fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> Result<T> {
    let Outcome::Planned(plan) = run(Execution::DryRun)? else {
        panic!("a dry run applies nothing");
    };
    match run(Execution::Confirm(plan.token))? {
        Outcome::Applied(value) => Ok(value),
        Outcome::Planned(_) => panic!("a confirmed operation is applied"),
    }
}

fn movement(currency: &str, gross: &str, rate: Option<&str>) -> NewCashMovement {
    NewCashMovement {
        client: acme(),
        currency: currency.to_owned(),
        date: date("2027-01-10"),
        amounts: CashAmounts::Gross(gross.to_owned()),
        rate: rate.map(rate_input),
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: Vec::new(),
    }
}

fn to(document: DocumentTarget, amount: &str) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: amount.to_owned(),
        cash_amount: None,
        effective_on: None,
    }
}

fn on_invoice(invoice: &InvoiceDetail, amount: &str) -> AllocationInput {
    to(DocumentTarget::Invoice(invoice.id), amount)
}

fn pay(fake: &Fake, request: &NewCashMovement) -> Result<CashView> {
    confirmed(|execution| cash::record_payment(&fake.runner(), request, None, execution))
}

fn refund(fake: &Fake, request: &NewCashMovement) -> Result<CashView> {
    confirmed(|execution| cash::record_refund(&fake.runner(), request, None, execution))
}

fn paid(fake: &Fake, mut request: NewCashMovement, allocations: Vec<AllocationInput>) -> CashView {
    request.allocations = allocations;
    pay(fake, &request).unwrap()
}

fn invoice(fake: &Fake, invoice: &InvoiceDetail) -> InvoiceDetail {
    invoices::get(&fake.runner(), invoice.id).unwrap()
}

fn credited(fake: &Fake, billed: &InvoiceDetail, scope: CreditScope) -> CreditNoteView {
    let note = credit_draft(fake, billed, scope);
    let request = IssueCreditNote {
        document: Default::default(),
        issue_on: date("2027-01-10"),
    };
    confirmed(|execution| {
        let id = CreditNoteId(note.row.id.id);
        credits::issue(
            &fake.runner(),
            id,
            note.row.revision,
            &request,
            None,
            execution,
        )
    })
    .unwrap()
}

fn credit_draft(fake: &Fake, billed: &InvoiceDetail, scope: CreditScope) -> CreditNoteView {
    let request = NewCreditNoteDraft {
        invoice: billed.id,
        scope,
        notes: None,
    };
    credits::create_draft(&fake.runner(), &request, None).unwrap()
}

fn reverse_first_settlement(fake: &Fake, billed: &InvoiceDetail, on: &str) {
    let settlement = SettlementId(invoice(fake, billed).settlements[0].id);
    let rev = invoice(fake, billed).revision;
    let request = Reversal {
        effective_on: date(on),
        reason: "Synthetic reason".to_owned(),
    };
    confirmed(|execution| {
        settlement::reverse(&fake.runner(), settlement, rev, &request, execution)
    })
    .unwrap();
}

fn period(from: &str, to: &str) -> SummaryQuery {
    SummaryQuery {
        from: date(from),
        to: date(to),
        client: None,
    }
}

fn summary(fake: &Fake, from: &str, to: &str) -> FinancialSummaryView {
    reports::summary(&fake.runner(), &period(from, to)).unwrap()
}

fn base(figure: &Figure) -> String {
    match &figure.base {
        Availability::Available(amount) => amount.amount.clone(),
        Availability::Unavailable(reason) => format!("unavailable: {reason:?}"),
    }
}

fn eur(amount: &str) -> Availability<Amount> {
    Availability::Available(Amount {
        currency: "EUR".to_owned(),
        amount: amount.to_owned(),
    })
}

/// Cells joined by `|`, rows by line feeds.
struct Table;

impl CsvRenderer for Table {
    fn render_csv(&self, rows: &[Vec<String>]) -> Result<String> {
        Ok(rows
            .iter()
            .map(|row| row.join("|"))
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

/// Keeps what it encodes and answers its place, as this crate has no serializer.
#[derive(Default)]
struct Codec {
    drafts: Mutex<Vec<NewInvoiceDraft>>,
    payments: Mutex<Vec<PaymentBatchItem>>,
}

fn keep<T: Clone>(held: &Mutex<Vec<T>>, value: &T) -> Result<String> {
    let mut held = held.lock().unwrap();
    held.push(value.clone());
    Ok((held.len() - 1).to_string())
}

fn kept<T: Clone>(held: &Mutex<Vec<T>>, text: &str) -> Result<T> {
    let at: usize = text.parse().map_err(|_| BackendError::DatasetDamaged)?;
    Ok(held.lock().unwrap()[at].clone())
}

impl BatchCodec for Codec {
    fn encode_draft(&self, draft: &NewInvoiceDraft) -> Result<String> {
        keep(&self.drafts, draft)
    }
    fn decode_draft(&self, text: &str) -> Result<NewInvoiceDraft> {
        kept(&self.drafts, text)
    }
    fn encode_payment(&self, item: &PaymentBatchItem) -> Result<String> {
        keep(&self.payments, item)
    }
    fn decode_payment(&self, text: &str) -> Result<PaymentBatchItem> {
        kept(&self.payments, text)
    }
}

impl ReportCodec for Codec {
    fn report_json<R, E>(
        &self,
        policy: &str,
        _: UtcTimestamp,
        _: &R,
        entries: &[E],
    ) -> Result<String>
    where
        R: Serialize + ?Sized,
        E: Serialize,
    {
        Ok(format!("json {policy} {}", entries.len()))
    }
}

fn exported(fake: &Fake, report: ReportKind, format: ExportFormat) -> ExportDocument {
    let request = ExportRequest { report, format };
    let op = OperationId::FinanceExport;
    export::export(&fake.runner(), op, &Codec::default(), &Table, &request).unwrap()
}

/// The cell of `column` in the first row holding every one of `marks`.
fn cell(document: &ExportDocument, marks: &[&str], column: &str) -> String {
    let mut rows = document.content.lines().map(|row| row.split('|'));
    let header: Vec<&str> = rows.next().unwrap().collect();
    let at = header.iter().position(|name| *name == column).unwrap();
    rows.map(Iterator::collect::<Vec<_>>)
        .find(|row| marks.iter().all(|mark| row.contains(mark)))
        .unwrap_or_else(|| panic!("no row with {marks:?} in {}", document.content))[at]
        .to_owned()
}

/// USD 1000 at 0.92, paid at 0.95, credited in full and refunded at 0.90.
fn refunded_in_full() -> Fake {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    paid(
        &fake,
        movement("USD", "1000", Some("0.95")),
        vec![on_invoice(&billed, "1000")],
    );
    let note = credited(&fake, &billed, CreditScope::Remainder);
    let mut back = movement("USD", "1000", Some("0.90"));
    back.allocations = vec![to(
        DocumentTarget::CreditNote(CreditNoteId(note.row.id.id)),
        "1000",
    )];
    refund(&fake, &back).unwrap();
    fake
}

#[test]
fn fr_fin_14_fin_fx_t20_one_period_nets_turnover_and_keeps_cash_and_fx_apart() {
    let fake = refunded_in_full();

    let found = summary(&fake, "2027-01-01", "2027-01-31");

    assert_eq!(base(&found.net_turnover), "0.00");
    assert_eq!(base(&found.gross_receipts), "950.00");
    assert_eq!(base(&found.net_receipts), "950.00");
    assert_eq!(base(&found.refunds), "900.00");
    assert_eq!(base(&found.realized_gains), "50.00");
    assert_eq!(base(&found.realized_losses), "0.00");
    assert_eq!(base(&found.realized_net), "50.00");
    assert_eq!(base(&found.bank_fees), "0.00");
    assert_eq!(base(&found.non_cash_adjustments), "0.00");
    assert_eq!(found.potential.potential, eur("0.00"));
    assert!(found.complete);
    let rows = reports::realized_fx(
        &fake.runner(),
        &period("2027-01-01", "2027-01-31"),
        &PageRequest::default(),
    )
    .unwrap()
    .rows;
    let amounts: Vec<_> = rows.iter().map(|row| row.amount.clone()).collect();
    assert_eq!(amounts, [eur("30.00"), eur("20.00")]);
}

#[test]
fn fr_fin_14_a_reversal_counts_in_its_own_month_and_restates_nothing() {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    paid(
        &fake,
        movement("USD", "1000", Some("0.95")),
        vec![on_invoice(&billed, "1000")],
    );

    reverse_first_settlement(&fake, &billed, "2027-02-05");

    let january = summary(&fake, "2027-01-01", "2027-01-31");
    assert_eq!(base(&january.realized_net), "30.00");
    assert_eq!(base(&january.realized_gains), "30.00");
    let february = summary(&fake, "2027-02-01", "2027-02-28");
    assert_eq!(base(&february.realized_net), "-30.00");
    assert_eq!(base(&february.realized_losses), "-30.00");
    assert_eq!(base(&february.realized_gains), "0.00");
    let rows = reports::realized_fx(
        &fake.runner(),
        &period("2027-02-01", "2027-02-28"),
        &PageRequest::default(),
    )
    .unwrap()
    .rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cause, RealizedCause::Reversal);
}

#[test]
fn fr_fin_14_a_net_only_receipt_marks_gross_incomplete_and_adds_what_was_observed() {
    let fake = world();
    let mut observed = movement("EUR", "1", None);
    observed.amounts = CashAmounts::NetOnly("95".to_owned());
    pay(&fake, &observed).unwrap();

    let found = summary(&fake, "2027-01-01", "2027-01-31");

    assert!(!found.gross_receipts.complete && !found.complete);
    assert_eq!(
        found.gross_receipts.base,
        Availability::Unavailable(UnavailableReason::NetOnlyMovement)
    );
    assert_eq!(found.net_receipts.by_currency[0].amount, "95.00");
}

#[test]
fn fr_fin_12_a_net_only_movement_leaves_the_fee_total_unknown_never_zero() {
    for record in [pay, refund] {
        let fake = world();
        let mut observed = movement("EUR", "1", None);
        observed.amounts = CashAmounts::NetOnly("95".to_owned());
        record(&fake, &observed).unwrap();

        let found = summary(&fake, "2027-01-01", "2027-01-31");

        assert!(!found.bank_fees.complete);
        assert_eq!(
            found.bank_fees.base,
            Availability::Unavailable(UnavailableReason::NetOnlyMovement)
        );
    }
}

#[test]
fn fr_fin_14_fees_and_adjustments_are_figures_of_their_own() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let mut request = movement("EUR", "90", None);
    request.fee = Some(FeeInput {
        currency: "EUR".to_owned(),
        amount: "2".to_owned(),
        rate: None,
        fee_on: date("2027-01-10"),
    });
    paid(&fake, request, vec![on_invoice(&billed, "90")]);
    let write_off = NewAdjustment {
        invoice: billed.id,
        kind: AdjustmentKind::WriteOff,
        amount: "10".to_owned(),
        effective_on: date("2027-01-10"),
        reason: "Synthetic reason".to_owned(),
    };
    confirmed(|execution| settlement::adjust(&fake.runner(), &write_off, None, execution)).unwrap();

    let found = summary(&fake, "2027-01-01", "2027-01-31");

    assert_eq!(base(&found.gross_receipts), "90.00");
    assert_eq!(base(&found.net_receipts), "88.00");
    assert_eq!(base(&found.bank_fees), "2.00");
    assert_eq!(base(&found.non_cash_adjustments), "10.00");
    assert_eq!(base(&found.realized_net), "0.00");
}

#[test]
fn fr_fin_11_a_position_without_a_rate_is_unavailable_never_zero() {
    let fake = world();
    issued(&fake, "USD", 100_000, Some("0.92"));
    let mut query = ValuationQuery {
        as_of: date("2027-01-31"),
        client: None,
        overrides: Vec::new(),
    };

    let found = reports::valuation(&fake.runner(), &query).unwrap();

    let missing = Availability::Unavailable(UnavailableReason::NoValuationRate);
    assert_eq!(found.totals.potential, missing);
    assert_eq!(found.positions[0].potential, missing);
    assert_eq!(
        (found.totals.unavailable, found.totals.complete),
        (1, false)
    );
    let csv = exported(
        &fake,
        ReportKind::Valuation(query.clone()),
        ExportFormat::Csv,
    );
    let marks = ["USD"];
    assert_eq!(cell(&csv, &marks, "potential"), "");
    assert_eq!(cell(&csv, &marks, "potential_status"), "no_valuation_rate");
    assert_eq!(cell(&csv, &marks, "complete"), "false");
    query.overrides = vec![RateOverride {
        currency: "USD".to_owned(),
        rate: "0.98".to_owned(),
    }];
    let valued = reports::valuation(&fake.runner(), &query).unwrap();
    assert_eq!(valued.totals.potential, eur("60.00"));
    assert!(valued.totals.complete);
}

#[test]
fn fr_fin_14_the_account_lists_the_documents_the_cash_and_what_is_open() {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    paid(
        &fake,
        movement("USD", "700", Some("0.92")),
        vec![on_invoice(&billed, "600")],
    );
    let query = AccountQuery {
        client: acme(),
        as_of: None,
    };

    let found = accounts::client_account(&fake.runner(), &query).unwrap();
    let entries = accounts::account_activity(&fake.runner(), &query, &PageRequest::default())
        .unwrap()
        .rows;

    let usd = &found.balances[0];
    assert_eq!(usd.open_receivable.amount, "400.00");
    assert_eq!(usd.base_open_receivable.amount, "368.00");
    assert_eq!(usd.unallocated_cash.amount, "100.00");
    assert_eq!((found.counts.invoices, found.counts.payments), (1, 1));
    let kinds: Vec<_> = entries.iter().map(|entry| entry.record.kind).collect();
    assert_eq!(kinds, [RecordKind::Invoice, RecordKind::Payment]);
    let first = PageRequest {
        limit: Some(1),
        cursor: None,
    };
    let page = accounts::account_activity(&fake.runner(), &query, &first).unwrap();
    let second = PageRequest {
        limit: Some(1),
        cursor: page.next,
    };
    let page = accounts::account_activity(&fake.runner(), &query, &second).unwrap();
    assert_eq!(page.rows, entries[1..]);
    assert_eq!(page.next, None);
}

#[test]
fn oq_50_formula_text_is_neutralized_and_negative_figures_are_not() {
    let fake = world();
    fake.edit(|data| data.clients[0].name = "=SUM(A1)".to_owned());
    let billed = issued(&fake, "USD", 10_000, Some("0.95"));
    paid(
        &fake,
        movement("USD", "100", Some("0.90")),
        vec![on_invoice(&billed, "100")],
    );
    let account = AccountQuery {
        client: acme(),
        as_of: None,
    };

    let csv = exported(
        &fake,
        ReportKind::Account(account.clone()),
        ExportFormat::Csv,
    );
    let fx = ReportKind::RealizedFx(period("2027-01-01", "2027-01-31"));
    let realized = exported(&fake, fx, ExportFormat::Csv);
    let json = exported(&fake, ReportKind::Account(account), ExportFormat::Json);

    assert_eq!(cell(&csv, &["balance"], "client_name"), "'=SUM(A1)");
    assert_eq!(cell(&realized, &["payment_allocation"], "amount"), "-5.00");
    assert_eq!(csv.media_type, "text/csv");
    assert_eq!(json.media_type, "application/json");
    assert_eq!(json.content, "json fin-alloc/1 2");
    assert_eq!(json.policy, "fin-alloc/1");
    assert_eq!(json.generated_at, now());
}

#[test]
fn fr_fin_07_a_proposed_credit_note_is_simulated_without_a_write() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let note = credit_draft(&fake, &billed, CreditScope::Remainder);
    fake.take_calls();
    let proposal = SettlementProposal::Credit {
        draft: CreditNoteId(note.row.id.id),
        issue_on: date("2027-01-10"),
    };

    let found = settlement::simulate(&fake.runner(), &proposal).unwrap();

    assert_eq!(
        found.settlements[0].kind,
        SettlementKindView::CreditReduction
    );
    assert_eq!(found.balances[0].before.outstanding.amount, "100.00");
    assert_eq!(found.balances[0].after.outstanding.amount, "0.00");
    assert!(fake.take_calls().is_empty());
}

fn draft_movement(amount: Option<&str>, allocations: Vec<AllocationInput>) -> PaymentBatchItem {
    PaymentBatchItem::New {
        movement: Box::new(NewCashMovementDraft {
            client: acme(),
            currency: "EUR".to_owned(),
            date: date("2027-01-10"),
            amounts: amount.map(|text| CashAmounts::Gross(text.to_owned())),
            rate: None,
            fee: None,
            method: None,
            reference: None,
            allocations,
        }),
    }
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey(text.to_owned())
}

#[test]
fn fr_batch_a_payment_without_an_amount_is_excluded_and_a_refused_one_fails_alone() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let advance = pay(&fake, &movement("EUR", "10", None)).unwrap();
    let request = PaymentBatchRequest {
        items: vec![
            draft_movement(None, Vec::new()),
            draft_movement(Some("100"), vec![on_invoice(&billed, "100")]),
            PaymentBatchItem::Existing {
                payment: PaymentId(advance.row.id.id),
                allocations: vec![on_invoice(&billed, "10")],
            },
        ],
    };
    let codec = Codec::default();

    let preview = batch::preview_payments(&fake.runner(), &request).unwrap();

    assert_eq!(
        preview.items[0],
        (1, BatchItemPlan::Excluded(ExclusionReason::AmountRequired))
    );
    assert!(matches!(preview.items[1].1, BatchItemPlan::Planned(_)));
    assert!(matches!(preview.items[2].1, BatchItemPlan::Planned(_)));

    let commit =
        |execution| batch::commit_payments(&fake.runner(), &codec, &request, &key("b1"), execution);
    let report = confirmed(commit).unwrap();

    let outcomes: Vec<_> = report
        .items
        .iter()
        .map(|item| (item.status, item.reason.as_deref()))
        .collect();
    assert_eq!(
        outcomes,
        [
            (BatchItemStatus::Excluded, Some("AMOUNT_REQUIRED")),
            (BatchItemStatus::Applied, None),
            (BatchItemStatus::Failed, Some("OVER_ALLOCATED_DOCUMENT")),
        ]
    );
    assert!(report.finished);
    assert_eq!(report.items[1].results[0].kind, RecordKind::Payment);
    assert_eq!(fake.data().payments.len(), 2);
    let again = commit(Execution::Confirm(PlanToken("f".repeat(64)))).unwrap();
    assert_eq!(again, Outcome::Applied(report.clone()));
    assert_eq!(fake.data().payments.len(), 2);
    assert_eq!(batch::get(&fake.runner(), report.id).unwrap(), report);
}

fn jobs(fake: &Fake, count: u16, status: &str) -> Vec<JobId> {
    let ids: Vec<JobId> = (0..count)
        .map(|n| {
            let mut bytes = [0x70; 16];
            bytes[14..].copy_from_slice(&n.to_be_bytes());
            JobId(RecordId::from_bytes(bytes))
        })
        .collect();
    fake.edit(|data| {
        for (n, id) in ids.iter().enumerate() {
            let mut row = job(1, "EUR", 1_000);
            row.id = *id;
            row.code = code(&format!("JB-{:06}", n + 100));
            row.status = status.to_owned();
            data.jobs.push(row);
        }
    });
    ids
}

fn selection(jobs: Vec<JobId>) -> InvoiceBatchRequest {
    InvoiceBatchRequest {
        selection: BatchSelection {
            jobs,
            ..BatchSelection::default()
        },
        components: Vec::new(),
    }
}

fn dry_run(fake: &Fake, request: &InvoiceBatchRequest) -> Result<Outcome<BatchReport>> {
    let codec = Codec::default();
    batch::commit_invoices(
        &fake.runner(),
        &codec,
        request,
        &key("b2"),
        Execution::DryRun,
    )
}

#[test]
fn fr_batch_more_than_500_jobs_is_refused_before_anything_is_planned() {
    let fake = world();
    let request = selection(jobs(&fake, 501, "delivered"));

    let too_large = BackendError::Rule(RuleViolation::BatchTooLarge);
    assert_eq!(
        batch::preview_invoices(&fake.runner(), &request).unwrap_err(),
        too_large
    );
    assert_eq!(dry_run(&fake, &request).unwrap_err(), too_large);
}

#[test]
fn fr_batch_a_selection_with_nothing_eligible_lists_why_and_is_empty_to_commit() {
    let fake = world();
    let open = jobs(&fake, 1, "in_progress");
    let request = selection(open.clone());

    let preview = batch::preview_invoices(&fake.runner(), &request).unwrap();

    assert!(preview.groups.is_empty());
    assert_eq!(preview.excluded, [(open[0], ExclusionReason::NotCompleted)]);
    let empty = BackendError::Rule(RuleViolation::BatchEmpty);
    assert_eq!(dry_run(&fake, &request).unwrap_err(), empty);
}

#[test]
fn fr_batch_a_client_selection_makes_one_draft_per_currency() {
    let fake = world();
    fake.edit(|data| {
        data.jobs = vec![job(1, "EUR", 1_000), job(2, "USD", 500), job(3, "EUR", 200)];
        data.jobs.push(job(4, "EUR", 1));
        data.jobs[3].status = "in_progress".to_owned();
    });
    let request = InvoiceBatchRequest {
        selection: BatchSelection {
            clients: vec![acme()],
            jobs: vec![job_id(1)],
            ..BatchSelection::default()
        },
        components: Vec::new(),
    };
    let codec = Codec::default();

    let preview = batch::preview_invoices(&fake.runner(), &request).unwrap();
    let report = confirmed(|execution| {
        batch::commit_invoices(&fake.runner(), &codec, &request, &key("b3"), execution)
    })
    .unwrap();

    assert_eq!(preview.groups.len(), 2);
    assert_eq!(preview.groups[0].lines_total.amount, "12.00");
    assert_eq!(preview.groups[0].jobs, [job_id(1), job_id(3)]);
    assert_eq!(report.kind, BatchKind::InvoiceDrafts);
    let statuses: Vec<_> = report.items.iter().map(|item| item.status).collect();
    use BatchItemStatus::{Applied, Excluded};
    assert_eq!(statuses, [Applied, Applied, Excluded]);
    assert_eq!(report.items[2].reason.as_deref(), Some("JOB_NOT_COMPLETED"));
    assert_eq!(fake.data().invoices.len(), 2);
}

fn legacy_row(status: &str, rate: Option<&str>) -> StoredLegacyInvoice {
    StoredLegacyInvoice {
        id: LegacyInvoiceId(id(0x90)),
        code: code("IV-000900"),
        client: acme(),
        status: status.to_owned(),
        currency: "USD".to_owned(),
        issue_on: date("2026-01-10"),
        total_minor: 5_000,
        base_currency: "EUR".to_owned(),
        base_total_minor: 4_600,
        fx_rate: rate.map(str::to_owned),
        created_at: now(),
        revision: 0,
    }
}

#[test]
fn fr_fin_01_a_legacy_paid_invoice_reads_settled_with_its_flags_and_is_not_written() {
    let fake = world();
    let billed = job_id(1);
    fake.edit(|data| {
        data.jobs = vec![job(1, "USD", 5_000)];
        data.legacy_invoices = vec![legacy_row("paid", None)];
        data.legacy_lines = vec![(
            LegacyInvoiceId(id(0x90)),
            StoredLegacyLine {
                position: 1,
                job: Some(billed),
                description: "Synthetic line".to_owned(),
                quantity: "1".to_owned(),
                unit_price_minor: 5_000,
                amount_minor: 5_000,
            },
        )];
        data.legacy_billing = vec![
            (billed, LegacyInvoiceId(id(0x90))),
            (billed, LegacyInvoiceId(id(0x91))),
        ];
    });
    let new = issued(&fake, "EUR", 1_000, None);
    fake.take_calls();

    let rows = invoices::list(
        &fake.runner(),
        &InvoiceQuery::default(),
        &PageRequest::default(),
    )
    .unwrap()
    .rows;
    let view = legacy::invoice(&fake.runner(), LegacyInvoiceId(id(0x90))).unwrap();

    assert_eq!(rows.len(), 2);
    let old = rows
        .iter()
        .find(|row| row.id.kind == RecordKind::LegacyInvoice)
        .unwrap();
    assert!(rows.iter().any(|row| row.id.id == new.id.0));
    assert_eq!(old.settlement, Some(SettlementState::Settled));
    assert_eq!(old.status, DocumentStatus::Issued);
    for flag in [
        FinanceFlag::LegacyRecord,
        FinanceFlag::LegacyPaidStatus,
        FinanceFlag::MissingRate,
        FinanceFlag::DuplicateBilling,
    ] {
        assert!(old.flags.contains(&flag), "{flag:?}");
        assert!(view.flags.contains(&flag), "{flag:?}");
    }
    assert_eq!(
        view.base_total,
        Availability::Unavailable(UnavailableReason::LegacyWithoutRate)
    );
    assert!(fake.take_calls().is_empty());
}

#[test]
fn fr_fin_01_the_invoice_list_pages_across_new_and_legacy_rows() {
    let fake = world();
    fake.edit(|data| data.legacy_invoices = vec![legacy_row("issued", Some("0.92"))]);
    issued(&fake, "EUR", 1_000, None);
    let one = PageRequest {
        limit: Some(1),
        cursor: None,
    };

    let first = invoices::list(&fake.runner(), &InvoiceQuery::default(), &one).unwrap();
    let rest = PageRequest {
        limit: Some(1),
        cursor: first.next.clone(),
    };
    let second = invoices::list(&fake.runner(), &InvoiceQuery::default(), &rest).unwrap();

    assert_ne!(first.rows[0].id, second.rows[0].id);
    assert_eq!(second.next, None);
}

#[test]
fn fr_fin_14_a_period_that_ends_before_it_starts_is_refused() {
    let refused = reports::summary(&world().runner(), &period("2027-02-01", "2027-01-31"));

    assert_eq!(
        refused.unwrap_err(),
        BackendError::Validation(FieldError {
            field: FieldId::SummaryTo,
            reason: FieldReason::DateOrder,
        })
    );
}

#[test]
fn fr_fin_14_an_unavailable_figure_is_exported_empty_with_its_reason() {
    let fake = world();
    let mut observed = movement("EUR", "1", None);
    observed.amounts = CashAmounts::NetOnly("95".to_owned());
    pay(&fake, &observed).unwrap();

    let report = ReportKind::Summary(period("2027-01-01", "2027-01-31"));
    let csv = exported(&fake, report, ExportFormat::Csv);

    let gross = ["gross_receipts", "base"];
    assert_eq!(cell(&csv, &gross, "amount"), "");
    assert_eq!(cell(&csv, &gross, "status"), "net_only_movement");
    assert_eq!(cell(&csv, &gross, "complete"), "false");
    assert_eq!(csv.file_name, "summary-2027-01-01_2027-01-31.csv");
}

#[test]
fn fr_fin_01_legacy_records_are_listed_in_the_account_and_leave_it_incomplete() {
    let fake = world();
    fake.edit(|data| {
        data.legacy_invoices = vec![legacy_row("paid", None)];
        data.legacy_payments = vec![StoredLegacyPayment {
            id: LegacyPaymentId(id(0x92)),
            code: code("PM-000900"),
            client: acme(),
            currency: "USD".to_owned(),
            amount_minor: 5_000,
            received_on: date("2026-01-20"),
            fee_kind: Some("bank".to_owned()),
            fee_minor: Some(100),
            created_at: now(),
            revision: 0,
        }];
    });
    let query = AccountQuery {
        client: acme(),
        as_of: None,
    };

    let account = accounts::client_account(&fake.runner(), &query).unwrap();
    let entries = accounts::account_activity(&fake.runner(), &query, &PageRequest::default())
        .unwrap()
        .rows;
    let paid_by = legacy::payment(&fake.runner(), LegacyPaymentId(id(0x92))).unwrap();

    assert!(!account.complete);
    assert!(account.balances.is_empty());
    assert_eq!((account.counts.invoices, account.counts.payments), (1, 1));
    let missing = Availability::Unavailable(UnavailableReason::LegacyWithoutRate);
    assert!(entries.iter().all(|entry| entry.base == missing));
    assert_eq!(paid_by.flags, [FinanceFlag::LegacyRecord]);
    assert!(matches!(paid_by.fee, Some(Availability::Available(_))));
}
