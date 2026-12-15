//! MC-01: an issued invoice renders from its frozen facts in Italian and English
//! with identical amounts, is validated, and reproduces from its bundle
//! (FR-27, FR-29, FR-35, FR-37). The stand-in validator is not veraPDF: only the
//! ignored test, run with `WL_VERAPDF`, is validation evidence.

#[allow(dead_code)]
#[path = "support/evidence.rs"]
mod evidence;
#[allow(dead_code)]
#[path = "support/fake_validator.rs"]
mod fake_validator;
#[path = "support/issuing.rs"]
mod issuing;
#[path = "support/m5.rs"]
mod m5;

use std::{env, fs, path::Path, process::Command};

use evidence::{Desk, issue, issued, pdf_fonts, pdf_text, planned, poppler, request, tool, unzip};
use m5::isolated;
use serde_json::Value;
use wl_backend_api::{
    ArchiveChoice, CancelToken, ComponentInput, ComponentKind, ComponentValue, DocumentBackend,
    DocumentSettingsAdmin, Execution, FinanceBackend, FinanceSettingsAdmin, IdempotencyKey,
    InvoiceDetail, Language, Outcome, PdfFormat, Regenerate, RenditionId, RenditionRole,
    ValidationView,
};

/// The invoice of the oracle, computed by hand: 1234.50 USD less 10 % is
/// 1111.05, 22 % tax on it is 244.43, the total 1355.48 USD, at 0.9 1219.93 EUR.
/// The discount is carried and printed with its sign.
const AMOUNTS: [&str; 6] = [
    "-123.45", "1111.05", "1219.93", "1234.50", "1355.48", "244.43",
];

fn component(kind: ComponentKind, label: &str, percent: &str) -> ComponentInput {
    ComponentInput {
        kind,
        label: label.into(),
        value: ComponentValue::Percent(percent.into()),
        taxable: true,
    }
}

fn foreign_draft(desk: &Desk) -> InvoiceDetail {
    let revision = desk.gui.base_currency().unwrap().revision;
    desk.gui.set_base_currency("EUR", revision).unwrap();
    let components = vec![
        component(ComponentKind::Discount, "Discount", "10"),
        component(ComponentKind::Tax, "VAT", "22"),
    ];
    desk.draft("Synthetic Client", "USD", &["1234.50"], components)
}

/// An issued Italian PDF/A invoice and its original rendition.
fn italian_original(desk: &Desk) -> (InvoiceDetail, RenditionId) {
    let shown = request(ArchiveChoice::PdfA2u, Language::It, Some("0.9"));
    let invoice = issued(&desk.gui, &foreign_draft(desk), &shown);
    let original = invoice.original.as_ref().expect("an original");
    let id = original.rendition.id;
    (invoice, id)
}

fn english_rendition(desk: &Desk, original: RenditionId) -> RenditionId {
    let english = Regenerate {
        template: None,
        language: Some(Language::En),
        format: None,
    };
    let key = IdempotencyKey("synthetic-english".into());
    let cancel = CancelToken::default();
    let view = desk
        .gui
        .document_regenerate(original, &english, &key, &cancel)
        .unwrap();
    assert_eq!(view.role, RenditionRole::Regeneration);
    view.id
}

/// The bundle of `id`, unpacked under `name`.
fn bundle(desk: &Desk, id: RenditionId, name: &str) -> std::path::PathBuf {
    let exported = desk.gui.document_export_bundle(id).unwrap();
    assert!(exported.complete, "{:?}", exported.omitted);
    let directory = desk.work.join(name);
    unzip(&exported.bytes, &directory);
    directory
}

/// Every amount with two decimals that a page prints, as canonical text.
fn printed_amounts(text: &str, language: Language) -> Vec<String> {
    let (thousands, decimal) = match language {
        Language::It => ('.', ','),
        Language::En => (',', '.'),
    };
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut found: Vec<String> = words
        .iter()
        .enumerate()
        .filter_map(|(at, word)| {
            let number = word.trim_matches(|c: char| !c.is_ascii_digit() && c != '-');
            let (whole, cents) = number.rsplit_once(decimal)?;
            let whole = whole.replace(thousands, "");
            let unsigned = whole.trim_start_matches('-');
            if !(digits(unsigned) && digits(cents) && cents.len() == 2) {
                return None;
            }
            // English writes the sign before the currency: `-USD 123.45`.
            let before = at.checked_sub(1).map_or("", |before| words[before]);
            let negative = whole.starts_with('-') || before.starts_with('-');
            let sign = if negative { "-" } else { "" };
            Some(format!("{sign}{unsigned}.{cents}"))
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Every `amount` and `currency` of a snapshot, in document order.
fn money(value: &Value, found: &mut Vec<(String, String)>) {
    match value {
        Value::Object(members) => {
            if let (Some(Value::String(amount)), Some(Value::String(currency))) =
                (members.get("amount"), members.get("currency"))
            {
                found.push((amount.clone(), currency.clone()));
            }
            members.values().for_each(|member| money(member, found));
        }
        Value::Array(items) => items.iter().for_each(|item| money(item, found)),
        _ => {}
    }
}

fn data_json(bundle: &Path) -> Value {
    serde_json::from_slice(&fs::read(bundle.join("data.json")).unwrap()).unwrap()
}

#[test]
fn fr_tpl_11_the_dry_run_names_the_document_and_the_confirm_stores_it() {
    isolated(
        "fr_tpl_11_the_dry_run_names_the_document_and_the_confirm_stores_it",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let draft = foreign_draft(&desk);
            let shown = request(ArchiveChoice::PdfA2u, Language::It, Some("0.9"));

            let token = planned(&desk.gui, &draft, &shown);
            assert_eq!(desk.documents(), 0, "a dry run stored something");
            let confirm = Execution::Confirm(token);
            let Ok(Outcome::Applied(invoice)) = issue(&desk.gui, &draft, &shown, None, confirm)
            else {
                panic!("not issued");
            };

            let id = invoice.original.expect("an original").rendition.id;
            let view = desk.gui.document_get(id).unwrap();
            assert_eq!(view.role, RenditionRole::Original);
            assert_eq!(view.language, Language::It);
            assert_eq!(view.format, PdfFormat::PdfA2u);
            assert!(matches!(view.validation, ValidationView::Passed(_)));
        },
    );
}

#[test]
fn fr_i18n_04_both_languages_print_identical_canonical_amounts() {
    isolated(
        "fr_i18n_04_both_languages_print_identical_canonical_amounts",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let (_, italian) = italian_original(&desk);
            let english = english_rendition(&desk, italian);

            let snapshots = [(italian, "it"), (english, "en")].map(|(id, name)| {
                let mut found = Vec::new();
                money(&data_json(&bundle(&desk, id, name)), &mut found);
                found
            });
            assert_eq!(snapshots[0], snapshots[1]);
            for amount in AMOUNTS {
                assert!(
                    snapshots[0].iter().any(|(found, _)| found == amount),
                    "{amount} is not in {:?}",
                    snapshots[0]
                );
            }
            if !poppler() {
                return;
            }
            let printed =
                [(italian, Language::It), (english, Language::En)].map(|(id, language)| {
                    let pdf = desk.gui.document_export_pdf(id).unwrap().bytes;
                    printed_amounts(&pdf_text(&pdf), language)
                });
            assert_eq!(printed[0], AMOUNTS.to_vec());
            assert_eq!(printed[1], AMOUNTS.to_vec());
        },
    );
}

#[test]
fn fr_tpl_08_both_renditions_embed_every_font() {
    isolated("fr_tpl_08_both_renditions_embed_every_font", |work| {
        let desk = Desk::open(work);
        desk.fake_validator();
        let (_, italian) = italian_original(&desk);
        let english = english_rendition(&desk, italian);
        if !poppler() {
            return;
        }

        for id in [italian, english] {
            let fonts = pdf_fonts(&desk.gui.document_export_pdf(id).unwrap().bytes);
            assert!(!fonts.is_empty());
            for font in fonts {
                // name, type, encoding, emb, sub, uni, object id
                let columns: Vec<&str> = font.split_whitespace().collect();
                let embedded = columns[columns.len() - 5];
                assert_eq!(embedded, "yes", "not embedded: {font}");
                // A subset of a font the compiler ships, never a host font.
                let name = columns[0].split_once('+').map_or("", |(_, name)| name);
                let shipped = ["Libertinus", "NewCM", "DejaVu"];
                assert!(shipped.iter().any(|one| name.starts_with(one)), "{font}");
            }
        }
    });
}

#[test]
fn fr_tpl_17_the_bundle_checksums_cover_the_stored_snapshot_and_original() {
    isolated(
        "fr_tpl_17_the_bundle_checksums_cover_the_stored_snapshot_and_original",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let (_, original) = italian_original(&desk);

            let directory = bundle(&desk, original, "bundle");

            let status = Command::new("sha256sum")
                .args(["--quiet", "--strict", "-c", "SHA256SUMS"])
                .current_dir(&directory)
                .status()
                .unwrap();
            assert!(status.success(), "a checksum does not verify");
            let sums = fs::read_to_string(directory.join("SHA256SUMS")).unwrap();
            for name in [
                "data.json",
                "main.typ",
                "strings.json",
                "template.json",
                "params.json",
                "original.pdf",
                "manifest.json",
                "README.txt",
            ] {
                assert!(directory.join(name).is_file(), "{name} is missing");
                let listed = sums
                    .lines()
                    .any(|line| line.ends_with(&format!("  {name}")));
                assert!(listed, "{name} has no checksum");
            }
            let snapshot = desk
                .query("SELECT snapshot_sha256 FROM doc_rendition")
                .remove(0);
            assert_eq!(
                fs::read(directory.join("data.json")).unwrap(),
                fs::read(desk.blob(&snapshot)).unwrap()
            );
            assert_eq!(
                fs::read(directory.join("original.pdf")).unwrap(),
                desk.gui.document_export_pdf(original).unwrap().bytes
            );
        },
    );
}

/// The decision on fonts (AD-09, FR-35): a document uses the compiler's own
/// fonts, so the bundle carries none and names that set instead.
#[test]
fn fr_tpl_17_the_bundle_has_no_fonts_and_names_the_compiler_font_set() {
    isolated(
        "fr_tpl_17_the_bundle_has_no_fonts_and_names_the_compiler_font_set",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let (_, original) = italian_original(&desk);

            let directory = bundle(&desk, original, "bundle");

            assert!(!directory.join("fonts").exists(), "a fonts/ directory");
            let sums = fs::read_to_string(directory.join("SHA256SUMS")).unwrap();
            let font_files = |text: &str| {
                text.lines()
                    .filter(|line| {
                        let name = line.rsplit("  ").next().unwrap_or("").to_lowercase();
                        name.starts_with("fonts/")
                            || [".ttf", ".otf", ".ttc", ".woff", ".woff2"]
                                .iter()
                                .any(|extension| name.ends_with(extension))
                    })
                    .count()
            };
            assert_eq!(font_files(&sums), 0, "the bundle lists a font:\n{sums}");
            let readme = fs::read_to_string(directory.join("README.txt")).unwrap();
            assert!(readme.contains("--ignore-system-fonts"), "{readme}");
            assert!(!readme.contains("--font-path"), "{readme}");
            let manifest: Value =
                serde_json::from_slice(&fs::read(directory.join("manifest.json")).unwrap())
                    .unwrap();
            let stored = desk
                .query("SELECT compiler, fonts_sha256 FROM doc_rendition")
                .remove(0);
            assert_eq!(manifest["font_set"]["compiler"], "typst 0.14.2");
            assert!(stored.contains("typst 0.14.2"), "{stored}");
            let hash = manifest["font_set"]["sha256"].as_str().unwrap();
            assert_eq!(hash.len(), 64);
            assert!(stored.contains(hash), "{stored} does not hold {hash}");
        },
    );
}

#[test]
fn fr_tpl_17_an_independent_typst_cli_reproduces_the_original() {
    isolated(
        "fr_tpl_17_an_independent_typst_cli_reproduces_the_original",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let (_, original) = italian_original(&desk);
            let directory = bundle(&desk, original, "bundle");
            let readme = fs::read_to_string(directory.join("README.txt")).unwrap();
            let command = readme
                .lines()
                .find(|line| line.starts_with("typst compile "))
                .expect("a compile command");
            if !(tool("typst", "--version", "WL_ALLOW_MISSING_TYPST") && poppler()) {
                return;
            }

            let status = Command::new("typst")
                .args(command.split_whitespace().skip(1))
                .current_dir(&directory)
                .env_clear()
                .envs(env::var_os("PATH").map(|path| ("PATH", path)))
                .status()
                .unwrap();

            assert!(status.success(), "{command}");
            let rebuilt = fs::read(directory.join("out.pdf")).unwrap();
            let stored = desk.gui.document_export_pdf(original).unwrap().bytes;
            assert_eq!(pdf_text(&rebuilt), pdf_text(&stored));
        },
    );
}

/// Validation evidence: `WL_VERAPDF=/path/to/verapdf` and `-- --ignored`.
#[test]
#[ignore = "needs WL_VERAPDF"]
fn fr_tpl_11_verapdf_passes_the_invoice_and_credit_note_originals() {
    isolated(
        "fr_tpl_11_verapdf_passes_the_invoice_and_credit_note_originals",
        |work| {
            let executable = env::var_os("WL_VERAPDF").expect("WL_VERAPDF");
            let desk = Desk::open(work);
            let status = desk
                .gui
                .validator_set(Some(m5::chosen(Path::new(&executable))))
                .unwrap();
            let (invoice, original) = italian_original(&desk);

            let credit = credit_of(&desk, &invoice);

            for id in [original, credit] {
                let view = desk.gui.document_get(id).unwrap();
                assert!(matches!(view.validation, ValidationView::Passed(_)));
                eprintln!("validator {status:?}: {:?}", view.validation);
            }
        },
    );
}

/// The original of a credit note for all of `invoice`.
fn credit_of(desk: &Desk, invoice: &InvoiceDetail) -> RenditionId {
    use wl_backend_api::{CreditScope, IssueCreditNote, NewCreditNoteDraft};
    let draft = NewCreditNoteDraft {
        invoice: invoice.id,
        scope: CreditScope::Remainder,
        notes: None,
    };
    let draft = desk.gui.create_credit_note_draft(&draft, None).unwrap();
    let id = wl_backend_api::CreditNoteId(draft.row.id.id);
    let mut request = IssueCreditNote {
        issue_on: evidence::day(evidence::ISSUE_ON),
        document: Default::default(),
    };
    request.document.language = Some(Language::It);
    let cancel = CancelToken::default();
    let run = |execution| {
        desk.gui
            .issue_credit_note(id, draft.row.revision, &request, None, execution, &cancel)
            .unwrap()
    };
    let Outcome::Planned(plan) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    let Outcome::Applied(credit) = run(Execution::Confirm(plan.token)) else {
        panic!("not issued");
    };
    credit.original.expect("an original").rendition.id
}
