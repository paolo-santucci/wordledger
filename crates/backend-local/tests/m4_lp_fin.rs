//! LP requirements FR-FIN-03, FR-FIN-06, FR-FIN-07 and FR-FIN-13 through the
//! application operations over a local profile. The test names carry the LP
//! numbering, not the FR-01 to FR-55 numbering of the M4 specification.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use profile::isolated;
use wl_backend_api::{
    AllocationInput, Amount, Availability, BackendError, BatchItemPlan, BatchItemStatus,
    BatchSelection, CashAmounts, CashQuery, CashView, CivilDate, CivilDateTime, ClientId,
    ComponentInput, ComponentKind, ComponentKindView, ComponentValue, CreditLineInput,
    CreditNoteId, CreditScope, CrmBackend, DocumentKind, DocumentTarget, ExclusionReason,
    Execution, FeeInput, FinanceBackend, FinanceSettingsAdmin, FinancialPreview, IdempotencyKey,
    InvoiceBatchRequest, InvoiceDetail, InvoiceQuery, IssueCreditNote, IssueInvoice, ItemPricing,
    JobId, MinimumFee, MinimumFeeScope, NewCashMovement, NewCashMovementDraft, NewClient,
    NewCreditNoteDraft, NewInvoiceDraft, NewJob, NewUnit, NumberingInput, Outcome, PageRequest,
    PartyKind, PaymentBatchItem, PaymentBatchRequest, PaymentId, PricingBackend, PricingMode,
    RateChoice, RateInput, RateSource, ResetPeriod, Result, SummaryQuery, UnitId, UnitKind,
    UserConfirmed, WorkBackend,
};
use wl_backend_local::GuiBackend;

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-01";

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

fn new_client(name: &str, minimum_fee: Option<MinimumFee>) -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: name.into(),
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
        minimum_fee,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

fn client(gui: &GuiBackend) -> ClientId {
    let client = new_client("Synthetic", None);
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

fn per_unit(unit: UnitId, quantity: &str, rate: &str) -> ItemPricing {
    ItemPricing {
        mode: PricingMode::PerUnit,
        unit: Some(unit),
        quantity: Some(quantity.into()),
        conversion: None,
        rate: RateChoice::Manual(rate.into()),
    }
}

fn open_job(gui: &GuiBackend, client: ClientId, currency: &str, pricing: ItemPricing) -> JobId {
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
    gui.create_job(&job, None).unwrap().id
}

fn completed_job(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    pricing: ItemPricing,
) -> JobId {
    let id = open_job(gui, client, currency, pricing);
    let completed = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    let revision = gui.job(id).unwrap().revision;
    gui.complete_job(id, revision, completed).unwrap();
    id
}

fn draft(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    jobs: Vec<JobId>,
    components: Vec<ComponentInput>,
) -> InvoiceDetail {
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs,
        components,
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

fn entered(rate: &str, on: &str) -> RateInput {
    RateInput {
        rate: rate.into(),
        rate_on: day(on),
        catalogue_rate: None,
    }
}

fn issue_on(
    gui: &GuiBackend,
    draft: &InvoiceDetail,
    on: &str,
    rate: Option<&str>,
) -> InvoiceDetail {
    let request = IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(on),
        due_on: None,
        rate: rate.map(|rate| entered(rate, on)),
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

/// An issued EUR invoice of one flat job, dated `on`.
fn eur_invoice(gui: &GuiBackend, client: ClientId, on: &str) -> InvoiceDetail {
    let job = completed_job(gui, client, "EUR", flat("100.00"));
    let draft = draft(gui, client, "EUR", vec![job], Vec::new());
    issue_on(gui, &draft, on, None)
}

fn to_invoice(invoice: &InvoiceDetail, amount: &str) -> AllocationInput {
    AllocationInput {
        document: DocumentTarget::Invoice(invoice.id),
        document_amount: amount.into(),
        cash_amount: None,
        effective_on: None,
    }
}

fn movement(
    client: ClientId,
    currency: &str,
    gross: &str,
    rate: Option<&str>,
    allocations: Vec<AllocationInput>,
) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: currency.into(),
        date: day(PAID_ON),
        amounts: CashAmounts::Gross(gross.into()),
        rate: rate.map(|rate| entered(rate, PAID_ON)),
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

fn invoice_count(gui: &GuiBackend) -> usize {
    let page = gui.list_invoices(&InvoiceQuery::default(), &PageRequest::default());
    page.unwrap().rows.len()
}

fn payment_count(gui: &GuiBackend) -> usize {
    let page = gui.list_payments(&CashQuery::default(), &PageRequest::default());
    page.unwrap().rows.len()
}

// FR-FIN-03: numbering.

fn sequence(
    client: Option<ClientId>,
    prefix: &str,
    suffix: &str,
    reset: ResetPeriod,
) -> NumberingInput {
    NumberingInput {
        kind: DocumentKind::Invoice,
        client,
        prefix: prefix.into(),
        suffix: suffix.into(),
        min_digits: 3,
        reset,
    }
}

#[test]
fn fr_fin_03_global_and_client_sequences_apply_prefix_suffix_and_reset() {
    isolated(
        "fr_fin_03_global_and_client_sequences_apply_prefix_suffix_and_reset",
        |profile| {
            let gui = &profile.gui;
            let (other, own) = (client(gui), client(gui));
            let global = sequence(None, "INV-{YYYY}{MM}-", "/A", ResetPeriod::Monthly);
            gui.define_numbering(&global).unwrap();
            let yearly = sequence(Some(own), "OWN-{YYYY}-", "", ResetPeriod::Yearly);
            gui.define_numbering(&yearly).unwrap();

            let numbers = [
                (other, "2025-01-10"),
                (other, "2025-01-20"),
                (own, "2025-01-21"),
                (other, "2025-02-10"),
                (own, "2025-02-11"),
                (own, "2026-01-12"),
            ]
            .map(|(client, on)| eur_invoice(gui, client, on).number.unwrap());

            assert_eq!(
                numbers,
                [
                    "INV-202501-001/A",
                    "INV-202501-002/A",
                    "OWN-2025-001",
                    "INV-202502-001/A",
                    "OWN-2025-002",
                    "OWN-2026-001",
                ]
            );
        },
    );
}

// FR-FIN-06: components.

fn component(kind: ComponentKind, value: ComponentValue, taxable: bool) -> ComponentInput {
    ComponentInput {
        kind,
        label: "Synthetic".into(),
        value,
        taxable,
    }
}

#[test]
fn fr_fin_06_posted_components_keep_order_basis_rounding_and_taxable_flag() {
    isolated(
        "fr_fin_06_posted_components_keep_order_basis_rounding_and_taxable_flag",
        |profile| {
            let gui = &profile.gui;
            let minimum = MinimumFee {
                amount: Amount {
                    currency: "EUR".into(),
                    amount: "100.05".into(),
                },
                scope: MinimumFeeScope::Invoice,
            };
            let client = new_client("Synthetic", Some(minimum));
            let client = gui.create_client(&client, None).unwrap().id;
            let job = completed_job(gui, client, "EUR", flat("90.00"));
            let percent = |value: &str| ComponentValue::Percent(value.into());
            let fixed = |value: &str| ComponentValue::Fixed(value.into());
            // Entered against the order of the stages.
            let components = vec![
                component(ComponentKind::Expense, fixed("5.00"), false),
                component(ComponentKind::Tax, percent("22"), false),
                component(ComponentKind::Adjustment, fixed("-1.00"), false),
                component(ComponentKind::Expense, fixed("2.00"), true),
                component(ComponentKind::Discount, percent("10"), false),
                component(ComponentKind::Markup, percent("10"), false),
                component(ComponentKind::Tax, percent("4"), false),
            ];
            let draft = draft(gui, client, "EUR", vec![job], components);

            let posted = issue_on(gui, &draft, ISSUE_ON, None);

            let totals = gui.invoice(posted.id).unwrap().totals;
            let observed: Vec<_> = totals
                .components
                .iter()
                .map(|found| {
                    (
                        found.position,
                        found.kind,
                        found.taxable,
                        found.basis.amount.as_str(),
                        found.amount.amount.as_str(),
                    )
                })
                .collect();
            use ComponentKindView as K;
            // Discount and markup share 100.05; 10.005 rounds half up. The
            // taxes share 102.05 and are not compounded.
            assert_eq!(
                observed,
                [
                    (1, K::MinimumFee, false, "90.00", "10.05"),
                    (2, K::Discount, false, "100.05", "-10.01"),
                    (3, K::Markup, false, "100.05", "10.01"),
                    (4, K::Expense, true, "100.05", "2.00"),
                    (5, K::Tax, false, "102.05", "22.45"),
                    (6, K::Tax, false, "102.05", "4.08"),
                    (7, K::Expense, false, "128.58", "5.00"),
                    (8, K::Adjustment, false, "128.58", "-1.00"),
                ]
            );
            assert_eq!(totals.total.amount, "132.58");
        },
    );
}

// FR-FIN-07: what every posted record stores.

fn money(amount: &Amount) -> (&str, &str) {
    (amount.currency.as_str(), amount.amount.as_str())
}

fn known(value: &Availability<Amount>) -> (&str, &str) {
    match value {
        Availability::Available(amount) => money(amount),
        Availability::Unavailable(reason) => panic!("unavailable: {reason:?}"),
    }
}

#[test]
fn fr_fin_07_every_posted_record_reads_back_currency_scale_quantity_rate_and_fx() {
    isolated(
        "fr_fin_07_every_posted_record_reads_back_currency_scale_quantity_rate_and_fx",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let unit = NewUnit {
                kind: UnitKind::Words,
                name: "word".into(),
            };
            let unit =
                applied(gui.create_unit(&unit, None, Execution::Owner(UserConfirmed::by_owner())))
                    .id;
            // JPY has no minor unit.
            let jobs = vec![completed_job(
                gui,
                client,
                "JPY",
                per_unit(unit, "1250", "12.5"),
            )];
            let draft = draft(gui, client, "JPY", jobs, Vec::new());
            let invoice = issue_on(gui, &draft, ISSUE_ON, Some("0.006"));
            let allocations = vec![to_invoice(&invoice, "15625")];
            let mut paid = movement(client, "JPY", "15625", Some("0.007"), allocations);
            paid.fee = Some(FeeInput {
                currency: "JPY".into(),
                amount: "100".into(),
                fee_on: day(PAID_ON),
                rate: Some(entered("0.007", PAID_ON)),
            });
            let payment = pay(gui, &paid);
            let note = NewCreditNoteDraft {
                invoice: invoice.id,
                scope: CreditScope::Lines(vec![CreditLineInput {
                    invoice_line: invoice.lines[0].id,
                    amount: "625".into(),
                }]),
                notes: None,
            };
            let note = gui.create_credit_note_draft(&note, None).unwrap();
            let note_id = CreditNoteId(note.row.id.id);
            let request = IssueCreditNote {
                document: profile::issuing::options(),
                issue_on: day("2026-02-15"),
            };
            confirmed(|ex| {
                gui.issue_credit_note(
                    note_id,
                    note.row.revision,
                    &request,
                    None,
                    ex,
                    &wl_backend_api::CancelToken::default(),
                )
            });
            let to_note = AllocationInput {
                document: DocumentTarget::CreditNote(note_id),
                document_amount: "625".into(),
                cash_amount: None,
                effective_on: None,
            };
            let refund = movement(client, "JPY", "625", Some("0.008"), vec![to_note]);
            let refund = confirmed(|ex| gui.record_refund(&refund, None, ex));

            let invoice = gui.invoice(invoice.id).unwrap();
            let note = gui.credit_note(note_id).unwrap();
            let payment = gui.payment(PaymentId(payment.row.id.id)).unwrap();

            let line = &invoice.lines[0];
            assert_eq!(line.quantity, "1250");
            assert_eq!(line.rate.as_deref(), Some("12.5"));
            assert_eq!(line.unit.as_deref(), Some("word"));
            assert_eq!(money(&line.amount), ("JPY", "15625"));
            assert_eq!(money(&invoice.totals.total), ("JPY", "15625"));
            assert_eq!(
                money(invoice.base_total.as_ref().unwrap()),
                ("EUR", "93.75")
            );
            assert_eq!(money(&note.lines[0].amount), ("JPY", "625"));
            assert_eq!(money(&note.totals.total), ("JPY", "625"));
            assert_eq!(money(note.base_total.as_ref().unwrap()), ("EUR", "3.75"));
            assert_eq!(known(&payment.row.gross), ("JPY", "15625"));
            assert_eq!(known(&payment.base_gross), ("EUR", "109.38"));
            let fee = payment.fee.as_ref().unwrap();
            assert_eq!(money(&fee.amount), ("JPY", "100"));
            assert_eq!(money(&fee.base), ("EUR", "0.70"));
            assert_eq!(known(&refund.row.gross), ("JPY", "625"));
            assert_eq!(known(&refund.base_gross), ("EUR", "5.00"));
            let legs = |cash: &CashView| -> Vec<_> {
                let legs = cash.settlements.iter().flat_map(|found| &found.legs);
                let mut legs: Vec<_> = legs
                    .map(|leg| {
                        let (currency, amount) = money(&leg.amount);
                        let (base, share) = known(&leg.posted_share);
                        [currency, amount, base, share].map(str::to_owned)
                    })
                    .collect();
                legs.sort();
                legs
            };
            assert_eq!(
                legs(&payment),
                [
                    ["JPY", "15625", "EUR", "109.38"],
                    ["JPY", "15625", "EUR", "93.75"]
                ]
            );
            assert_eq!(
                legs(&refund),
                [["JPY", "625", "EUR", "3.75"], ["JPY", "625", "EUR", "5.00"]]
            );
            let rates = [
                (&invoice.rate, "0.006"),
                (&note.rate, "0.006"),
                (&payment.rate, "0.007"),
                (&fee.rate, "0.007"),
                (&refund.rate, "0.008"),
            ];
            for (rate, expected) in rates {
                let rate = rate.as_ref().expect("a stored snapshot");
                assert_eq!(
                    (rate.currency.as_str(), rate.base_currency.as_str()),
                    ("JPY", "EUR")
                );
                assert_eq!(
                    (rate.rate.as_str(), rate.source),
                    (expected, RateSource::Entered)
                );
            }
        },
    );
}

#[test]
fn fr_fin_07_mixed_currencies_are_never_summed_without_a_conversion() {
    isolated(
        "fr_fin_07_mixed_currencies_are_never_summed_without_a_conversion",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let eur = eur_invoice(gui, client, ISSUE_ON);
            let job = completed_job(gui, client, "USD", flat("100.00"));
            let usd = draft(gui, client, "USD", vec![job], Vec::new());
            issue_on(gui, &usd, ISSUE_ON, Some("0.92"));
            // One USD amount against a EUR invoice, with no EUR amount given.
            let allocations = vec![to_invoice(&eur, "100.00")];
            let unconverted = movement(client, "USD", "100.00", Some("0.95"), allocations);

            let refused = gui.record_payment(&unconverted, None, Execution::DryRun);
            let query = SummaryQuery {
                from: day("2026-01-01"),
                to: day("2026-12-31"),
                client: None,
            };
            let turnover = gui.financial_summary(&query).unwrap().net_turnover;

            assert!(
                matches!(
                    refused,
                    Err(BackendError::Validation(_) | BackendError::Rule(_))
                ),
                "{refused:?}"
            );
            assert_eq!(payment_count(gui), 0);
            let mut native: Vec<_> = turnover.by_currency.iter().map(money).collect();
            native.sort();
            assert_eq!(native, [("EUR", "100.00"), ("USD", "100.00")]);
            assert_eq!(known(&turnover.base), ("EUR", "192.00"));
        },
    );
}

// FR-FIN-13: batches.

#[test]
fn fr_fin_13_an_invoice_batch_previews_and_writes_only_when_confirmed() {
    isolated(
        "fr_fin_13_an_invoice_batch_previews_and_writes_only_when_confirmed",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let done = completed_job(gui, client, "EUR", flat("100.00"));
            let open = open_job(gui, client, "EUR", flat("50.00"));
            let request = InvoiceBatchRequest {
                selection: BatchSelection {
                    jobs: vec![done, open],
                    ..BatchSelection::default()
                },
                components: Vec::new(),
            };
            let key = IdempotencyKey("fr-fin-13-preview".into());

            let preview = gui.preview_invoice_batch(&request).unwrap();
            let planned = gui.commit_invoice_batch(&request, &key, Execution::DryRun);
            let unconfirmed = gui.commit_invoice_batch(&request, &key, Execution::Unconfirmed);

            assert_eq!(preview.groups.len(), 1);
            assert_eq!(preview.groups[0].jobs, [done]);
            assert_eq!(preview.excluded, [(open, ExclusionReason::NotCompleted)]);
            let Ok(Outcome::Planned(plan)) = planned else {
                panic!("no plan: {planned:?}");
            };
            assert_eq!(
                plan.financial,
                Some(Box::new(FinancialPreview::InvoiceBatch(preview)))
            );
            assert_eq!(
                unconfirmed.map(drop),
                Err(BackendError::ConfirmationRequired)
            );
            assert_eq!(invoice_count(gui), 0);
        },
    );
}

#[test]
fn fr_fin_13_an_invoice_batch_reports_every_item_and_replays_its_key() {
    isolated(
        "fr_fin_13_an_invoice_batch_reports_every_item_and_replays_its_key",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let done = completed_job(gui, client, "EUR", flat("100.00"));
            let open = open_job(gui, client, "EUR", flat("50.00"));
            let request = InvoiceBatchRequest {
                selection: BatchSelection {
                    jobs: vec![done, open],
                    ..BatchSelection::default()
                },
                components: Vec::new(),
            };
            let key = IdempotencyKey("fr-fin-13-replay".into());

            let (report, replayed) =
                confirmed_then_resent(|ex| gui.commit_invoice_batch(&request, &key, ex));

            let statuses: Vec<_> = report
                .items
                .iter()
                .map(|item| (item.position, item.status, item.reason.as_deref()))
                .collect();
            assert_eq!(
                statuses,
                [
                    (1, BatchItemStatus::Applied, None),
                    (
                        2,
                        BatchItemStatus::Excluded,
                        Some(ExclusionReason::NotCompleted.code())
                    ),
                ]
            );
            assert_eq!(report.items[0].results.len(), 1);
            assert_eq!(replayed, report);
            assert_eq!(gui.batch(report.id).unwrap(), report);
            assert_eq!(invoice_count(gui), 1);
        },
    );
}

#[test]
fn fr_fin_13_mass_payment_linking_isolates_a_failed_item_and_replays_without_duplicates() {
    isolated(
        "fr_fin_13_mass_payment_linking_isolates_a_failed_item_and_replays_without_duplicates",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let first = eur_invoice(gui, client, ISSUE_ON);
            let second = eur_invoice(gui, client, ISSUE_ON);
            let unallocated = || {
                let payment = movement(client, "EUR", "100.00", None, Vec::new());
                PaymentId(pay(gui, &payment).row.id.id)
            };
            let payments = [unallocated(), unallocated(), unallocated()];
            let link = |payment, invoice: &InvoiceDetail| PaymentBatchItem::Existing {
                payment,
                allocations: vec![to_invoice(invoice, "100.00")],
            };
            let no_amount = NewCashMovementDraft {
                client,
                currency: "EUR".into(),
                date: day(PAID_ON),
                amounts: None,
                rate: None,
                fee: None,
                method: None,
                reference: None,
                allocations: Vec::new(),
            };
            let request = PaymentBatchRequest {
                items: vec![
                    link(payments[0], &first),
                    // The invoice is fully allocated by then.
                    link(payments[1], &first),
                    PaymentBatchItem::New {
                        movement: Box::new(no_amount),
                    },
                    link(payments[2], &second),
                ],
            };
            let key = IdempotencyKey("fr-fin-13-linking".into());

            let preview = gui.preview_payment_batch(&request).unwrap();
            let planned: Vec<_> = preview
                .items
                .iter()
                .map(|(position, plan)| (*position, matches!(plan, BatchItemPlan::Planned(_))))
                .collect();
            assert_eq!(planned, [(1, true), (2, true), (3, false), (4, true)]);
            assert_eq!(
                preview.items[2].1,
                BatchItemPlan::Excluded(ExclusionReason::AmountRequired)
            );
            let allocated = payments.map(|id| gui.payment(id).unwrap().settlements.len());
            assert_eq!(allocated, [0, 0, 0], "a preview writes nothing");

            let (report, replayed) =
                confirmed_then_resent(|ex| gui.commit_payment_batch(&request, &key, ex));

            let statuses: Vec<_> = report.items.iter().map(|item| item.status).collect();
            use BatchItemStatus::{Applied, Excluded, Failed};
            assert_eq!(statuses, [Applied, Failed, Excluded, Applied]);
            assert!(report.items[1].reason.is_some(), "a failure names its rule");
            assert!(report.items[1].results.is_empty());
            assert_eq!(replayed, report);
            assert_eq!(gui.batch(report.id).unwrap(), report);
            assert_eq!(payment_count(gui), 3);
            let allocations = payments.map(|id| gui.payment(id).unwrap().settlements.len());
            assert_eq!(allocations, [1, 0, 1]);
        },
    );
}

/// Plans and confirms, then sends the very same request again, as a client
/// that lost the answer does.
fn confirmed_then_resent<T: std::fmt::Debug>(
    run: impl Fn(Execution) -> Result<Outcome<T>>,
) -> (T, T) {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    let confirm = Execution::Confirm(plan.token);
    (applied(run(confirm.clone())), applied(run(confirm)))
}
