//! FR-55, NFR-M6-08: the same invoice and the same client statement, rendered
//! in Italian and in English, carry identical authoritative amounts, taxes,
//! discounts and exchange values. Only the labels and the number formatting
//! differ.
//!
//! The structured data of a rendition is the `data.json` of its source
//! bundle, which is what the template reads; no PDF text is parsed. Expected
//! values are written by hand from the inputs.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::fs;

use profile::{Profile, isolated};
use serde_json::Value;
use wl_application::{BusinessStore, ProfileCatalog, documents::RenditionTx};
use wl_backend_api::{
    ArchiveChoice, CancelToken, CivilDate, CivilDateTime, ClientId, ComponentInput, ComponentKind,
    ComponentValue, CrmBackend, DocumentBackend, DocumentSettingsAdmin, DocumentType, Execution,
    FinanceBackend, GenerateDocument, IdempotencyKey, InvoiceDetail, IssueDocumentOptions,
    IssueInvoice, ItemPricing, Language, Locale, NewClient, NewInvoiceDraft, NewJob, Outcome,
    PartyKind, PdfFormat, PricingMode, RateChoice, RateInput, RecordKind, RecordRef, Regenerate,
    RenditionId, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};

const ISSUE_ON: &str = "2026-01-10";

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn italian_client(gui: &GuiBackend, name: &str) -> ClientId {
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
        locale: Some(Locale::It),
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

/// A completed flat job of `amount` in `currency`.
fn completed_job(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    amount: &str,
) -> wl_backend_api::JobId {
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

/// Gross work of 1050.00, a fixed discount of 50.00 and a 22 % VAT.
fn draft(gui: &GuiBackend, client: ClientId, currency: &str) -> InvoiceDetail {
    let components = vec![
        ComponentInput {
            kind: ComponentKind::Discount,
            label: "Synthetic discount".into(),
            value: ComponentValue::Fixed("50.00".into()),
            taxable: false,
        },
        ComponentInput {
            kind: ComponentKind::Tax,
            label: "VAT".into(),
            value: ComponentValue::Percent("22".into()),
            taxable: false,
        },
    ];
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs: vec![completed_job(gui, client, currency, "1050.00")],
        components,
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

/// Issued in the language of the client, which is Italian.
fn issue(gui: &GuiBackend, draft: &InvoiceDetail, rate: Option<&str>) -> InvoiceDetail {
    let request = IssueInvoice {
        document: IssueDocumentOptions {
            template: None,
            language: None,
            format: ArchiveChoice::OrdinaryConfirmed,
        },
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: rate.map(|rate| RateInput {
            rate: rate.into(),
            rate_on: day(ISSUE_ON),
            catalogue_rate: None,
        }),
    };
    let cancel = CancelToken::default();
    let run =
        |execution| gui.issue_invoice(draft.id, draft.revision, &request, None, execution, &cancel);
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(issued)) => issued,
        other => panic!("not issued: {other:?}"),
    }
}

/// The render snapshot of a rendition, which the source bundle holds as its
/// `data.json`: read from the content store by the hash the rendition names.
fn data_of(profile: &Profile, id: RenditionId) -> Value {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.root));
    let row = store
        .read(|tx| tx.rendition(id))
        .unwrap()
        .expect("a stored rendition");
    let active = SqliteProfileCatalog::new(&profile.root)
        .active()
        .unwrap()
        .expect("an active dataset");
    let mut pending = vec![active.location.directory().join("files")];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| *name == *row.snapshot_sha256)
            {
                return serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            }
        }
    }
    panic!(
        "the snapshot {} is not in the content store",
        row.snapshot_sha256
    );
}

/// The same facts under the other language: the same invoice, regenerated.
fn in_both_languages(profile: &Profile, issued: &InvoiceDetail, key: &str) -> (Value, Value) {
    let original = issued.original.as_ref().expect("an original").rendition.id;
    let gui = &profile.gui;
    assert_eq!(gui.document_get(original).unwrap().language, Language::It);
    let english = gui
        .document_regenerate(
            original,
            &Regenerate {
                template: None,
                language: Some(Language::En),
                format: None,
            },
            &IdempotencyKey(key.into()),
            &CancelToken::default(),
        )
        .unwrap();
    assert_eq!(english.language, Language::En);
    (data_of(profile, original), data_of(profile, english.id))
}

/// Removes every `display` member and the language code: what is left
/// is what is authoritative.
fn authoritative(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("display");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut value);
    value["document"]["language"].take();
    value
}

fn text<'a>(value: &'a Value, path: &str) -> &'a str {
    path.split('.')
        .fold(value, |at, key| match key.parse::<usize>() {
            Ok(index) => &at[index],
            Err(_) => &at[key],
        })
        .as_str()
        .unwrap_or_else(|| panic!("no text at {path}"))
}

/// Minor units of a canonical decimal with two places, such as `-12.50`.
fn minor_units(amount: &str) -> i64 {
    let (whole, fraction) = amount.split_once('.').expect("two decimal places");
    assert_eq!(fraction.len(), 2, "{amount}");
    let negative = whole.starts_with('-');
    let whole: i64 = whole.trim_start_matches('-').parse().unwrap();
    let minor = whole * 100 + fraction.parse::<i64>().unwrap();
    if negative { -minor } else { minor }
}

fn component<'a>(data: &'a Value, kind: &str) -> &'a Value {
    data["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|component| component["kind"] == kind)
        .unwrap_or_else(|| panic!("no {kind} component"))
}

fn eur_invoice(profile: &Profile) -> (Value, Value) {
    let gui = &profile.gui;
    let client = italian_client(gui, "Equivalence client");
    let issued = issue(gui, &draft(gui, client, "EUR"), None);
    in_both_languages(profile, &issued, "fr-i18n-04-invoice")
}

#[test]
fn fr_i18n_04_invoice_equivalence() {
    isolated("fr_i18n_04_invoice_equivalence", |profile| {
        let (italian, english) = eur_invoice(profile);

        assert_eq!(
            authoritative(italian.clone()),
            authoritative(english.clone())
        );
        for data in [&italian, &english] {
            assert_eq!(text(data, "totals.net.amount"), "1000.00");
            assert_eq!(text(data, "totals.tax_total.amount"), "220.00");
            assert_eq!(text(data, "totals.total.amount"), "1220.00");
            assert_eq!(text(component(data, "discount"), "amount.amount"), "-50.00");
            assert_eq!(text(component(data, "tax"), "amount.amount"), "220.00");
        }
    });
}

#[test]
fn fr_i18n_04_invoice_formatting_differs_only_in_display() {
    isolated(
        "fr_i18n_04_invoice_formatting_differs_only_in_display",
        |profile| {
            let (italian, english) = eur_invoice(profile);

            assert_eq!(text(&italian, "document.language"), "it");
            assert_eq!(text(&english, "document.language"), "en");
            assert_eq!(text(&italian, "totals.net.display"), "1.000,00 €");
            assert_eq!(text(&english, "totals.net.display"), "€1,000.00");
            assert_eq!(text(&italian, "totals.total.display"), "1.220,00 €");
            assert_eq!(text(&english, "totals.total.display"), "€1,220.00");
            assert_eq!(
                text(component(&italian, "tax"), "amount.display"),
                "220,00 €"
            );
            assert_eq!(
                text(component(&english, "tax"), "amount.display"),
                "€220.00"
            );
            assert_eq!(
                text(component(&italian, "discount"), "amount.display"),
                "-50,00 €"
            );
            assert_eq!(
                text(component(&english, "discount"), "amount.display"),
                "-€50.00"
            );
        },
    );
}

#[test]
fn fr_i18n_04_foreign_currency_invoice_keeps_the_exchange_value() {
    isolated(
        "fr_i18n_04_foreign_currency_invoice_keeps_the_exchange_value",
        |profile| {
            let gui = &profile.gui;
            let client = italian_client(gui, "Equivalence client");
            let issued = issue(gui, &draft(gui, client, "USD"), Some("1.0850"));
            let (italian, english) = in_both_languages(profile, &issued, "fr-i18n-04-fx");

            assert_eq!(
                authoritative(italian.clone()),
                authoritative(english.clone())
            );
            for data in [&italian, &english] {
                assert_eq!(text(data, "totals.total.amount"), "1220.00");
                assert_eq!(text(data, "totals.total.currency"), "USD");
                // The canonical decimal drops the trailing zero of the entered 1.0850.
                assert_eq!(text(data, "fx.rate"), "1.085");
                assert_eq!(text(data, "fx.base_currency"), "EUR");
                assert_eq!(text(data, "totals.base_total.amount"), "1323.70");
            }
            assert_eq!(text(&italian, "totals.base_total.display"), "1.323,70 €");
            assert_eq!(text(&english, "totals.base_total.display"), "€1,323.70");
        },
    );
}

#[test]
fn fr_i18n_04_statement() {
    isolated("fr_i18n_04_statement", |profile| {
        let gui = &profile.gui;
        let client = italian_client(gui, "Statement client");
        issue(gui, &draft(gui, client, "EUR"), None);
        let generate = |language, key: &str| {
            let request = GenerateDocument {
                record: RecordRef {
                    kind: RecordKind::Client,
                    id: client.0,
                    code: None,
                    number: None,
                },
                doc_type: DocumentType::AccountStatement,
                period: Some((day("2026-01-01"), day("2026-01-31"))),
                template: None,
                language,
                format: PdfFormat::Pdf,
            };
            let key = IdempotencyKey(key.into());
            let view = gui
                .document_generate(&request, &key, &CancelToken::default())
                .unwrap();
            data_of(profile, view.id)
        };

        let italian = generate(Language::It, "fr-i18n-04-statement-it");
        let english = generate(Language::En, "fr-i18n-04-statement-en");

        assert_eq!(
            authoritative(italian.clone()),
            authoritative(english.clone())
        );
        for data in [&italian, &english] {
            assert_eq!(minor_units(text(data, "balances.0.opening.amount")), 0);
            assert_eq!(
                minor_units(text(data, "balances.0.closing.amount")),
                122_000
            );
            assert_eq!(text(data, "entries.0.kind"), "invoice");
            assert_eq!(minor_units(text(data, "entries.0.amount.amount")), 122_000);
        }
        assert_eq!(text(&italian, "balances.0.closing.display"), "1.220,00 €");
        assert_eq!(text(&english, "balances.0.closing.display"), "€1,220.00");
    });
}
