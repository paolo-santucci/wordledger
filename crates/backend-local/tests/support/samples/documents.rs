//! Documents, the issuer and the validator.

use super::*;

fn preview_of(first_page: u32, last_page: u32) -> PreviewRequest {
    PreviewRequest {
        source: PreviewSource::Sample(DocumentType::Invoice),
        doc_type: None,
        period: None,
        template: None,
        params: None,
        language: Language::En,
        first_page,
        last_page,
        pixels_per_pt: "1".into(),
    }
}

fn generation(record: RecordRef, doc_type: DocumentType) -> GenerateDocument {
    GenerateDocument {
        record,
        doc_type,
        period: None,
        template: None,
        language: Language::En,
        format: PdfFormat::Pdf,
    }
}

/// A regeneration under `key`. A key used before replays what it made.
fn regenerate(b: &dyn External, id: RenditionId, key: &str) -> Result<()> {
    let key = IdempotencyKey(key.into());
    let cancel = CancelToken::default();
    b.document_regenerate(id, &Regenerate::default(), &key, &cancel)
        .map(drop)
}

pub(super) fn documents(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::DocumentList => paged(|b, p| {
            let query = DocumentQuery {
                page: p.clone(),
                ..DocumentQuery::default()
            };
            b.document_list(&query).map(drop)
        }),
        Op::DocumentGet => found(world.rendition(), |b, id| b.document_get(id).map(drop)),
        Op::DocumentVerify => found(world.rendition(), |b, id| b.document_verify(id).map(drop)),
        Op::DocumentExportPdf => found(world.rendition(), |b, id| {
            b.document_export_pdf(id).map(drop)
        }),
        Op::DocumentExportBundle => found(world.rendition(), |b, id| {
            b.document_export_bundle(id).map(drop)
        }),
        Op::DocumentPreview => {
            // Issuing the first invoice is what installs the sample data of the
            // built-in templates; a preview of a sample needs it.
            world.rendition();
            both(
                external(|b| {
                    let cancel = CancelToken::default();
                    b.document_preview(&preview_of(1, 1), &cancel).map(drop)
                }),
                external(|b| {
                    let cancel = CancelToken::default();
                    b.document_preview(&preview_of(0, 1), &cancel).map(drop)
                }),
                BackendError::InvalidValue,
            )
        }
        Op::DocumentRegenerate => {
            let id = world.rendition();
            both(
                external(move |b| regenerate(b, id, "synthetic-regeneration")),
                external(|b| regenerate(b, unknown(), "synthetic-refused")),
                BackendError::NotFound,
            )
        }
        Op::DocumentGenerate => {
            let record = world.client_record();
            let (wrong_kind, valid) = (
                generation(record.clone(), DocumentType::Invoice),
                generation(record, DocumentType::PriceList),
            );
            let generate = |request: GenerateDocument| {
                move |b: &GuiBackend| {
                    let key = key("generate").unwrap();
                    let cancel = CancelToken::default();
                    b.document_generate(&request, &key, &cancel).map(drop)
                }
            };
            both(
                owner(generate(valid)),
                owner(generate(wrong_kind)),
                BackendError::InvalidValue,
            )
        }
        Op::DocumentSaveAs => {
            let id = world.rendition();
            let target = world.scratch("saved").join("copy.pdf");
            let taken = target.clone();
            // The success makes the file; saving over it again is refused.
            both(
                owner(move |b| {
                    b.document_save_as(id, SaveWhat::Pdf, &chosen(target))
                        .map(drop)
                }),
                owner(move |b| {
                    b.document_save_as(id, SaveWhat::Pdf, &chosen(taken))
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::IssuerGet => Sample {
            success: external(|b| b.issuer_get().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::IssuerSave => {
            let seen = world.gui.issuer_get().unwrap().revision;
            let save = move |b: &GuiBackend, revision: Option<i64>| {
                let issuer = crate::profile::issuing::issuer();
                b.issuer_save(revision, &issuer).map(drop)
            };
            both(
                owner(move |b| save(b, seen)),
                owner(move |b| save(b, seen.map(|revision| revision + NEVER_READ))),
                BackendError::Conflict,
            )
        }
        Op::ValidatorStatus => Sample {
            success: owner(|b| b.validator_status().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::ValidatorSet => Sample {
            success: owner(|b| b.validator_set(None).map(drop)),
            refusal: Refusal::AccessOnly,
        },
        _ => unreachable!("{op:?} is not a document operation"),
    }
}
