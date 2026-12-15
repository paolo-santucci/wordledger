//! V35 folders and the Issuer and Documents groups of V32: one action without a
//! root, raw drafts kept on refusal, and Italian and English alike.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::{Model, documents, folders, issuer};
use crate::features::Feature;
use crate::features::catalog::harness::Screen;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

const LANGUAGES: [Language; 2] = [Language::It, Language::En];

fn template(kind: FolderKind, pattern: &str, subfolders: &[&str]) -> FolderTemplateView {
    FolderTemplateView {
        kind,
        state: SettingState::NotYetCreated,
        name_pattern: pattern.to_owned(),
        subfolders: subfolders.iter().map(|&name| name.to_owned()).collect(),
        revision: None,
    }
}

fn templates() -> Vec<FolderTemplateView> {
    vec![
        template(FolderKind::Client, "{code} client", &["Offers"]),
        template(FolderKind::Project, "{code} project", &["Incoming"]),
        template(FolderKind::Job, "{code} job", &["Work"]),
        template(FolderKind::Root, "", &["Expenses"]),
    ]
}

fn settings(root: bool) -> FolderSettingsView {
    FolderSettingsView {
        root: root.then(|| RootView {
            path_display: "/synthetic/business".to_owned(),
            available: true,
        }),
        create_on_record_creation: false,
    }
}

/// The folder requests queued since the last call.
fn folder_requests(screen: &mut Screen) -> Vec<(RequestTag, folders::Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Folders(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

/// The settings page with its folder reads answered.
fn with_folders(language: Language, root: bool) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    for (tag, request) in folder_requests(&mut screen) {
        let reply = match request {
            folders::Request::Settings => folders::Reply::Settings(settings(root)),
            folders::Request::Templates => folders::Reply::Templates(templates()),
            other => panic!("not a read: {other:?}"),
        };
        model.folders.apply(tag, Ok(reply));
    }
    screen.settle(&mut model);
    (screen, model)
}

fn one_folder_request(screen: &mut Screen) -> (RequestTag, folders::Request) {
    let mut queued = folder_requests(screen);
    assert_eq!(queued.len(), 1, "exactly one request: {queued:?}");
    queued.remove(0)
}

#[test]
fn fr_file_01_v35_without_a_root_there_is_one_action() {
    for language in LANGUAGES {
        let (mut screen, mut model) = with_folders(language, false);
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&screen.tr("settings.folders.no_root")));
        for absent in [
            "settings.folders.create_automatically",
            "settings.folders.edit_names",
            "settings.folders.relocate",
        ] {
            assert!(!shown.shows(&screen.tr(absent)), "{absent}");
        }

        screen.press(&mut model, &screen.tr("settings.folders.choose_root"));
        assert!(folder_requests(&mut screen).is_empty(), "nothing yet");
        screen.enter(
            &mut model,
            &screen.tr("settings.folders.root_path"),
            "/synthetic/business",
        );
        screen.press(&mut model, &screen.tr("settings.folders.use_folder"));

        let (_, request) = one_folder_request(&mut screen);
        let folders::Request::SetRoot(path) = request else {
            panic!("not the root: {request:?}");
        };
        assert_eq!(path.path(), std::path::Path::new("/synthetic/business"));
    }
}

#[test]
fn fr_file_01_v35_creating_automatically_applies_at_once() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    let shown = screen.settle(&mut model);
    assert!(shown.shows("/synthetic/business"));

    screen.press(
        &mut model,
        &screen.tr("settings.folders.create_automatically"),
    );

    let (_, request) = one_folder_request(&mut screen);
    assert!(
        matches!(request, folders::Request::SetCreate(true)),
        "{request:?}"
    );
}

#[test]
fn fr_file_01_v35_an_invalid_pattern_stays_as_typed_and_takes_the_focus() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
    let label = screen.required("settings.folders.client_pattern");
    screen.enter(&mut model, &label, "a/b");
    assert!(model.is_dirty());

    screen.press(&mut model, &screen.tr("settings.folders.review"));
    assert!(folder_requests(&mut screen).is_empty(), "a review first");
    screen.press(&mut model, &screen.tr("settings.folders.save_names"));
    let (tag, request) = one_folder_request(&mut screen);
    let folders::Request::Save(changes) = request else {
        panic!("not a save: {request:?}");
    };
    assert_eq!(changes.len(), 1, "only what changed: {changes:?}");
    assert_eq!(changes[0].kind, FolderKind::Client);
    assert_eq!(changes[0].revision, None);
    let typed = changes[0].input.name_pattern.clone();
    assert!(typed.contains("a/b"));

    let refusal = BackendError::PathUnsafe(UnsafePathReason::Character);
    let failed = Some((FolderKind::Client, Failure::from(refusal)));
    model
        .folders
        .apply(tag, Ok(folders::Reply::Saved(Vec::new(), failed)));
    let shown = screen.settle(&mut model);

    assert!(model.is_dirty(), "the draft stays");
    assert!(shown.shows(&typed));
    assert_eq!(shown.focused, label);
    assert!(shown.shows(Failure::from(refusal).message(crate::i18n::catalog(Language::En))));
}

#[test]
fn fr_file_01_v35_a_blank_name_is_refused_beside_it_and_nothing_is_sent() {
    for language in LANGUAGES {
        let (mut screen, mut model) = with_folders(language, true);
        screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
        model
            .folders
            .editor_mut()
            .expect("an editor")
            .set_pattern(FolderKind::Project, "");
        screen.press(&mut model, &screen.tr("settings.folders.review"));
        let shown = screen.settle(&mut model);

        assert!(folder_requests(&mut screen).is_empty());
        assert_eq!(
            shown.focused,
            screen.required("settings.folders.project_pattern")
        );
        assert!(shown.shows(&screen.tr("field_reason.required")));
    }
}

#[test]
fn fr_file_01_v35_the_preview_of_folder_changes_is_a_dry_run() {
    let backend = MockBackend::new();
    let plan = Plan {
        operation: OperationId::FoldersBulkRename,
        affected: Vec::new(),
        consequences: vec![Consequence {
            code: ConsequenceCode::FoldersRenamed,
            count: 3,
        }],
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("a".repeat(64)),
    };
    backend.queue::<Outcome<FsOperationReport>>("folders_bulk_rename", Ok(Outcome::Planned(plan)));
    let rename = BulkRename {
        kind: FolderKind::Client,
        name_pattern: "{name}".to_owned(),
    };

    let reply = folders::handle(&backend, folders::Request::Preview(vec![rename]));

    let Ok(folders::Reply::Preview(counts)) = reply else {
        panic!("not a preview");
    };
    assert_eq!(counts, [(FolderKind::Client, 3)]);
    let calls = backend.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].arguments.contains("DryRun"),
        "{}",
        calls[0].arguments
    );
}

fn no_issuer() -> IssuerView {
    IssuerView {
        state: SettingState::NotYetCreated,
        legal_name: None,
        address: None,
        country: None,
        vat_id: None,
        tax_code: None,
        email: None,
        phone: None,
        payment_details: None,
        logo_sha256: None,
        revision: None,
    }
}

fn issuer_requests(screen: &mut Screen) -> Vec<(RequestTag, issuer::Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Issuer(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

fn with_issuer(language: Language) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    for (tag, _) in issuer_requests(&mut screen) {
        model
            .issuer
            .apply(tag, Ok(issuer::Reply::Issuer(no_issuer())));
    }
    screen.settle(&mut model);
    (screen, model)
}

#[test]
fn fr_file_01_v35_a_conflict_keeps_what_was_typed_and_takes_the_rest_from_the_store() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
    model
        .folders
        .editor_mut()
        .expect("the editor")
        .set_pattern(FolderKind::Client, "{name}");
    screen.press(&mut model, &screen.tr("settings.folders.review"));
    screen.press(&mut model, &screen.tr("settings.folders.save_names"));
    let (tag, _) = one_folder_request(&mut screen);
    let refused = Some((FolderKind::Client, Failure::Backend(BackendError::Conflict)));
    let saved = folders::Reply::Saved(Vec::new(), refused);
    model.folders.apply(tag, Ok(saved));
    screen.settle(&mut model);

    // Someone else changed the subfolders meanwhile.
    let (tag, request) = one_folder_request(&mut screen);
    assert!(
        matches!(request, folders::Request::Templates),
        "{request:?}"
    );
    let mut stored = templates();
    for template in &mut stored {
        if template.kind == FolderKind::Client {
            template.subfolders = vec!["Elsewhere".to_owned()];
            template.revision = Some(7);
        }
    }
    let reply = folders::Reply::Templates(stored);
    model.folders.apply(tag, Ok(reply));
    screen.settle(&mut model);

    screen.press(&mut model, &screen.tr("settings.folders.review"));
    screen.press(&mut model, &screen.tr("settings.folders.save_names"));
    let (_, request) = one_folder_request(&mut screen);
    let folders::Request::Save(changes) = request else {
        panic!("a save: {request:?}");
    };
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].revision, Some(7));
    assert_eq!(changes[0].input.name_pattern, "{name}");
    assert_eq!(changes[0].input.subfolders, ["Elsewhere"]);
}

#[test]
fn fr_file_01_v35_preview_counts_leave_with_the_pattern_they_were_read_for() {
    let (mut screen, mut model) = with_folders(Language::En, true);
    screen.press(&mut model, &screen.tr("settings.folders.edit_names"));
    let pattern = |model: &mut Model, typed: &str| {
        let editor = model.folders.editor_mut().expect("the editor");
        editor.set_pattern(FolderKind::Client, typed);
    };
    pattern(&mut model, "{name}");
    screen.press(&mut model, &screen.tr("settings.folders.preview"));
    let (tag, _) = one_folder_request(&mut screen);
    let counts = folders::Reply::Preview(vec![(FolderKind::Client, 3)]);
    model.folders.apply(tag, Ok(counts));
    let folder = screen.tr("settings.folders.client");
    let line = crate::i18n::catalog(Language::En).tr_args(
        "settings.folders.would_rename",
        &[("folder", &folder), ("count", "3")],
    );
    assert!(screen.settle(&mut model).shows(&line));

    pattern(&mut model, "{code}");
    assert!(!screen.settle(&mut model).shows(&line));
}

#[test]
fn fr_tpl_04_issuer_group_names_each_missing_field() {
    for language in LANGUAGES {
        let (mut screen, mut model) = with_issuer(language);
        let shown = screen.settle(&mut model);
        let missing = |screen: &Screen, field: &'static str| {
            let texts = crate::i18n::catalog(screen.language);
            texts.tr_args("settings.issuer.missing", &[("field", texts.tr(field))])
        };
        for field in ["settings.issuer.legal_name", "settings.issuer.address"] {
            assert!(shown.shows(&missing(&screen, field)), "{field}");
        }

        screen.press(&mut model, &screen.tr("settings.issuer.edit"));
        screen.press(&mut model, &screen.tr("shell.commit.save"));
        let shown = screen.settle(&mut model);

        assert!(issuer_requests(&mut screen).is_empty(), "nothing is sent");
        for field in ["settings.issuer.legal_name", "settings.issuer.address"] {
            assert!(shown.shows(&missing(&screen, field)), "{field}");
        }
        assert_eq!(shown.focused, screen.required("settings.issuer.legal_name"));
    }
}

#[test]
fn fr_tpl_04_a_complete_issuer_is_saved_as_typed() {
    let (mut screen, mut model) = with_issuer(Language::En);
    screen.press(&mut model, &screen.tr("settings.issuer.edit"));
    let name = screen.required("settings.issuer.legal_name");
    screen.enter(&mut model, &name, "Synthetic Studio");
    let address = screen.required("settings.issuer.address");
    screen.enter(&mut model, &address, "1 Example Street");
    screen.press(&mut model, &screen.tr("shell.commit.save"));

    let mut queued = issuer_requests(&mut screen);
    assert_eq!(queued.len(), 1);
    let (_, issuer::Request::Save { revision, input }) = queued.remove(0) else {
        panic!("not a save");
    };
    assert_eq!(revision, None);
    assert_eq!(input.legal_name, "Synthetic Studio");
    assert_eq!(input.address, "1 Example Street");
    assert_eq!(input.vat_id, None, "a blank entry is absent");
    assert_eq!(input.logo, Patch::Keep);
}

#[test]
fn fr_tpl_11_the_documents_group_sets_the_validator_on_request_only() {
    for language in LANGUAGES {
        let (mut screen, mut model) = (Screen::new(language), Model::default());
        screen.settle(&mut model);
        let mut reads = 0;
        for command in std::mem::take(&mut screen.commands) {
            if let Command::DocumentSettings(tag, documents::Request::Status) = command {
                reads += 1;
                let status = ValidatorStatus {
                    state: ValidatorState::Unavailable(UnavailableValidator::NotConfigured),
                    executable_display: None,
                    version: None,
                };
                model
                    .documents
                    .apply(tag, Ok(documents::Reply::Status(status)));
            }
        }
        assert_eq!(reads, 1);
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&screen.tr("settings.validator.not_configured")));
        assert!(!shown.shows(&screen.tr("settings.validator.remove")));

        screen.press(&mut model, &screen.tr("settings.validator.change"));
        screen.enter(
            &mut model,
            &screen.tr("settings.validator.path"),
            "/synthetic/verapdf",
        );
        screen.press(&mut model, &screen.tr("shell.commit.save"));

        let queued = std::mem::take(&mut screen.commands);
        let set: Vec<_> = queued
            .iter()
            .filter_map(|command| match command {
                Command::DocumentSettings(_, documents::Request::Set(path)) => path.as_ref(),
                _ => None,
            })
            .collect();
        assert_eq!(set.len(), 1);
        assert_eq!(set[0].path(), std::path::Path::new("/synthetic/verapdf"));
    }
}
