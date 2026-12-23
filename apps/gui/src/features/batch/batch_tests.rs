//! Batch invoicing and batch payments (V79, V80): the preview lists what is
//! taken and what is left out, the commit is explicit, the report stays
//! readable and a retry cannot apply an item twice.

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::handle;
use crate::features::Feature;
use crate::features::catalog::harness::{Frame, Screen};
use crate::worker::Command;

pub(super) fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn money(amount: &str) -> Amount {
    Amount {
        currency: "EUR".to_owned(),
        amount: amount.to_owned(),
    }
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn reference(kind: RecordKind, n: u8, code: &str) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(code.to_owned()),
        number: None,
    }
}

pub(super) fn new_client() -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: "Aster".to_owned(),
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
        currency: Some("EUR".to_owned()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

pub(super) fn preview(client: ClientId, grouped: bool) -> InvoiceBatchPreview {
    let totals = InvoiceTotalsView {
        lines_total: money("120.00"),
        components: Vec::new(),
        net: money("120.00"),
        tax_basis: money("0.00"),
        tax_total: money("0.00"),
        total: money("120.00"),
        calc_policy: "v1".to_owned(),
    };
    let group = DraftGroup {
        client,
        currency: "EUR".to_owned(),
        jobs: vec![JobId(id(2))],
        lines_total: money("120.00"),
        totals,
    };
    InvoiceBatchPreview {
        groups: grouped.then_some(group).into_iter().collect(),
        excluded: vec![(JobId(id(3)), ExclusionReason::AlreadyBilled)],
    }
}

fn report(items: Vec<BatchItemReport>) -> BatchReport {
    BatchReport {
        id: BatchId(id(9)),
        code: "BT-1".to_owned(),
        kind: BatchKind::InvoiceDrafts,
        finished: true,
        items,
    }
}

fn items() -> Vec<BatchItemReport> {
    let item = |position, status, reason: Option<&str>| BatchItemReport {
        position,
        status,
        results: Vec::new(),
        reason: reason.map(str::to_owned),
    };
    let mut applied = item(1, BatchItemStatus::Applied, None);
    applied.results = vec![reference(RecordKind::Invoice, 5, "IV-7")];
    vec![
        applied,
        item(2, BatchItemStatus::Failed, Some("JOB_ALREADY_BILLED")),
    ]
}

type Committed = Result<Outcome<BatchReport>>;

fn planned(operation: OperationId, financial: FinancialPreview) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: Some(Box::new(financial)),
        provisional: Vec::new(),
        token: PlanToken("a".repeat(64)),
    }
}

fn invoice_plan(client: ClientId) -> Committed {
    Ok(Outcome::Planned(planned(
        OperationId::BatchInvoiceCommit,
        FinancialPreview::InvoiceBatch(preview(client, true)),
    )))
}

/// The window over the module and the scripted mock behind its worker.
struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
}

impl Desk {
    fn new(language: Language) -> Self {
        Self {
            screen: Screen::windowed(language, 1440.0, 900.0),
            model: Model::default(),
            backend: MockBackend::new(),
        }
    }

    /// Answers what was asked for until nothing more is.
    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Batch(tag, request) = command else {
                    panic!("only batch commands");
                };
                self.model.apply(tag, handle(&self.backend, request));
            }
        }
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn type_into(&mut self, context: &'static str, n: &str, text: &str) {
        let label = self.screen.tr(context).replace("{n}", n);
        self.sync();
        self.screen.enter(&mut self.model, &label, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    /// Whether Tab stops on the control; it never stops on a disabled one.
    fn can(&mut self, context: &'static str) -> bool {
        let name = self.screen.tr(context);
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        (0..80).any(|_| {
            self.screen.frame(&mut self.model, vec![tab.clone()]);
            self.screen.settle(&mut self.model).focused == name
        })
    }

    fn asked(&self, method: &str) -> Vec<String> {
        self.backend
            .calls()
            .into_iter()
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }
}

/// The invoicing wizard with one client selected and its preview shown.
fn previewed(language: Language, grouped: bool) -> (Desk, ClientId, Frame) {
    let mut desk = Desk::new(language);
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    desk.press("batch.add.client");
    desk.press_named(&format!("Aster · {}", client.code));
    desk.backend.queue(
        "preview_invoice_batch",
        Ok::<_, BackendError>(preview(client.id, grouped)),
    );
    let frame = desk.press("batch.preview");
    (desk, client.id, frame)
}

fn reviewed() -> (Desk, ClientId) {
    let (mut desk, client, _) = previewed(Language::En, true);
    desk.backend
        .queue("commit_invoice_batch", invoice_plan(client));
    desk.press("batch.review");
    (desk, client)
}

fn commit(desk: &mut Desk, result: Committed) -> Frame {
    desk.backend.queue("commit_invoice_batch", result);
    desk.press("batch.invoices.confirm")
}

#[test]
fn the_preview_lists_included_and_excluded_ids_with_reasons() {
    for language in [Language::It, Language::En] {
        let (mut desk, _, frame) = previewed(language, true);
        for n in [2, 3] {
            let job = id(n).to_string();
            assert!(frame.shows(&job), "{job}: {:?}", frame.texts);
        }
        assert!(frame.shows("Aster"), "{:?}", frame.texts);
        assert!(desk.shows(&frame, "invoices.exclusion.job_already_billed"));
        assert!(desk.can("batch.review"));
        assert!(!desk.can("batch.invoices.confirm"), "no plan yet");
        assert!(desk.asked("commit_invoice_batch").is_empty());
    }
}

#[test]
fn only_excluded_jobs_leave_the_commit_unavailable() {
    let (mut desk, _, frame) = previewed(Language::En, false);
    assert!(desk.shows(&frame, "batch.nothing_included"));
    assert!(desk.shows(&frame, "invoices.exclusion.job_already_billed"));
    assert!(!desk.can("batch.review"));
    assert!(!desk.can("batch.invoices.confirm"));
    assert!(desk.asked("commit_invoice_batch").is_empty());
}

#[test]
fn a_stale_preview_is_a_conflict_and_the_selection_is_kept() {
    let (mut desk, _) = reviewed();
    let frame = commit(&mut desk, Err(BackendError::PlanStale));
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("batch.invoices.confirm"));
    desk.press("shell.conflict.keep");
    assert!(desk.model.is_dirty(), "the selection is kept");
    assert!(desk.can("batch.preview"));
}

#[test]
fn a_failed_item_shows_its_status_and_reason_in_words() {
    for language in [Language::It, Language::En] {
        let (mut desk, client, _) = previewed(language, true);
        desk.backend
            .queue("commit_invoice_batch", invoice_plan(client));
        desk.press("batch.review");
        let applied: Committed = Ok(Outcome::Applied(report(items())));
        let frame = commit(&mut desk, applied);
        for context in [
            "batch.status.applied",
            "batch.status.failed",
            "rule.job_already_billed",
        ] {
            assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
        }
        assert!(frame.shows("IV-7"), "{:?}", frame.texts);
        assert!(!desk.model.is_dirty());
    }
}

#[test]
fn a_retry_sends_the_same_key_and_token_again() {
    let (mut desk, _) = reviewed();
    commit(&mut desk, Err(BackendError::Storage));
    assert!(!desk.can("batch.invoices.confirm"), "only the same batch");
    assert!(!desk.can("batch.add.client"), "the entries are locked");
    desk.backend.queue(
        "commit_invoice_batch",
        Ok::<_, BackendError>(Outcome::Applied(report(items()))),
    );
    let frame = desk.press("batch.retry");
    assert!(
        desk.shows(&frame, "batch.status.failed"),
        "{:?}",
        frame.texts
    );
    let sent = desk.asked("commit_invoice_batch");
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(sent[1].contains("Confirm"), "{sent:?}");
    assert!(sent[1].contains("gui-"), "{sent:?}");
    assert_eq!(sent[1], sent[2], "same request, key and token");
}

#[test]
fn a_report_can_be_reopened() {
    let (mut desk, _) = reviewed();
    commit(&mut desk, Ok(Outcome::Applied(report(items()))));
    desk.press("batch.report.close");
    desk.backend
        .queue("batch", Ok::<_, BackendError>(report(items())));
    let name = desk
        .screen
        .tr("batch.report.open")
        .replace("{code}", "BT-1");
    let frame = desk.press_named(&name);
    assert!(
        desk.shows(&frame, "batch.status.failed"),
        "{:?}",
        frame.texts
    );
    assert_eq!(desk.asked("batch").len(), 1);
}

#[test]
fn a_report_that_cannot_be_read_again_offers_a_retry() {
    let (mut desk, _) = reviewed();
    commit(&mut desk, Ok(Outcome::Applied(report(items()))));
    desk.press("batch.report.close");
    desk.backend
        .queue("batch", Err::<BatchReport, _>(BackendError::Storage));
    let name = desk
        .screen
        .tr("batch.report.open")
        .replace("{code}", "BT-1");
    desk.press_named(&name);
    desk.backend
        .queue("batch", Ok::<_, BackendError>(report(items())));
    let frame = desk.press("shell.state.retry");
    assert!(
        desk.shows(&frame, "batch.status.failed"),
        "{:?}",
        frame.texts
    );
    assert_eq!(desk.asked("batch").len(), 2);
}

pub(super) fn invoice_row(n: u8, client: ClientId) -> InvoiceRow {
    let mut id = reference(RecordKind::Invoice, n, &format!("IV-{n}"));
    id.number = Some(format!("2026-{n}"));
    InvoiceRow {
        id,
        client,
        client_name: "Aster".to_owned(),
        status: DocumentStatus::Issued,
        settlement: Some(SettlementState::Open),
        overdue: false,
        currency: "EUR".to_owned(),
        issue_on: Some(day("2026-04-01")),
        due_on: None,
        total: Some(money("120.00")),
        outstanding: Some(money("120.00")),
        flags: Vec::new(),
        revision: 1,
    }
}

fn add_invoice(desk: &mut Desk, n: u8) {
    desk.backend.queue(
        "list_invoices",
        Ok::<_, BackendError>(Page {
            rows: vec![invoice_row(n, ClientId(id(1)))],
            next: None,
            total: None,
        }),
    );
    desk.press("batch.add.invoice");
    desk.press_named(&format!("2026-{n} · Aster · 120.00 EUR"));
}

#[test]
fn a_receipt_without_a_typed_amount_is_left_out_and_blocks_the_commit() {
    let mut desk = Desk::new(Language::En);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-10")));
    desk.press("batch.tab.payments");
    add_invoice(&mut desk, 1);
    desk.backend.queue(
        "preview_payment_batch",
        Ok::<_, BackendError>(PaymentBatchPreview {
            items: vec![(1, BatchItemPlan::Excluded(ExclusionReason::AmountRequired))],
        }),
    );
    let frame = desk.press("batch.preview");
    assert!(desk.shows(&frame, "invoices.exclusion.amount_required"));
    assert!(!desk.can("batch.review"));
    assert!(!desk.can("batch.payments.confirm"));
    let sent = desk.asked("preview_payment_batch");
    assert!(sent[0].contains("amounts: None"), "{sent:?}");
}

#[test]
fn every_received_amount_is_typed_and_a_refused_item_is_named() {
    let mut desk = Desk::new(Language::En);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-10")));
    desk.press("batch.tab.payments");
    add_invoice(&mut desk, 1);
    add_invoice(&mut desk, 2);
    for n in ["1", "2"] {
        desk.type_into("batch.field.received", n, "120");
        desk.type_into("batch.field.allocated", n, "120");
    }
    // The second item is absent from the preview: it would be refused.
    desk.backend.queue(
        "preview_payment_batch",
        Ok::<_, BackendError>(PaymentBatchPreview {
            items: vec![(
                1,
                BatchItemPlan::Excluded(ExclusionReason::CurrencyMismatch),
            )],
        }),
    );
    let frame = desk.press("batch.preview");
    assert!(
        desk.shows(&frame, "batch.eligibility.refused"),
        "{:?}",
        frame.texts
    );
    let sent = desk.asked("preview_payment_batch");
    assert!(sent[0].contains(r#"Gross("120")"#), "{sent:?}");
    assert!(sent[0].contains(r#"document_amount: "120""#), "{sent:?}");
}

#[test]
fn a_recorded_payment_is_allocated_as_it_is() {
    let mut desk = Desk::new(Language::En);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-10")));
    desk.press("batch.tab.payments");
    let mut payment = reference(RecordKind::Payment, 4, "PY-4");
    payment.number = None;
    let row = CashRow {
        id: payment,
        kind: CashKind::Payment,
        client: ClientId(id(1)),
        currency: "EUR".to_owned(),
        date: day("2026-04-01"),
        gross: Availability::Available(money("200.00")),
        fee: None,
        net: Availability::Available(money("200.00")),
        unallocated: money("200.00"),
        reversed: false,
        flags: Vec::new(),
        revision: 1,
    };
    desk.backend.queue(
        "list_payments",
        Ok::<_, BackendError>(Page {
            rows: vec![row],
            next: None,
            total: None,
        }),
    );
    desk.backend.queue(
        "list_invoices",
        Ok::<_, BackendError>(Page {
            rows: vec![invoice_row(1, ClientId(id(1)))],
            next: None,
            total: None,
        }),
    );
    desk.press("batch.add.payment");
    // No client is stored for the id, so it names itself.
    let client = id(1).to_string();
    desk.press_named(&format!("PY-4 · {client} · 200.00 EUR"));
    desk.press_named("2026-1 · Aster · 120.00 EUR");
    desk.type_into("batch.field.allocated", "1", "50");
    desk.backend.queue(
        "preview_payment_batch",
        Ok::<_, BackendError>(PaymentBatchPreview { items: Vec::new() }),
    );
    desk.press("batch.preview");
    let sent = desk.asked("preview_payment_batch");
    assert!(sent[0].contains("Existing"), "{sent:?}");
    assert!(sent[0].contains(r#"document_amount: "50""#), "{sent:?}");
}
