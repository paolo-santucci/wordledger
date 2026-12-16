//! A backup of a dataset with documents, templates and files, restored into
//! another profile (FR-10, AD-03), and the synthetic issuer of the fixtures.

#[path = "support/issuing.rs"]
mod issuing;
#[path = "support/m5.rs"]
mod m5;

use std::{fs, path::Path};

use m5::{blobs, business_root, chosen, client, created, folder, isolated, profile_name, store};
use wl_application::{BusinessStore, BusinessTx};
use wl_backend_api::{
    AddDestination, Associate, AssociateMode, BackupAdmin, BackupTrigger, CancelToken, CivilDate,
    CivilDateTime, DestinationKind, DocumentBackend, DocumentQuery, DocumentType, Execution,
    FileAdmin, FileEntryView, FinanceBackend, FixtureAdmin, ItemPricing, LocalizedText,
    NewInvoiceDraft, NewJob, OperationStage, Outcome, PageRequest, PricingMode, ProgressSink,
    RateChoice, RecordRef, RescanScope, RestoreAdmin, StageRestore, TemplateAdmin, TemplateBackend,
    TemplateQuery, UserConfirmed, WorkBackend,
};
use wl_backend_local::{DiagnosticsBackend, GuiBackend};
use wl_persistence::sha256_hex as sha256;

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn issue_invoice(gui: &GuiBackend, record: &RecordRef) {
    let client = wl_backend_api::ClientId(record.id);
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
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = wl_backend_api::IssueInvoice {
        document: issuing::options(),
        issue_on: CivilDate::parse("2026-01-10").unwrap(),
        due_on: None,
        rate: None,
    };
    let cancel = CancelToken::default();
    let issue = |execution| {
        gui.issue_invoice(draft.id, draft.revision, &request, None, execution, &cancel)
            .unwrap()
    };
    let Outcome::Planned(plan) = issue(Execution::DryRun) else {
        panic!("a plan");
    };
    assert!(matches!(
        issue(Execution::Confirm(plan.token)),
        Outcome::Applied(_)
    ));
}

fn publish_template(gui: &GuiBackend) {
    let query = TemplateQuery {
        doc_type: Some(DocumentType::Invoice),
        page: PageRequest::default(),
    };
    let row = gui.template_list(&query).unwrap().rows.remove(0);
    let from = gui.template_get(row.id).unwrap().versions[0]
        .reference
        .version;
    let name = LocalizedText {
        it: "Sintetico".into(),
        en: "Synthetic".into(),
    };
    let draft = gui.template_derive(from, name).unwrap();
    gui.template_promote(
        draft.reference.version,
        draft.revision,
        &CancelToken::default(),
    )
    .unwrap();
}

fn associate(
    gui: &GuiBackend,
    record: &RecordRef,
    source: &Path,
    mode: AssociateMode,
    include_content: bool,
) -> FileEntryView {
    let mut done = gui
        .files_associate(&Associate {
            record: record.clone(),
            sources: vec![chosen(source)],
            mode,
            include_content,
            subfolder: None,
            on_conflict: None,
        })
        .unwrap();
    assert!(done.conflicts.is_empty(), "{:?}", done.conflicts);
    done.applied.remove(0)
}

fn source_file(directory: &Path, name: &str) -> (std::path::PathBuf, String) {
    let path = directory.join(name);
    let content = format!("synthetic {name}\n");
    fs::write(&path, &content).unwrap();
    (path, sha256(content.as_bytes()))
}

fn counts(profile: &str) -> wl_domain::DatasetSummary {
    let mut summary = store(profile).read(|tx| tx.summary()).unwrap();
    summary.counts.audit_event = 0;
    summary
}

#[test]
fn fr_file_06_backup_with_documents_templates_files() {
    isolated("fr_file_06_backup_with_documents_templates_files", |work| {
        let source = profile_name("source");
        let gui = created(&source);
        issuing::ready(&gui);
        let record = client(&gui, "Synthetic Client");
        business_root(&gui, work);
        issue_invoice(&gui, &record);
        publish_template(&gui);
        let outside = folder(work, "outside");
        let (copy, copied) = source_file(&outside, "copied.txt");
        let (selected, selected_sha) = source_file(&outside, "selected.txt");
        let (unselected, unselected_sha) = source_file(&outside, "unselected.txt");
        let (gone, _) = source_file(&outside, "gone.txt");
        associate(&gui, &record, &copy, AssociateMode::Copy, false);
        associate(&gui, &record, &selected, AssociateMode::Link, true);
        associate(&gui, &record, &unselected, AssociateMode::Link, false);
        let missing = associate(&gui, &record, &gone, AssociateMode::Link, true);
        fs::remove_file(&gone).unwrap();
        gui.files_rescan(RescanScope::All, &CancelToken::default())
            .unwrap();
        let destination = folder(work, "copies");
        gui.add_destination(AddDestination {
            label: "copies".into(),
            path: destination.clone(),
            kind: DestinationKind::Local,
            separate_storage: UserConfirmed::by_owner(),
        })
        .unwrap();
        let revision = gui.backup_overview().unwrap().settings.revision;
        gui.set_plaintext(UserConfirmed::by_owner(), revision)
            .unwrap();

        let report = gui
            .run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())
            .unwrap();

        assert_eq!(report.linked_content_missing, [missing.row.id]);
        let archive = fs::read_dir(&destination)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let target_name = profile_name("target");
        let target = GuiBackend::open_profile(&target_name).unwrap();
        let request = StageRestore {
            archive,
            identity: None,
        };
        let staged = target
            .stage_restore(request, &Quiet, &CancelToken::default())
            .unwrap();
        target
            .activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
            .unwrap();

        let restored = counts(&target_name);
        let before = counts(&source);
        assert_eq!(restored.counts, before.counts);
        assert_eq!(restored.files, before.files);
        // The four associated files and the working copy of the issued invoice.
        assert_eq!(restored.counts.fs_entry, 5);
        assert!(restored.counts.doc_rendition > 0 && restored.counts.tpl_version > 0);
        let found = blobs(&target_name);
        for sha in &found {
            let path = m5::dataset_directory(&target_name)
                .join("files")
                .join(&sha[..2])
                .join(sha);
            assert_eq!(&sha256(&fs::read(path).unwrap()), sha);
        }
        assert!(found.contains(&copied) && found.contains(&selected_sha));
        assert!(!found.contains(&unselected_sha));
        let query = DocumentQuery {
            record: None,
            doc_type: None,
            role: None,
            page: PageRequest::default(),
        };
        let documents = target.document_list(&query).unwrap().rows;
        assert!(!documents.is_empty());
        for document in documents {
            assert!(found.contains(&target.document_get(document.id).unwrap().pdf_sha256));
        }
    });
}

#[test]
fn nfr08_a_seeded_dataset_holds_the_synthetic_issuer() {
    isolated("nfr08_a_seeded_dataset_holds_the_synthetic_issuer", |_| {
        let profile = profile_name("seeded");
        let build = wl_backend_api::BuildInfo {
            git_sha: "test".to_owned(),
            toolchain: "test".to_owned(),
            profile: "debug".to_owned(),
        };
        DiagnosticsBackend::open(&profile, build)
            .unwrap()
            .seed(wl_domain::FixtureSize::Small, 20_261_212)
            .unwrap();

        let gui = GuiBackend::open_profile(&profile).unwrap();
        let issuer = gui.issuer_get().unwrap();

        let name = issuer.legal_name.as_deref().unwrap_or_default();
        assert!(name.contains("Synthetic"), "{issuer:?}");
    });
}
