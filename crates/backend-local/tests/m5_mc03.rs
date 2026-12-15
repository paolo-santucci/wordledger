//! MC-03: a regeneration is a distinct rendition and never replaces the
//! original, whether it succeeds or fails (FR-30). The stand-in validator is
//! not veraPDF.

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

use std::fs;

use evidence::{Desk, issued, request};
use fake_validator::Fake;
use m5::isolated;
use wl_backend_api::{
    ArchiveChoice, BackendError, CancelToken, DocumentBackend, DocumentQuery, IdempotencyKey,
    IntegrityState, Language, Regenerate, RenditionId, RenditionRole, RenditionView, Result,
};

/// All that is stored of an original: its row, its bytes and its working copy.
#[derive(Debug, PartialEq, Eq)]
struct Original {
    view: RenditionView,
    row: Vec<String>,
    pdf: Vec<u8>,
    bundle: Vec<u8>,
    copy: Vec<u8>,
}

fn original(desk: &Desk, id: RenditionId) -> Original {
    let view = desk.gui.document_get(id).unwrap();
    let row = desk.query("SELECT * FROM doc_rendition WHERE role = 'original'");
    let pdf = fs::read(desk.blob(&view.pdf_sha256)).unwrap();
    let bundle = desk
        .query("SELECT bundle_sha256 FROM doc_rendition WHERE role = 'original'")
        .remove(0);
    let copies = desk.working_copies();
    assert_eq!(copies.len(), 1, "{copies:?}");
    Original {
        view,
        row,
        pdf,
        bundle: fs::read(desk.blob(&bundle)).unwrap(),
        copy: fs::read(&copies[0]).unwrap(),
    }
}

fn issue_one(desk: &Desk) -> RenditionId {
    let draft = desk.draft("Synthetic", "EUR", &["12.50"], Vec::new());
    let shown = request(ArchiveChoice::PdfA2u, Language::It, None);
    let invoice = issued(&desk.gui, &draft, &shown);
    invoice.original.expect("an original").rendition.id
}

fn regenerate(desk: &Desk, id: RenditionId, key: &str) -> Result<RenditionView> {
    let request = Regenerate {
        template: None,
        language: Some(Language::En),
        format: None,
    };
    let key = IdempotencyKey(key.into());
    let cancel = CancelToken::default();
    desk.gui.document_regenerate(id, &request, &key, &cancel)
}

fn renditions(desk: &Desk) -> Vec<(RenditionId, RenditionRole)> {
    let page = desk.gui.document_list(&DocumentQuery::default()).unwrap();
    page.rows.iter().map(|row| (row.id, row.role)).collect()
}

/// Two regenerations, the second of which fails as `failing` arranges.
fn original_survives(desk: &Desk, gate: &Fake, mode: &str, refused: fn(&BackendError) -> bool) {
    let id = issue_one(desk);
    let before = original(desk, id);
    assert_eq!(before.copy, before.pdf);

    let first = regenerate(desk, id, "synthetic-first").unwrap();
    assert_eq!(original(desk, id), before, "after a regeneration");
    gate.set(mode);
    let failure = regenerate(desk, id, "synthetic-second").unwrap_err();
    assert!(refused(&failure), "{failure:?}");

    assert_eq!(original(desk, id), before, "after a failed regeneration");
    assert_ne!(first.id, id);
    assert_eq!(first.role, RenditionRole::Regeneration);
    let listed = renditions(desk);
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed.contains(&(id, RenditionRole::Original)));
    assert!(listed.contains(&(first.id, RenditionRole::Regeneration)));
    let report = desk.gui.document_verify(id).unwrap();
    assert_eq!(report.state, IntegrityState::Intact);
}

#[test]
fn fr_tpl_12_a_refused_regeneration_leaves_the_original() {
    isolated(
        "fr_tpl_12_a_refused_regeneration_leaves_the_original",
        |work| {
            let desk = Desk::open(work);
            let gate = desk.fake_validator();
            original_survives(&desk, &gate, "non_compliant", |failure| {
                matches!(failure, BackendError::PdfValidationFailed)
            });
        },
    );
}

#[test]
fn fr_tpl_12_a_regeneration_without_a_worker_leaves_the_original() {
    isolated(
        "fr_tpl_12_a_regeneration_without_a_worker_leaves_the_original",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let id = issue_one(&desk);
            let before = original(&desk, id);
            regenerate(&desk, id, "synthetic-first").unwrap();
            let broken = wl_backend_local::GuiBackend::open_profile(&evidence::profile())
                .unwrap()
                .with_render_worker(work.join("missing"));
            let request = Regenerate {
                template: None,
                language: None,
                format: None,
            };
            let key = IdempotencyKey("synthetic-second".into());

            let failure = broken.document_regenerate(id, &request, &key, &CancelToken::default());

            assert_eq!(failure.map(drop), Err(BackendError::RenderFailed));
            assert_eq!(original(&desk, id), before);
            assert_eq!(renditions(&desk).len(), 2);
        },
    );
}
