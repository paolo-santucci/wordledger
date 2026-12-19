//! Templates and legacy imports.

use super::*;

pub(super) fn templates(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let builtin = world.builtin_version();
    let cancel = CancelToken::default;
    match op {
        Op::TemplateList => paged(|b, p| {
            let query = TemplateQuery {
                doc_type: None,
                page: p.clone(),
            };
            b.template_list(&query).map(drop)
        }),
        Op::TemplateGet => found(world.builtin_template(), |b, id| {
            b.template_get(id).map(drop)
        }),
        // A client with no default of its own resolves the global one.
        Op::TemplateResolve => Sample {
            success: external(|b| {
                let invoice = DocumentType::Invoice;
                b.template_resolve(invoice, None, Language::En).map(drop)
            }),
            refusal: Refusal::AccessOnly,
        },
        Op::TemplateVariables => Sample {
            success: external(|b| b.template_variables(DocumentType::Invoice).map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::TemplateHighlight => both(
            owner(|b| b.template_highlight("= Synthetic").map(drop)),
            owner(|b| {
                // One byte over the 1 MiB that is highlighted.
                let long = "a".repeat((1 << 20) + 1);
                b.template_highlight(&long).map(drop)
            }),
            BackendError::InvalidValue,
        ),
        Op::TemplateCheck => owner_found(world.template_draft().reference.version, move |b, id| {
            b.template_check(id, &cancel()).map(drop)
        }),
        Op::TemplateDraftFileGet => {
            owner_found(world.template_draft().reference.version, |b, id| {
                let main = VirtualPath("main.typ".into());
                b.template_draft_file_get(id, &main).map(drop)
            })
        }
        Op::TemplateDraftFilePut => {
            let draft = world.template_draft();
            let id = draft.reference.version;
            owner_revised(draft.revision, move |b, revision| {
                let main = VirtualPath("main.typ".into());
                let text = b.template_draft_file_get(id, &main)?.text;
                let edited = format!("{text}// Synthetic edit\n");
                b.template_draft_file_put(id, revision, &main, &edited)
                    .map(drop)
            })
        }
        Op::TemplateExport => {
            let target = world.scratch("package").join("package.zip");
            let again = target.clone();
            both(
                owner(move |b| b.template_export(builtin, &chosen(target)).map(drop)),
                owner(move |b| b.template_export(builtin, &chosen(again)).map(drop)),
                BackendError::DestinationRejected(PathRejection::AlreadyExists),
            )
        }
        Op::TemplateDerive => {
            let name = |text: &str| LocalizedText {
                it: text.into(),
                en: text.into(),
            };
            let (named, unnamed) = (name("Synthetic derived"), name(""));
            both(
                owner(move |b| b.template_derive(builtin, named).map(drop)),
                owner(move |b| b.template_derive(builtin, unnamed).map(drop)),
                BackendError::InvalidValue,
            )
        }
        Op::TemplateCustomize => owner_found(builtin, |b, version| {
            b.template_customize(version, &ParamValues::new()).map(drop)
        }),
        Op::TemplateCheckout => {
            let draft = world.template_draft();
            let id = draft.reference.version;
            owner_revised(draft.revision, move |b, revision| {
                b.template_checkout(id, revision).map(drop)
            })
        }
        Op::TemplateReload => {
            let draft = world.checked_out();
            let id = draft.reference.version;
            owner_revised(draft.revision, move |b, revision| {
                b.template_reload(id, revision, &[]).map(drop)
            })
        }
        Op::TemplatePromote => {
            let (promoted, kept) = (world.template_draft(), world.template_draft());
            both(
                owner(move |b| {
                    let (id, revision) = (promoted.reference.version, promoted.revision);
                    b.template_promote(id, revision, &cancel()).map(drop)
                }),
                owner(move |b| {
                    let id = kept.reference.version;
                    let revision = kept.revision + NEVER_READ;
                    b.template_promote(id, revision, &cancel()).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::TemplateDiscardDraft => {
            let (discarded, kept) = (world.template_draft(), world.template_draft());
            both(
                owner(move |b| {
                    let (id, revision) = (discarded.reference.version, discarded.revision);
                    b.template_discard_draft(id, revision)
                }),
                owner(move |b| {
                    let id = kept.reference.version;
                    b.template_discard_draft(id, kept.revision + NEVER_READ)
                }),
                BackendError::Conflict,
            )
        }
        Op::TemplateSetDefault => {
            let choice = DefaultChoice {
                template: world.builtin_template(),
                version: None,
            };
            let others = choice.clone();
            // The global default is seeded at a revision no request can read.
            let client = world.client().id;
            both(
                owner(move |b| {
                    let (scope, invoice) = (DefaultScope::Client(client), DocumentType::Invoice);
                    b.template_set_default(scope, invoice, Some(choice), None)
                        .map(drop)
                }),
                owner(move |b| {
                    let (scope, invoice) = (DefaultScope::Client(unknown()), DocumentType::Invoice);
                    b.template_set_default(scope, invoice, Some(others), None)
                        .map(drop)
                }),
                BackendError::NotFound,
            )
        }
        Op::TemplateImport => {
            let package = world.scratch("import").join("package.zip");
            let missing = world.scratch("import").join("missing.zip");
            both(
                owner(move |b| {
                    b.template_export(builtin, &chosen(package.clone()))?;
                    b.template_import(&chosen(package), &cancel()).map(drop)
                }),
                owner(move |b| b.template_import(&chosen(missing), &cancel()).map(drop)),
                BackendError::FileMissing,
            )
        }
        Op::LegacyCatalogue => {
            let folder = world.scratch("legacy");
            let (rtf, text) = (folder.join("old.rtf"), folder.join("old.txt"));
            fs::write(&rtf, r"{\rtf1\ansi Synthetic}").unwrap();
            fs::write(&text, "Not an RTF source").unwrap();
            both(
                owner(move |b| {
                    b.legacy_catalogue(&chosen(rtf), LegacyKind::Template)
                        .map(drop)
                }),
                owner(move |b| {
                    b.legacy_catalogue(&chosen(text), LegacyKind::Template)
                        .map(drop)
                }),
                BackendError::InvalidValue,
            )
        }
        Op::LegacyMap => {
            let rtf = world.scratch("legacy").join("old.rtf");
            fs::write(&rtf, r"{\rtf1\ansi Synthetic}").unwrap();
            both(
                owner(move |b| {
                    let source = b.legacy_catalogue(&chosen(rtf), LegacyKind::Template)?;
                    b.legacy_map(source.id).map(drop)
                }),
                owner(|b| b.legacy_map(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a template operation"),
    }
}
