//! The template library through the composed backend (FR-16, FR-20, AD-14):
//! export and import, hostile packages, external editing and who may read.

#[path = "support/issuing.rs"]
mod issuing;
#[path = "support/m5.rs"]
mod m5;

use std::{fs, path::Path};

use m5::{blobs, chosen, created, entry, isolated, profile_name, store, stored_zip};
use wl_application::templates::TemplateTx;
use wl_application::{BusinessStore, BusinessTx};
use wl_backend_api::{
    AccessMode, BackendError, CancelToken, DocumentBackend, DocumentType, ExternalInterface,
    Language, LocalizedText, PageRequest, PolicyAdmin, PreviewRequest, PreviewSource,
    TemplateAdmin, TemplateBackend, TemplateQuery, TemplateVersionId, VersionState, VirtualPath,
};
use wl_backend_local::{GuiBackend, LocalBackend};

const MANIFEST: &[u8] = include_bytes!("../../../templates/builtin/invoice/template.json");
const MAIN: &[u8] = include_bytes!("../../../templates/builtin/invoice/main.typ");
const SAMPLE: &[u8] = include_bytes!("../../../templates/builtin/invoice/sample.json");
const STRINGS: &[u8] = include_bytes!("../../../templates/builtin/invoice/strings.json");
const PLUGIN: &[u8] = include_bytes!("../../../tests/fixtures/templates/hostile/plugin.typ");

fn invoices() -> TemplateQuery {
    TemplateQuery {
        doc_type: Some(DocumentType::Invoice),
        page: PageRequest::default(),
    }
}

fn builtin_version(gui: &GuiBackend) -> TemplateVersionId {
    let row = gui.template_list(&invoices()).unwrap().rows.remove(0);
    gui.template_get(row.id).unwrap().versions[0]
        .reference
        .version
}

fn name(text: &str) -> LocalizedText {
    LocalizedText {
        it: text.to_owned(),
        en: text.to_owned(),
    }
}

fn counts(profile: &str) -> wl_domain::RecordCounts {
    let mut counts = store(profile).read(|tx| tx.summary()).unwrap().counts;
    counts.audit_event = 0;
    counts
}

#[test]
fn fr_tpl_03_export_import_into_new_dataset_renders_samples() {
    isolated(
        "fr_tpl_03_export_import_into_new_dataset_renders_samples",
        |work| {
            issuing::build_worker();
            let source = created(&profile_name("source"));
            let draft = source
                .template_derive(builtin_version(&source), name("Synthetic export"))
                .unwrap();
            let promoted = source
                .template_promote(
                    draft.reference.version,
                    draft.revision,
                    &CancelToken::default(),
                )
                .unwrap();
            assert_eq!(promoted.state, VersionState::Published);
            let package = work.join("package.zip");
            source
                .template_export(promoted.reference.version, &chosen(&package))
                .unwrap();

            let other = profile_name("other");
            let target = created(&other);
            let report = target
                .template_import(&chosen(&package), &CancelToken::default())
                .unwrap();
            let checked = target
                .template_check(report.draft.version, &CancelToken::default())
                .unwrap();

            assert!(checked.ok, "{:?}", checked.diagnostics);
            assert!(checked.page_count.is_some_and(|pages| pages > 0));
            assert_eq!(counts(&other).tpl_template, 1);
            assert!(!blobs(&other).is_empty());
        },
    );
}

#[test]
fn fr_tpl_03_every_hostile_zip_leaves_row_and_blob_counts_unchanged() {
    isolated(
        "fr_tpl_03_every_hostile_zip_leaves_row_and_blob_counts_unchanged",
        |work| {
            issuing::build_worker();
            let profile = profile_name("hostile");
            let gui = created(&profile);
            let sound = || {
                vec![
                    entry("template.json", MANIFEST),
                    entry("main.typ", MAIN),
                    entry("sample.json", SAMPLE),
                    entry("strings.json", STRINGS),
                ]
            };
            let with = |extra: &[(&'static str, &'static [u8], u32)]| {
                let mut entries = sound();
                entries.extend(extra.iter().map(|&(name, bytes, mode)| m5::Entry {
                    name,
                    bytes,
                    mode,
                }));
                stored_zip(&entries)
            };
            let mut plugin = sound();
            plugin[1] = entry("main.typ", PLUGIN);
            let hostile = [
                ("garbage", b"not an archive".to_vec()),
                ("traversal", with(&[("../escape.typ", b"x", 0o100_644)])),
                ("absolute", with(&[("/escape.typ", b"x", 0o100_644)])),
                ("symlink", with(&[("link.typ", b"/etc/passwd", 0o120_777)])),
                ("executable", with(&[("run.sh", b"#!/bin/sh", 0o100_755)])),
                ("duplicate", with(&[("main.typ", b"= Other", 0o100_644)])),
                ("no manifest", stored_zip(&[entry("main.typ", MAIN)])),
                ("plugin source", stored_zip(&plugin)),
            ];
            let before = (counts(&profile), blobs(&profile));
            for (kind, bytes) in hostile {
                let path = work.join("hostile.zip");
                fs::write(&path, bytes).unwrap();

                let outcome = gui.template_import(&chosen(&path), &CancelToken::default());

                assert!(
                    matches!(outcome, Err(ref error) if *error != BackendError::Unsupported),
                    "{kind}: {outcome:?}"
                );
                assert_eq!((counts(&profile), blobs(&profile)), before, "{kind}");
            }
            // The same entries without the hostile one are accepted.
            let path = work.join("sound.zip");
            fs::write(&path, stored_zip(&sound())).unwrap();
            gui.template_import(&chosen(&path), &CancelToken::default())
                .unwrap();
        },
    );
}

/// AD-09: a template never supplies fonts. Each refusal is the unsafe-entry
/// error of the `.wasm` check, and nothing of the package is stored.
#[test]
fn fr_tpl_03_a_package_with_a_font_is_refused_with_nothing_stored() {
    isolated(
        "fr_tpl_03_a_package_with_a_font_is_refused_with_nothing_stored",
        |work| {
            issuing::build_worker();
            let profile = profile_name("fonts");
            let gui = created(&profile);
            // The header of a font: one table record, and the WOFF2 form.
            let sfnt: &'static [u8] =
                b"\0\x01\0\0\0\x01\0\x10\0\0\0\0OS/2\0\0\0\0\0\0\0\x1c\0\0\0\x04";
            let woff2: &'static [u8] = Box::leak(Box::new({
                let mut bytes = b"wOF2".to_vec();
                bytes.resize(44, 0);
                bytes[13] = 1;
                bytes
            }));
            let fonts: [(&str, &str, &'static [u8]); 7] = [
                ("ttf by name", "fonts/a.ttf", b"not a font"),
                ("otf by name", "a.otf", b"not a font"),
                ("ttc by name", "fonts/a.TTC", b"not a font"),
                ("woff by name", "a.woff", b"not a font"),
                ("woff2 by name", "a.woff2", b"not a font"),
                ("sfnt by magic", "logo.png", sfnt),
                ("woff2 by magic", "logo.gif", woff2),
            ];
            let before = (counts(&profile), blobs(&profile));
            for (kind, name, bytes) in fonts {
                let entries = [
                    entry("template.json", MANIFEST),
                    entry("main.typ", MAIN),
                    entry("sample.json", SAMPLE),
                    entry("strings.json", STRINGS),
                    m5::Entry {
                        name,
                        bytes,
                        mode: 0o100_644,
                    },
                ];
                let path = work.join("font.zip");
                fs::write(&path, stored_zip(&entries)).unwrap();

                let outcome = gui.template_import(&chosen(&path), &CancelToken::default());

                assert_eq!(outcome, Err(BackendError::ImportUnsafeEntry), "{kind}");
                assert_eq!((counts(&profile), blobs(&profile)), before, "{kind}");
            }
        },
    );
}

#[test]
fn fr_tpl_03_a_checked_out_draft_reloads_external_edits_and_refuses_links() {
    isolated(
        "fr_tpl_03_a_checked_out_draft_reloads_external_edits_and_refuses_links",
        |_| {
            issuing::build_worker();
            let profile = profile_name("edit");
            let gui = created(&profile);
            let draft = gui
                .template_derive(builtin_version(&gui), name("Synthetic edit"))
                .unwrap();
            let id = draft.reference.version;
            let checkout = gui.template_checkout(id, draft.revision).unwrap();
            let directory = Path::new(&checkout.directory_display);
            assert!(directory.starts_with(m5::root_of(&profile)));
            let main = VirtualPath("main.typ".into());
            let unchanged = gui.template_reload(id, draft.revision, &[]).unwrap();
            assert!(unchanged.applied.is_empty() && unchanged.conflicts.is_empty());

            let mut text = fs::read_to_string(directory.join("main.typ")).unwrap();
            text.push_str("// edited outside\n");
            fs::write(directory.join("main.typ"), &text).unwrap();
            // An editor's swap file is not part of the template.
            fs::write(directory.join(".main.typ.swp"), "swap").unwrap();
            // A reload is a write of the draft, so the revision is read again.
            let revision = gui.template_draft_file_get(id, &main).unwrap().revision;
            let report = gui.template_reload(id, revision, &[]).unwrap();

            assert_eq!(report.applied, ["main.typ"]);
            assert_eq!(gui.template_draft_file_get(id, &main).unwrap().text, text);

            #[cfg(unix)]
            {
                let revision = gui.template_draft_file_get(id, &main).unwrap().revision;
                std::os::unix::fs::symlink("/etc/passwd", directory.join("link.typ")).unwrap();
                let refused = gui.template_reload(id, revision, &[]);
                assert_eq!(refused.map(drop), Err(BackendError::TemplateInvalid));
                gui.template_discard_draft(id, revision).unwrap();
                assert!(!directory.exists());
            }
        },
    );
}

#[test]
fn fr_tpl_03_external_callers_read_templates_only_as_their_policy_allows() {
    isolated(
        "fr_tpl_03_external_callers_read_templates_only_as_their_policy_allows",
        |_| {
            let profile = std::env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
            let gui = created(&profile);
            let cli = LocalBackend::cli().unwrap();
            let mcp = LocalBackend::mcp().unwrap();
            let disabled = cli.template_list(&invoices());
            assert!(disabled.is_err(), "{disabled:?}");

            for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
                let revision = gui.policy(interface).unwrap().revision;
                gui.set_policy(interface, AccessMode::ReadOnly, revision, true)
                    .unwrap();
            }

            assert!(!cli.template_list(&invoices()).unwrap().rows.is_empty());
            cli.template_variables(DocumentType::Invoice).unwrap();
            // M6 FR-CLI-01: template.resolve is a CLI read; MCP still has none.
            let resolved = cli.template_resolve(DocumentType::Invoice, None, Language::It);
            assert!(resolved.is_ok(), "{resolved:?}");
            let hidden = mcp.template_resolve(DocumentType::Invoice, None, Language::It);
            assert!(hidden.is_err(), "{hidden:?}");
            assert!(mcp.template_list(&invoices()).is_err());
        },
    );
}

fn sample_preview(doc_type: DocumentType, template: Option<TemplateVersionId>) -> PreviewRequest {
    PreviewRequest {
        source: PreviewSource::Sample(doc_type),
        doc_type: None,
        period: None,
        template,
        params: None,
        language: Language::En,
        first_page: 1,
        last_page: 1,
        pixels_per_pt: "1".to_owned(),
    }
}

/// FR-08: a sample needs no stored built-in, and previewing it writes nothing.
#[test]
fn fr_08_a_sample_of_every_builtin_previews_on_a_fresh_store_and_writes_nothing() {
    isolated(
        "fr_08_a_sample_of_every_builtin_previews_on_a_fresh_store_and_writes_nothing",
        |_| {
            issuing::build_worker();
            let profile = profile_name("sample");
            let gui = created(&profile);
            let before = (counts(&profile), blobs(&profile));

            for doc_type in DocumentType::ALL {
                let pages = gui
                    .document_preview(&sample_preview(doc_type, None), &CancelToken::default())
                    .unwrap_or_else(|error| panic!("{doc_type:?}: {error:?}"));
                assert!(pages.page_count >= 1, "{doc_type:?}");
                assert_eq!(pages.pages.len(), 1, "{doc_type:?}");
            }

            assert_eq!((counts(&profile), blobs(&profile)), before);
        },
    );
}

#[test]
fn fr_08_a_sample_preview_of_an_unusable_version_says_why() {
    isolated(
        "fr_08_a_sample_preview_of_an_unusable_version_says_why",
        |_| {
            issuing::build_worker();
            let profile = profile_name("nosample");
            let gui = created(&profile);
            let preview = |version| {
                let request = sample_preview(DocumentType::Invoice, Some(version));
                gui.document_preview(&request, &CancelToken::default())
                    .map(drop)
            };
            let unknown = TemplateVersionId(wl_domain::RecordId::from_bytes([0x5a; 16]));
            assert_eq!(preview(unknown), Err(BackendError::NotFound));

            // No operation publishes a version without a sample, so the test
            // writes one into the store.
            let draft = gui
                .template_derive(builtin_version(&gui), name("Synthetic no sample"))
                .unwrap();
            let id = draft.reference.version;
            store(&profile)
                .write(|tx| {
                    tx.remove_version_file(id, &VirtualPath("sample.json".into()))?;
                    let mut version = tx.version(id)?.ok_or(BackendError::NotFound)?;
                    version.state = VersionState::Published;
                    version.published_at = Some(version.created_at);
                    tx.update_version(&version)
                })
                .unwrap();

            assert_eq!(preview(id), Err(BackendError::TemplateInvalid));
        },
    );
}
