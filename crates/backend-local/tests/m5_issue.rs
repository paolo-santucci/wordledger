//! Issue through the composed backend: the real render worker, a stand-in
//! validator and a synthetic profile.

#[allow(dead_code)]
#[path = "support/fake_validator.rs"]
mod fake_validator;
#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{env, fs, path::Path};

use fake_validator::Fake;
use profile::{Profile, isolated};
use wl_application::{BusinessStore, documents::IssueJournalTx, files::ProfileSettings};
use wl_backend_api::{
    AccessMode, ArchiveChoice, BackendError, CancelToken, CivilDate, CivilDateTime, CrmBackend,
    DocumentBackend, DocumentQuery, DocumentSettingsAdmin, DocumentType, Execution,
    ExternalInterface, FinanceBackend, GenerateDocument, IdempotencyKey, InvoiceDetail, InvoiceId,
    IssueInvoice, ItemPricing, Key, Language, Locale, NewClient, NewInvoiceDraft, NewJob, Outcome,
    PageRequest, PartyKind, PdfFormat, PreviewRequest, PreviewSource, PricingMode, RateChoice,
    RecordId, RecordKind, RecordRef, Result, SkipReason, UserChosenPath, WorkBackend, WorkingCopy,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn use_validator(gui: &GuiBackend, directory: &Path) -> Fake {
    let fake = Fake::compile(directory, "passed");
    let path = UserChosenPath::new(fake.executable.clone());
    gui.validator_set(Some(path)).unwrap();
    fake
}

/// A draft invoice of one completed job, for a client of its own.
fn draft(gui: &GuiBackend, name: &str) -> InvoiceDetail {
    let client = NewClient {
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
        locale: Some(Locale::En),
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    let client = gui.create_client(&client, None).unwrap().id;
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
            rate: RateChoice::Manual("12.50".into()),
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
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

fn issue(
    gui: &impl FinanceBackend,
    draft: &InvoiceDetail,
    format: ArchiveChoice,
    key: Key<'_>,
    execution: Execution,
) -> Result<Outcome<InvoiceDetail>> {
    let mut request = IssueInvoice {
        document: Default::default(),
        issue_on: day("2026-01-10"),
        due_on: None,
        rate: None,
    };
    request.document.format = format;
    let cancel = CancelToken::default();
    gui.issue_invoice(draft.id, draft.revision, &request, key, execution, &cancel)
}

/// Plans, then confirms what the plan showed.
fn confirmed(gui: &impl FinanceBackend, draft: &InvoiceDetail) -> Result<InvoiceDetail> {
    let format = ArchiveChoice::PdfA2u;
    let Outcome::Planned(plan) = issue(gui, draft, format, None, Execution::DryRun)? else {
        panic!("no plan");
    };
    match issue(gui, draft, format, None, Execution::Confirm(plan.token))? {
        Outcome::Applied(value) => Ok(value),
        other => panic!("not applied: {other:?}"),
    }
}

fn documents(gui: &GuiBackend) -> usize {
    let page = gui.document_list(&DocumentQuery::default()).unwrap();
    page.rows.len()
}

fn unfinished(profile: &Profile) -> usize {
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.root))
        .read(|tx| tx.unfinished_journals())
        .unwrap()
        .len()
}

#[test]
fn fr_tpl_15_issue_end_to_end() {
    isolated("fr_tpl_15_issue_end_to_end", |profile| {
        let gui = &profile.gui;
        let work = tempfile::tempdir().unwrap();
        use_validator(gui, work.path());

        // No Business root: the invoice issues and the copy is skipped.
        let first = draft(gui, "First");
        let format = ArchiveChoice::PdfA2u;
        let Ok(Outcome::Planned(plan)) = issue(gui, &first, format, None, Execution::DryRun) else {
            panic!("no plan");
        };
        assert_eq!(documents(gui), 0, "a dry run stores nothing");
        let key = IdempotencyKey("issue-first".into());
        let run = || {
            let execution = Execution::Confirm(plan.token.clone());
            issue(gui, &first, format, Some(&key), execution)
        };
        let issued = match run() {
            Ok(Outcome::Applied(issued)) => issued,
            other => panic!("not issued: {other:?}"),
        };
        let original = issued.original.clone().expect("an original");
        assert_eq!(
            original.working_copy,
            WorkingCopy::Skipped(SkipReason::NoBusinessRoot)
        );
        assert_eq!(documents(gui), 1);
        assert_eq!(unfinished(profile), 0);
        let id = original.rendition.id;
        assert!(gui.document_get(id).is_ok());
        gui.document_verify(id).unwrap();
        let pdf = gui.document_export_pdf(id).unwrap();
        assert!(pdf.bytes.starts_with(b"%PDF"));
        assert!(!gui.document_export_bundle(id).unwrap().bytes.is_empty());

        // The same key again is the same invoice, not a second number.
        let Ok(Outcome::Applied(replayed)) = run() else {
            panic!("not replayed");
        };
        assert_eq!(replayed.number, issued.number);
        assert_eq!(documents(gui), 1);

        // With a Business root the copy is in the client's folder.
        let root = tempfile::tempdir().unwrap();
        SqliteProfileCatalog::new(&profile.root)
            .set_business_root(root.path())
            .unwrap();
        let second = confirmed(gui, &draft(gui, "Second")).unwrap();
        assert_ne!(second.number, issued.number);
        let copy = second.original.expect("an original").working_copy;
        assert!(matches!(copy, WorkingCopy::Published(_)), "{copy:?}");
        assert!(contains_pdf(root.path()));

        // Sheets: the general price list, and the statement of a client.
        let general = GenerateDocument {
            record: RecordRef {
                kind: RecordKind::Issuer,
                id: RecordId::from_bytes([0; 16]),
                code: None,
                number: None,
            },
            doc_type: DocumentType::PriceList,
            period: None,
            template: None,
            language: Language::En,
            format: PdfFormat::Pdf,
        };
        let key = IdempotencyKey("price-list".into());
        gui.document_generate(&general, &key, &CancelToken::default())
            .unwrap();
        let client = issued.client;
        let statement = PreviewRequest {
            source: PreviewSource::Record(RecordRef {
                kind: RecordKind::Client,
                id: client.0,
                code: None,
                number: None,
            }),
            doc_type: Some(DocumentType::AccountStatement),
            period: Some((day("2026-01-01"), day("2026-01-31"))),
            template: None,
            params: Default::default(),
            language: Language::En,
            first_page: 1,
            last_page: 1,
            pixels_per_pt: "1".into(),
        };
        gui.document_preview(&statement, &CancelToken::default())
            .unwrap();
    });
}

/// The copy is made by an owner-level step inside the caller's admission; the
/// two must not wait for each other.
#[test]
fn nfr_m5_07_a_cli_issue_publishes_the_copy() {
    isolated("nfr_m5_07_a_cli_issue_publishes_the_copy", |profile| {
        let gui = &profile.gui;
        let work = tempfile::tempdir().unwrap();
        use_validator(gui, work.path());
        let root = tempfile::tempdir().unwrap();
        SqliteProfileCatalog::new(&profile.root)
            .set_business_root(root.path())
            .unwrap();
        let draft = draft(gui, "Synthetic");
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);

        let cli = LocalBackend::cli().unwrap();
        let issued = confirmed(&cli, &draft).unwrap();

        let copy = issued.original.expect("an original").working_copy;
        assert!(matches!(copy, WorkingCopy::Published(_)), "{copy:?}");
        assert!(contains_pdf(root.path()));
        assert_eq!(unfinished(profile), 0);
    });
}

fn contains_pdf(directory: &Path) -> bool {
    fs::read_dir(directory).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            contains_pdf(&path)
        } else {
            path.extension().is_some_and(|extension| extension == "pdf")
        }
    })
}

#[test]
fn fr_tpl_11_nothing_is_numbered_unless_passed() {
    isolated("fr_tpl_11_nothing_is_numbered_unless_passed", |profile| {
        let gui = &profile.gui;
        let work = tempfile::tempdir().unwrap();
        let draft = draft(gui, "Synthetic");

        let refused = confirmed(gui, &draft).unwrap_err();
        assert!(
            matches!(refused, BackendError::ValidationUnavailable(_)),
            "{refused:?}"
        );
        let fake = use_validator(gui, work.path());
        fake.set("non_compliant");
        let refused = confirmed(gui, &draft).unwrap_err();
        assert!(matches!(refused, BackendError::PdfValidationFailed));
        assert_eq!(documents(gui), 0);
        let invoice = gui.invoice(InvoiceId(draft.id.0)).unwrap();
        assert_eq!(invoice.number, None);

        // An ordinary PDF needs no validator, and is chosen explicitly.
        let format = ArchiveChoice::OrdinaryConfirmed;
        let Ok(Outcome::Planned(plan)) = issue(gui, &draft, format, None, Execution::DryRun) else {
            panic!("no plan");
        };
        let execution = Execution::Confirm(plan.token);
        let Ok(Outcome::Applied(issued)) = issue(gui, &draft, format, None, execution) else {
            panic!("not issued");
        };
        assert!(issued.original.is_some());
    });
}

#[test]
fn fr_tpl_01_missing_or_crashing_worker() {
    isolated("fr_tpl_01_missing_or_crashing_worker", |profile| {
        let gui = &profile.gui;
        let work = tempfile::tempdir().unwrap();
        let draft = draft(gui, "Synthetic");
        let crashing = Fake::compile(work.path(), "crash").executable;
        let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
        for worker in [work.path().join("missing"), crashing] {
            let broken = GuiBackend::open_profile(&name)
                .unwrap()
                .with_render_worker(worker);
            let format = ArchiveChoice::OrdinaryConfirmed;
            let execution = match issue(&broken, &draft, format, None, Execution::DryRun) {
                Ok(Outcome::Planned(plan)) => Execution::Confirm(plan.token),
                other => panic!("no plan: {other:?}"),
            };
            let refused = issue(&broken, &draft, format, None, execution).unwrap_err();
            assert_eq!(refused, BackendError::RenderFailed);
            let invoice = gui.invoice(InvoiceId(draft.id.0)).unwrap();
            assert_eq!(invoice.revision, draft.revision);
            assert_eq!(invoice.number, None);
            assert_eq!(documents(gui), 0);
        }
        let page = gui.list_invoices(&Default::default(), &PageRequest::default());
        assert_eq!(page.unwrap().rows.len(), 1);
    });
}
