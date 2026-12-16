//! A draft that later operations left no room for still reads, so it can be
//! opened, changed or discarded; issuing it is refused. All data is synthetic.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use profile::isolated;
use wl_backend_api::{
    Amount, BackendError, CalculateInvoice, CivilDate, CivilDateTime, ClientId, ClientPatch,
    ComponentInput, ComponentKind, ComponentValue, CreditLineInput, CreditNoteId, CreditNotePatch,
    CreditNoteQuery, CreditNoteView, CreditScope, CrmBackend, Execution, FinanceBackend,
    InvoiceDetail, InvoiceDraftPatch, InvoiceId, InvoiceQuery, IssueCreditNote, IssueInvoice,
    ItemPricing, JobId, MinimumFee, MinimumFeeScope, NewClient, NewCreditNoteDraft,
    NewInvoiceDraft, NewJob, Outcome, PageRequest, PartyKind, Patch, PricingMode, RateChoice,
    Result, RuleViolation, VoidDocument, WorkBackend,
};
use wl_backend_local::GuiBackend;

const ISSUE_ON: &str = "2026-01-10";
const CREDITED_ON: &str = "2026-03-01";

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// Plans, then confirms what the plan showed.
fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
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

/// A completed flat job of `total` euros.
fn completed_job(gui: &GuiBackend, client: ClientId, total: &str) -> JobId {
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("EUR".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(total.into()),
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

/// An issued invoice of one flat job of `total` euros.
fn issued_invoice(gui: &GuiBackend, total: &str) -> InvoiceDetail {
    let client = client(gui);
    let job = completed_job(gui, client, total);
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: None,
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

fn lines(invoice: &InvoiceDetail, amount: &str) -> CreditScope {
    CreditScope::Lines(vec![CreditLineInput {
        invoice_line: invoice.lines[0].id,
        amount: amount.into(),
    }])
}

fn credit_draft(gui: &GuiBackend, invoice: &InvoiceDetail, scope: CreditScope) -> CreditNoteView {
    let draft = NewCreditNoteDraft {
        invoice: invoice.id,
        scope,
        notes: None,
    };
    gui.create_credit_note_draft(&draft, None).unwrap()
}

fn id(note: &CreditNoteView) -> CreditNoteId {
    CreditNoteId(note.row.id.id)
}

fn issue(gui: &GuiBackend, note: &CreditNoteView) -> CreditNoteView {
    let request = IssueCreditNote {
        document: profile::issuing::options(),
        issue_on: day(CREDITED_ON),
    };
    confirmed(|ex| {
        gui.issue_credit_note(
            id(note),
            note.row.revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

/// Both the plan and the confirmation of an issue answer `rule`.
fn assert_issue_refused(gui: &GuiBackend, note: &CreditNoteView, rule: RuleViolation) {
    let request = IssueCreditNote {
        document: profile::issuing::options(),
        issue_on: day(CREDITED_ON),
    };
    let refused = gui.issue_credit_note(
        id(note),
        note.row.revision,
        &request,
        None,
        Execution::DryRun,
        &wl_backend_api::CancelToken::default(),
    );
    assert_eq!(refused.unwrap_err(), BackendError::Rule(rule));
}

#[test]
fn fr_fin_05_a_credit_draft_over_its_line_still_reads_and_can_be_edited() {
    isolated(
        "fr_fin_05_a_credit_draft_over_its_line_still_reads_and_can_be_edited",
        |profile| {
            let gui = &profile.gui;
            let invoice = issued_invoice(gui, "100.00");
            let first = credit_draft(gui, &invoice, lines(&invoice, "60.00"));
            let second = credit_draft(gui, &invoice, lines(&invoice, "60.00"));
            issue(gui, &first);

            let stale = gui.credit_note(id(&second)).unwrap();

            assert_eq!(stale.lines, second.lines);
            assert_eq!(stale.totals, second.totals);
            assert_eq!(stale.row.total, None, "it cannot be credited as it is");
            let listed = gui
                .list_credit_notes(&CreditNoteQuery::default(), &PageRequest::default())
                .unwrap();
            assert!(listed.rows.contains(&stale.row));
            assert_issue_refused(gui, &stale, RuleViolation::CreditLineExceeded);

            let renoted = CreditNotePatch {
                notes: Patch::Set("kept".into()),
                scope: None,
            };
            let renoted = gui
                .update_credit_note_draft(id(&stale), stale.row.revision, &renoted)
                .unwrap();
            let fitted = CreditNotePatch {
                notes: Patch::Keep,
                scope: Some(lines(&invoice, "40.00")),
            };
            let fitted = gui
                .update_credit_note_draft(id(&renoted), renoted.row.revision, &fitted)
                .unwrap();
            assert!(fitted.row.total.is_some());
            issue(gui, &fitted);
        },
    );
}

#[test]
fn fr_fin_05_a_remainder_draft_with_nothing_left_reads_as_empty() {
    isolated(
        "fr_fin_05_a_remainder_draft_with_nothing_left_reads_as_empty",
        |profile| {
            let gui = &profile.gui;
            let invoice = issued_invoice(gui, "100.00");
            let remainder = credit_draft(gui, &invoice, CreditScope::Remainder);
            issue(gui, &credit_draft(gui, &invoice, lines(&invoice, "100.00")));

            let stale = gui.credit_note(id(&remainder)).unwrap();

            assert!(stale.lines.is_empty());
            assert_eq!(stale.totals.total.amount, "0.00");
            assert_eq!(stale.row.total, None);
            assert_issue_refused(gui, &stale, RuleViolation::CreditNothingLeft);
            gui.discard_credit_note_draft(id(&stale), stale.row.revision)
                .unwrap();
        },
    );
}

fn client_patch(gui: &GuiBackend, client: ClientId, patch: &ClientPatch) {
    let revision = gui.client(client).unwrap().revision;
    gui.update_client(client, revision, patch).unwrap();
}

/// The patch that gives a client a minimum fee per invoice, in euros.
fn minimum_fee(amount: &str) -> ClientPatch {
    let fee = MinimumFee {
        amount: Amount {
            currency: "EUR".into(),
            amount: amount.into(),
        },
        scope: MinimumFeeScope::Invoice,
    };
    ClientPatch {
        minimum_fee: Patch::Set(fee),
        ..ClientPatch::default()
    }
}

fn fixed_discount(amount: &str) -> ComponentInput {
    ComponentInput {
        kind: ComponentKind::Discount,
        label: "Discount".into(),
        value: ComponentValue::Fixed(amount.into()),
        taxable: false,
    }
}

/// A draft of a 10.00 job with a 50.00 discount, which only a client minimum
/// fee of 100.00 leaves room for, once `remove_fee` has taken that away.
fn assert_draft_without_its_minimum_fee_reads(gui: &GuiBackend, remove_fee: ClientPatch) {
    let client = client(gui);
    client_patch(gui, client, &minimum_fee("100.00"));
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![completed_job(gui, client, "10.00")],
        components: vec![fixed_discount("50.00")],
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    client_patch(gui, client, &remove_fee);
    let id = InvoiceId(draft.id.0);

    let stale = gui.invoice(id).unwrap();

    assert_eq!(stale.totals.lines_total.amount, "10.00");
    assert_eq!(stale.totals.net.amount, "-40.00");
    assert_eq!(stale.totals.total.amount, "-40.00");
    let listed = gui
        .list_invoices(&InvoiceQuery::default(), &PageRequest::default())
        .unwrap();
    assert_eq!(listed.rows[0].total, None, "it cannot be issued as it is");

    let refused = BackendError::Rule(RuleViolation::NegativeNet);
    let request = IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: None,
    };
    let calculated = gui.calculate_invoice(&CalculateInvoice::Draft(id));
    assert_eq!(calculated.unwrap_err(), refused);
    let issued = gui.issue_invoice(
        id,
        stale.revision,
        &request,
        None,
        Execution::DryRun,
        &wl_backend_api::CancelToken::default(),
    );
    assert_eq!(issued.unwrap_err(), refused);
    let renoted = InvoiceDraftPatch {
        notes: Patch::Set("kept".into()),
        ..InvoiceDraftPatch::default()
    };
    let saved = gui.update_invoice_draft(id, stale.revision, &renoted);
    assert_eq!(saved.unwrap_err(), refused);

    let fitted = InvoiceDraftPatch {
        components: Some(vec![fixed_discount("5.00")]),
        ..InvoiceDraftPatch::default()
    };
    let fitted = gui
        .update_invoice_draft(id, stale.revision, &fitted)
        .unwrap();
    assert_eq!(fitted.totals.total.amount, "5.00");
}

#[test]
fn fr_fin_15_a_draft_whose_minimum_fee_was_cleared_still_reads() {
    isolated(
        "fr_fin_15_a_draft_whose_minimum_fee_was_cleared_still_reads",
        |profile| {
            let clear = ClientPatch {
                minimum_fee: Patch::Clear,
                ..ClientPatch::default()
            };
            assert_draft_without_its_minimum_fee_reads(&profile.gui, clear);
        },
    );
}

#[test]
fn fr_fin_02_a_correction_that_no_longer_calculates_stores_nothing() {
    isolated(
        "fr_fin_02_a_correction_that_no_longer_calculates_stores_nothing",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            client_patch(gui, client, &minimum_fee("100.00"));
            let draft = NewInvoiceDraft {
                client,
                currency: "EUR".into(),
                jobs: vec![completed_job(gui, client, "10.00")],
                components: vec![fixed_discount("50.00")],
                notes: None,
                due_on: None,
            };
            let draft = gui.create_invoice_draft(&draft, None).unwrap();
            let id = InvoiceId(draft.id.0);
            let request = IssueInvoice {
                document: profile::issuing::options(),
                issue_on: day(ISSUE_ON),
                due_on: None,
                rate: None,
            };
            let issued = confirmed(|ex| {
                gui.issue_invoice(
                    id,
                    draft.revision,
                    &request,
                    None,
                    ex,
                    &wl_backend_api::CancelToken::default(),
                )
            });
            let void = VoidDocument {
                voided_on: day(CREDITED_ON),
                reason: "Synthetic".into(),
            };
            let voided = confirmed(|ex| gui.void_invoice(id, issued.revision, &void, ex));
            let clear = ClientPatch {
                minimum_fee: Patch::Clear,
                ..ClientPatch::default()
            };
            client_patch(gui, client, &clear);

            let corrected = gui.correct_invoice(id, voided.revision, None);

            assert_eq!(
                corrected.unwrap_err(),
                BackendError::Rule(RuleViolation::NegativeNet)
            );
            let listed = gui
                .list_invoices(&InvoiceQuery::default(), &PageRequest::default())
                .unwrap();
            assert_eq!(listed.rows.len(), 1);
        },
    );
}
