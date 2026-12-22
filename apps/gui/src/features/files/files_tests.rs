//! The files module (V27, V76, V106, V127 to V129) driven by keyboard: what each
//! view shows, what it asks the worker for and what it never sends.

use eframe::egui;
use wl_backend_api::*;

use super::Model;
use super::worker::{IncidentRow, Reply, Request};
use crate::features::catalog::harness::Screen;
use crate::features::{Feature, PageLayout};
use crate::messages::Failure;
use crate::shell::{Leave, Route};
use crate::worker::{Command, RequestTag};

const LANGUAGES: [Language; 2] = [Language::It, Language::En];
const SYNTHETIC_ROOT: &str = "/synthetic/business";

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn entry(n: u8) -> FileEntryId {
    FileEntryId(id(n))
}

fn record() -> RecordRef {
    RecordRef {
        kind: RecordKind::Job,
        id: id(1),
        code: Some("J-1042".to_owned()),
        number: None,
    }
}

fn row(
    n: u8,
    name: &str,
    mode: FileMode,
    state: FileState,
    ownership: FileOwnership,
) -> FileEntryRow {
    FileEntryRow {
        id: entry(n),
        record: record(),
        mode,
        state,
        ownership,
        name: name.to_owned(),
        relative_path: (mode == FileMode::Managed).then(|| format!("Jobs/J-1042/{name}")),
        revision: 3,
    }
}

fn managed(n: u8, name: &str) -> FileEntryRow {
    row(
        n,
        name,
        FileMode::Managed,
        FileState::Present,
        FileOwnership::Managed,
    )
}

fn linked(n: u8, name: &str, state: FileState) -> FileEntryRow {
    row(n, name, FileMode::Linked, state, FileOwnership::Linked)
}

fn view_of(row: FileEntryRow) -> FileEntryView {
    let external = (row.mode == FileMode::Linked).then(|| format!("/external/{}", row.name));
    FileEntryView {
        row,
        versions: vec![FileVersionView {
            sha256: "ab".repeat(32),
            byte_len: 2048,
            captured_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        }],
        protected: false,
        include_content: false,
        external_path_display: external,
    }
}

fn settings(root: bool) -> FolderSettingsView {
    FolderSettingsView {
        root: root.then(|| RootView {
            path_display: SYNTHETIC_ROOT.to_owned(),
            available: true,
        }),
        create_on_record_creation: false,
    }
}

fn requests(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Files(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

fn one_request(screen: &mut Screen) -> (RequestTag, Request) {
    let mut queued = requests(screen);
    assert_eq!(queued.len(), 1, "exactly one request: {queued:?}");
    queued.remove(0)
}

/// The window of the module with its root known and its first page read.
fn ready(language: Language, rows: Vec<FileEntryRow>) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    let (tag, request) = one_request(&mut screen);
    assert!(matches!(request, Request::Settings), "{request:?}");
    model.apply(tag, Ok(Reply::Settings(settings(true))));
    screen.settle(&mut model);
    let (tag, request) = one_request(&mut screen);
    assert!(matches!(request, Request::List(_)), "{request:?}");
    let page = Page {
        rows,
        next: None,
        total: None,
    };
    model.apply(tag, Ok(Reply::List(page)));
    screen.settle(&mut model);
    (screen, model)
}

/// Clicks the first row, which lies under the header. The rows have no
/// accessible bounds, so the place is taken from the header.
fn click_first_row(screen: &mut Screen, model: &mut Model) {
    let title = screen.tr("files.col.name");
    let shown = screen.settle(model);
    let header = shown
        .places
        .iter()
        .find(|(name, role, _)| *name == title && *role == egui::accesskit::Role::ColumnHeader)
        .expect("the header is drawn")
        .2;
    let at = egui::pos2(header.center().x, header.bottom() + 24.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
    screen.frame(model, events);
    screen.settle(model);
}

/// Selects the only row and answers the read of its detail.
fn select(screen: &mut Screen, model: &mut Model, view: FileEntryView) {
    click_first_row(screen, model);
    let (tag, request) = one_request(screen);
    assert!(matches!(request, Request::Detail(found) if found == view.row.id));
    model.apply(tag, Ok(Reply::Detail(Box::new(view))));
    screen.settle(model);
}

fn text(screen: &Screen, context: &'static str) -> String {
    screen.tr(context)
}

#[test]
fn fr_file_01_v27_without_a_root_there_is_one_action_and_no_list() {
    for language in LANGUAGES {
        let (mut screen, mut model) = (Screen::new(language), Model::default());
        screen.settle(&mut model);
        let (tag, _) = one_request(&mut screen);
        model.apply(tag, Ok(Reply::Settings(settings(false))));
        let shown = screen.settle(&mut model);

        assert!(shown.shows(&text(&screen, "files.no_root")));
        assert!(requests(&mut screen).is_empty(), "nothing to list");
        screen.press(&mut model, &text(&screen, "files.no_root.action"));
        assert_eq!(screen.left, Some(Leave::To(Route::Settings)));
    }
}

#[test]
fn fr_file_04_v106_ownership_and_availability_are_read_apart() {
    for language in LANGUAGES {
        let rows = vec![
            managed(1, "brief.docx"),
            linked(2, "reference.pdf", FileState::Missing),
            row(
                3,
                "INV-2026-042.pdf",
                FileMode::Managed,
                FileState::Incident,
                FileOwnership::Protected,
            ),
        ];
        let (mut screen, mut model) = ready(language, rows);
        let shown = screen.settle(&mut model);

        for column in [
            "files.col.name",
            "files.col.association",
            "files.col.storage",
            "files.col.location",
            "files.col.availability",
        ] {
            assert!(shown.shows(&text(&screen, column)), "{column}");
        }
        for context in [
            "files.ownership.managed",
            "files.ownership.linked",
            "files.ownership.protected",
            "files.state.present",
            "files.state.missing",
            "files.state.incident",
        ] {
            assert!(shown.shows(&text(&screen, context)), "{context}");
        }
        // A missing link is a state, not a deletion: the row stays.
        assert!(shown.shows("reference.pdf"));
    }
}

#[test]
fn fr_file_01_v27_an_empty_list_and_an_empty_filter_read_differently() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "shell.state.no_data")));

    screen.press(&mut model, &text(&screen, "files.filter.linked"));
    let (tag, request) = one_request(&mut screen);
    let Request::List(query) = request else {
        panic!("not a list: {request:?}");
    };
    assert_eq!(query.mode, Some(FileMode::Linked));
    model.apply(
        tag,
        Ok(Reply::List(Page {
            rows: Vec::new(),
            next: None,
            total: None,
        })),
    );
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "shell.state.no_matches")));
    assert!(!shown.shows(&text(&screen, "shell.state.no_data")));
}

#[test]
fn fr_file_01_v27_a_failed_read_is_an_error_and_not_an_empty_list() {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    let (tag, _) = one_request(&mut screen);
    model.apply(tag, Ok(Reply::Settings(settings(true))));
    screen.settle(&mut model);
    let (tag, _) = one_request(&mut screen);
    let failure = Failure::from(BackendError::Busy);
    model.apply(tag, Err(failure));
    let shown = screen.settle(&mut model);

    assert!(shown.shows(failure.message(crate::i18n::catalog(Language::En))));
    assert!(!shown.shows(&text(&screen, "shell.state.no_data")));
}

#[test]
fn fr_file_02_v128_copy_is_the_default_and_the_target_is_one_record() {
    for language in LANGUAGES {
        let (mut screen, mut model) = ready(language, vec![managed(1, "brief.docx")]);
        select(&mut screen, &mut model, view_of(managed(1, "brief.docx")));
        screen.press(&mut model, &text(&screen, "files.action.only_record"));
        let (tag, request) = one_request(&mut screen);
        let Request::List(query) = request else {
            panic!("not a list: {request:?}");
        };
        assert_eq!(query.record, Some(record()));
        model.apply(
            tag,
            Ok(Reply::List(Page {
                rows: Vec::new(),
                next: None,
                total: None,
            })),
        );
        screen.settle(&mut model);

        screen.press(&mut model, &text(&screen, "files.action.add"));
        let shown = screen.settle(&mut model);
        assert!(shown.shows("J-1042"), "the target association");
        // Nothing is asked until the sources are typed.
        assert!(requests(&mut screen).is_empty());
        screen.enter(
            &mut model,
            &screen.required("files.add.sources"),
            "/external/reference.pdf",
        );
        screen.press(&mut model, &text(&screen, "files.add.submit"));

        let (_, request) = one_request(&mut screen);
        let Request::Associate(associate) = request else {
            panic!("not an association: {request:?}");
        };
        assert_eq!(associate.mode, AssociateMode::Copy);
        assert!(!associate.include_content);
        assert_eq!(associate.on_conflict, None);
        assert_eq!(associate.record, record());
        assert_eq!(associate.sources.len(), 1);
        assert_eq!(
            associate.sources[0].path(),
            std::path::Path::new("/external/reference.pdf")
        );
    }
}

#[test]
fn fr_file_02_v128_a_record_view_can_start_the_association() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    model.add_files_for(record());
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.add.title")));
    assert!(shown.shows("J-1042"));
    assert!(!model.is_dirty(), "nothing typed yet");
}

fn open_form(language: Language) -> (Screen, Model) {
    let (mut screen, mut model) = ready(language, Vec::new());
    model.add_files_for(record());
    screen.settle(&mut model);
    let label = screen.required("files.add.sources");
    screen.enter(&mut model, &label, "/external/reference.pdf");
    (screen, model)
}

#[test]
fn fr_file_02_v128_move_is_explicit_and_asks_before_the_originals_leave() {
    let (mut screen, mut model) = open_form(Language::En);
    screen.press(&mut model, &text(&screen, "files.add.mode.move"));
    screen.press(&mut model, &text(&screen, "files.add.submit"));
    assert!(requests(&mut screen).is_empty(), "a confirmation first");
    let shown = screen.settle(&mut model);
    assert_eq!(shown.focused, text(&screen, "policy.confirm.cancel"));

    screen.press(&mut model, &text(&screen, "files.add.move_accept"));
    let (_, request) = one_request(&mut screen);
    let Request::Associate(associate) = request else {
        panic!("not an association: {request:?}");
    };
    assert_eq!(associate.mode, AssociateMode::Move);
}

#[test]
fn fr_file_02_v128_link_keeps_the_file_in_place_and_backup_content_is_opt_in() {
    let (mut screen, mut model) = open_form(Language::En);
    screen.press(&mut model, &text(&screen, "files.add.mode.link"));
    screen.press(&mut model, &text(&screen, "files.add.include_content"));
    screen.press(&mut model, &text(&screen, "files.add.submit"));

    let (_, request) = one_request(&mut screen);
    let Request::Associate(associate) = request else {
        panic!("not an association: {request:?}");
    };
    assert_eq!(associate.mode, AssociateMode::Link);
    assert!(associate.include_content);
}

fn conflicted(language: Language) -> (Screen, Model, RequestTag) {
    let (mut screen, mut model) = open_form(language);
    screen.press(&mut model, &text(&screen, "files.add.submit"));
    let (tag, _) = one_request(&mut screen);
    let result = AssociateResult {
        applied: Vec::new(),
        conflicts: vec![FileConflictView {
            source_name: "reference.pdf".to_owned(),
            target: "Jobs/J-1042/reference.pdf".to_owned(),
        }],
    };
    model.apply(tag, Ok(Reply::Associated(result)));
    screen.settle(&mut model);
    (screen, model, tag)
}

#[test]
fn fr_file_02_v128_a_conflict_offers_keep_both_skip_and_replace() {
    for language in LANGUAGES {
        let (mut screen, mut model, _) = conflicted(language);
        let shown = screen.settle(&mut model);
        assert!(shown.shows("Jobs/J-1042/reference.pdf"));
        for action in [
            "files.conflict.keep_both",
            "files.conflict.skip",
            "files.conflict.replace",
            "files.conflict.cancel",
        ] {
            assert!(shown.shows(&text(&screen, action)), "{action}");
        }

        screen.press(&mut model, &text(&screen, "files.conflict.keep_both"));
        let (_, request) = one_request(&mut screen);
        let Request::Associate(associate) = request else {
            panic!("not an association: {request:?}");
        };
        assert_eq!(associate.on_conflict, Some(ConflictResolution::KeepBoth));
    }
}

#[test]
fn fr_file_06_v128_replace_goes_through_a_confirmation_that_names_the_trash() {
    let (mut screen, mut model, _) = conflicted(Language::En);
    screen.press(&mut model, &text(&screen, "files.conflict.replace"));
    assert!(requests(&mut screen).is_empty(), "a confirmation first");
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.replace.effect")));

    screen.press(&mut model, &text(&screen, "files.replace.accept"));
    let (_, request) = one_request(&mut screen);
    let Request::Associate(associate) = request else {
        panic!("not an association: {request:?}");
    };
    assert_eq!(
        associate.on_conflict,
        Some(ConflictResolution::ReplaceMovingExistingToTrash)
    );
}

#[test]
fn fr_file_02_v128_cancelling_a_conflict_changes_nothing_and_keeps_the_sources() {
    let (mut screen, mut model, _) = conflicted(Language::En);
    screen.press(&mut model, &text(&screen, "files.conflict.cancel"));
    let shown = screen.settle(&mut model);

    assert!(requests(&mut screen).is_empty());
    assert!(!shown.shows(&text(&screen, "files.conflict.keep_both")));
    assert!(
        shown.shows("/external/reference.pdf"),
        "the selection stays"
    );
    assert!(model.is_dirty());
}

#[test]
fn fr_file_05_v128_a_refused_name_shows_its_reason_and_keeps_the_selection() {
    let (mut screen, mut model) = open_form(Language::En);
    screen.press(&mut model, &text(&screen, "files.add.submit"));
    let (tag, _) = one_request(&mut screen);
    let refusal = BackendError::PathUnsafe(UnsafePathReason::Reserved);
    model.apply(tag, Err(Failure::from(refusal)));
    let shown = screen.settle(&mut model);

    assert!(shown.shows(&text(&screen, "files.unsafe.reserved")));
    assert!(shown.shows("/external/reference.pdf"));
    assert!(!shown.shows(&text(&screen, "files.notice.added")));
}

#[test]
fn fr_file_03_v128_an_existing_folder_is_adopted_where_it_is() {
    let (mut screen, mut model) = open_form(Language::En);
    screen.enter(
        &mut model,
        &text(&screen, "files.adopt.folder"),
        "/external/Client files",
    );
    screen.press(&mut model, &text(&screen, "files.adopt.submit"));

    let (_, request) = one_request(&mut screen);
    let Request::Adopt {
        record: target,
        folder,
    } = request
    else {
        panic!("not an adoption: {request:?}");
    };
    assert_eq!(target, record());
    assert_eq!(
        folder.path(),
        std::path::Path::new("/external/Client files")
    );
}

#[test]
fn fr_file_02_v128_a_dirty_form_asks_the_guard_before_it_closes() {
    let (mut screen, mut model) = open_form(Language::En);
    assert!(model.is_dirty());
    screen.press(&mut model, &text(&screen, "shell.commit.cancel"));
    assert_eq!(screen.left, Some(Leave::Editor));
    model.discard();
    assert!(!model.is_dirty());
}

/// Opens the reconciliation page and returns what it asked for.
fn open_reconcile(screen: &mut Screen, model: &mut Model) -> Vec<(RequestTag, Request)> {
    screen.press(model, &text(screen, "files.tab.reconcile"));
    requests(screen)
}

fn incidents(model: &mut Model, queued: &mut Vec<(RequestTag, Request)>, rows: Vec<IncidentRow>) {
    let at = queued
        .iter()
        .position(|(_, request)| matches!(request, Request::Incidents))
        .expect("the incidents are read");
    let (tag, _) = queued.remove(at);
    model.apply(tag, Ok(Reply::Incidents { rows, more: false }));
}

fn reconcile(language: Language, report: RescanReport, rows: Vec<FileEntryRow>) -> (Screen, Model) {
    let (mut screen, mut model) = ready(language, Vec::new());
    model.rescanned(Ok(report));
    let mut queued = open_reconcile(&mut screen, &mut model);
    incidents(&mut model, &mut queued, Vec::new());
    let [(tag, Request::Entries(ids))] = queued.as_slice() else {
        panic!("not a read of names: {queued:?}");
    };
    assert!(!ids.is_empty());
    model.apply(*tag, Ok(Reply::Entries(rows)));
    screen.settle(&mut model);
    (screen, model)
}

fn report(missing: &[u8], moved: &[(u8, &str)]) -> RescanReport {
    RescanReport {
        new: Vec::new(),
        modified: Vec::new(),
        missing: missing.iter().map(|&n| entry(n)).collect(),
        moved: moved
            .iter()
            .map(|&(n, found)| PossibleMove {
                missing: entry(n),
                found: found.to_owned(),
            })
            .collect(),
    }
}

#[test]
fn fr_file_05_v127_a_missing_file_keeps_its_association_and_offers_relink() {
    for language in LANGUAGES {
        let missing = linked(2, "reference.pdf", FileState::Missing);
        let (mut screen, mut model) = reconcile(language, report(&[2], &[]), vec![missing]);
        let shown = screen.settle(&mut model);
        assert!(shown.shows("reference.pdf"));
        assert!(shown.shows(&text(&screen, "files.reconcile.missing")));
        assert!(shown.shows(&text(&screen, "files.reconcile.keep_missing")));

        screen.press(&mut model, &text(&screen, "files.reconcile.relink"));
        assert!(requests(&mut screen).is_empty(), "the new place first");
        screen.enter(
            &mut model,
            &text(&screen, "files.reconcile.relink_path"),
            "/external/moved/reference.pdf",
        );
        screen.press(&mut model, &text(&screen, "files.reconcile.relink_apply"));

        let (_, request) = one_request(&mut screen);
        let Request::Reconcile(resolutions) = request else {
            panic!("not a resolution: {request:?}");
        };
        assert_eq!(resolutions.len(), 1);
        assert!(matches!(
            &resolutions[0],
            FileResolution::Relink { entry: found, path }
                if *found == entry(2)
                    && path.path() == std::path::Path::new("/external/moved/reference.pdf")
        ));
    }
}

#[test]
fn fr_file_05_v127_a_missing_file_can_be_kept_missing_and_nothing_deletes_it() {
    let missing = linked(2, "reference.pdf", FileState::Missing);
    let (mut screen, mut model) = reconcile(Language::En, report(&[2], &[]), vec![missing]);
    let shown = screen.settle(&mut model);
    assert!(!shown.shows(&text(&screen, "files.action.delete")));
    assert!(!shown.shows(&text(&screen, "files.action.remove_reference")));

    screen.press(&mut model, &text(&screen, "files.reconcile.keep_missing"));
    let (_, request) = one_request(&mut screen);
    let Request::Reconcile(resolutions) = request else {
        panic!("not a resolution: {request:?}");
    };
    assert!(matches!(
        resolutions.as_slice(),
        [FileResolution::KeepMissing(found)] if *found == entry(2)
    ));
}

#[test]
fn fr_file_08_v127_a_possible_move_is_applied_only_by_accepting_it() {
    let missing = managed(2, "delivery.docx");
    let moved = report(&[], &[(2, "Jobs/J-1042/delivery-v2.docx")]);
    let (mut screen, mut model) = reconcile(Language::En, moved, vec![missing]);
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.reconcile.moved")));
    assert!(shown.shows("Jobs/J-1042/delivery-v2.docx"));
    assert!(
        requests(&mut screen).is_empty(),
        "nothing is applied by itself"
    );

    screen.press(&mut model, &text(&screen, "files.reconcile.accept_move"));
    let (_, request) = one_request(&mut screen);
    let Request::Reconcile(resolutions) = request else {
        panic!("not a resolution: {request:?}");
    };
    assert!(matches!(
        resolutions.as_slice(),
        [FileResolution::AcceptMove { missing, found }]
            if *missing == entry(2) && found == "Jobs/J-1042/delivery-v2.docx"
    ));
}

#[test]
fn fr_file_10_v127_an_integrity_incident_restores_and_is_never_accepted() {
    for language in LANGUAGES {
        let (mut screen, mut model) = ready(language, Vec::new());
        let mut queued = open_reconcile(&mut screen, &mut model);
        let protected = row(
            4,
            "INV-2026-042.pdf",
            FileMode::Managed,
            FileState::Incident,
            FileOwnership::Protected,
        );
        let incident = IncidentView {
            id: IncidentId(id(9)),
            subject: IncidentSubject::FileEntry(entry(4)),
            expected_sha256: "cd".repeat(32),
            observed_sha256: Some("ef".repeat(32)),
            detected_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
            resolved_at: None,
            recovery: RecoveryRoute::RestoreWorkingCopy,
        };
        let rows = vec![IncidentRow {
            incident,
            entry: Some(protected),
        }];
        incidents(&mut model, &mut queued, rows);
        let shown = screen.settle(&mut model);

        assert!(shown.shows(&text(&screen, "files.reconcile.incident")));
        assert!(shown.shows(&"cd".repeat(32)), "the expected hash");
        assert!(!shown.shows(&text(&screen, "files.reconcile.accept_move")));

        screen.press(&mut model, &text(&screen, "files.reconcile.restore_copy"));
        let (_, request) = one_request(&mut screen);
        assert!(matches!(
            request,
            Request::RestoreCopy { id: found, revision: 3 } if found == entry(4)
        ));
    }
}

#[test]
fn fr_file_08_v127_a_rescan_shows_progress_and_cancelling_it_changes_nothing() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    let mut queued = open_reconcile(&mut screen, &mut model);
    incidents(&mut model, &mut queued, Vec::new());
    screen.press(&mut model, &text(&screen, "files.reconcile.rescan"));
    let (tag, request) = one_request(&mut screen);
    let Request::Rescan { cancel } = request else {
        panic!("not a rescan: {request:?}");
    };
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.reconcile.scanning")));

    screen.press(&mut model, &text(&screen, "files.reconcile.cancel_scan"));
    assert!(cancel.is_cancelled());
    let cancelled = Failure::from(BackendError::Cancelled);
    model.apply(tag, Err(cancelled));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(cancelled.message(crate::i18n::catalog(Language::En))));
    assert!(model.rescan.is_none(), "a cancelled scan reports nothing");
}

#[test]
fn fr_file_08_v127_a_late_answer_to_an_old_scan_is_ignored() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    let mut queued = open_reconcile(&mut screen, &mut model);
    incidents(&mut model, &mut queued, Vec::new());
    screen.press(&mut model, &text(&screen, "files.reconcile.rescan"));
    let (_, _) = one_request(&mut screen);
    let stale = crate::worker::Tags::default().next("files_stale");
    model.apply(stale, Ok(Reply::Rescanned(report(&[2], &[]))));
    screen.settle(&mut model);
    assert!(model.rescan.is_none());
}

#[test]
fn fr_file_09_v129_removing_the_reference_asks_first_and_leaves_the_original() {
    for language in LANGUAGES {
        let (mut screen, mut model) = ready(
            language,
            vec![linked(2, "reference.pdf", FileState::Present)],
        );
        select(
            &mut screen,
            &mut model,
            view_of(linked(2, "reference.pdf", FileState::Present)),
        );
        screen.press(&mut model, &text(&screen, "files.action.remove_reference"));
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&text(&screen, "files.remove.effect_linked")));
        assert!(shown.shows(&text(&screen, "files.remove.delete_is_separate")));
        assert_eq!(shown.focused, text(&screen, "policy.confirm.cancel"));
        assert!(requests(&mut screen).is_empty());

        screen.press(&mut model, &text(&screen, "policy.confirm.cancel"));
        assert!(requests(&mut screen).is_empty(), "cancel changes nothing");

        screen.press(&mut model, &text(&screen, "files.action.remove_reference"));
        screen.press(&mut model, &text(&screen, "files.remove.accept"));
        let (_, request) = one_request(&mut screen);
        assert!(matches!(
            request,
            Request::RemoveReference { id: found, revision: 3 } if found == entry(2)
        ));
    }
}

#[test]
fn fr_file_06_delete_goes_to_the_trash_after_a_confirmation() {
    let (mut screen, mut model) = ready(Language::En, vec![managed(1, "brief.docx")]);
    select(&mut screen, &mut model, view_of(managed(1, "brief.docx")));
    screen.press(&mut model, &text(&screen, "files.action.delete"));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.delete.effect")));
    assert_eq!(shown.focused, text(&screen, "policy.confirm.cancel"));
    assert!(requests(&mut screen).is_empty());

    screen.press(&mut model, &text(&screen, "files.delete.accept"));
    let (_, request) = one_request(&mut screen);
    let Request::Delete {
        id: found,
        revision,
        permanent,
        ..
    } = request
    else {
        panic!("not a deletion: {request:?}");
    };
    assert_eq!((found, revision), (entry(1), 3));
    assert!(permanent.is_none(), "the trash comes first");
}

#[test]
fn fr_file_06_delete_without_trash_shows_the_permanent_deletion_confirmation() {
    for language in LANGUAGES {
        let (mut screen, mut model) = ready(language, vec![managed(1, "brief.docx")]);
        select(&mut screen, &mut model, view_of(managed(1, "brief.docx")));
        screen.press(&mut model, &text(&screen, "files.action.delete"));
        screen.press(&mut model, &text(&screen, "files.delete.accept"));
        let (tag, _) = one_request(&mut screen);
        let refused = Failure::from(BackendError::PermanentDeleteNotConfirmed);
        model.apply(tag, Err(refused));
        let shown = screen.settle(&mut model);

        assert!(shown.shows(&text(&screen, "files.delete.permanent_effect")));
        assert_eq!(shown.focused, text(&screen, "policy.confirm.cancel"));
        assert!(requests(&mut screen).is_empty(), "never without the owner");

        screen.press(&mut model, &text(&screen, "files.delete.permanent_accept"));
        let (_, request) = one_request(&mut screen);
        let Request::Delete { permanent, .. } = request else {
            panic!("not a deletion: {request:?}");
        };
        assert!(permanent.is_some());
    }
}

#[test]
fn fr_file_06_declining_the_permanent_deletion_keeps_the_file() {
    let (mut screen, mut model) = ready(Language::En, vec![managed(1, "brief.docx")]);
    select(&mut screen, &mut model, view_of(managed(1, "brief.docx")));
    screen.press(&mut model, &text(&screen, "files.action.delete"));
    screen.press(&mut model, &text(&screen, "files.delete.accept"));
    let (tag, _) = one_request(&mut screen);
    let refused = Failure::from(BackendError::PermanentDeleteNotConfirmed);
    model.apply(tag, Err(refused));
    screen.settle(&mut model);

    screen.press(&mut model, &text(&screen, "policy.confirm.cancel"));
    let shown = screen.settle(&mut model);
    assert!(requests(&mut screen).is_empty());
    assert!(!shown.shows(&text(&screen, "files.delete.permanent_effect")));
}

#[test]
fn fr_file_10_a_protected_copy_offers_neither_deletion_nor_removal() {
    let protected = row(
        3,
        "INV-2026-042.pdf",
        FileMode::Managed,
        FileState::Present,
        FileOwnership::Protected,
    );
    let (mut screen, mut model) = ready(Language::En, vec![protected.clone()]);
    let mut view = view_of(protected);
    view.protected = true;
    select(&mut screen, &mut model, view);
    let shown = screen.settle(&mut model);

    assert!(shown.shows(&text(&screen, "files.detail.protected")));
    for action in ["files.action.delete", "files.action.remove_reference"] {
        assert!(!shown.shows(&text(&screen, action)), "{action}");
    }
}

#[test]
fn fr_file_04_v106_backup_content_of_a_link_is_an_explicit_choice() {
    let (mut screen, mut model) = ready(
        Language::En,
        vec![linked(2, "reference.pdf", FileState::Present)],
    );
    select(
        &mut screen,
        &mut model,
        view_of(linked(2, "reference.pdf", FileState::Present)),
    );
    screen.press(&mut model, &text(&screen, "files.action.include_content"));
    let (_, request) = one_request(&mut screen);
    assert!(matches!(
        request,
        Request::SetInclusion { id: found, revision: 3, include: true } if found == entry(2)
    ));
}

fn relocation(language: Language) -> (Screen, Model) {
    let (mut screen, mut model) = ready(language, Vec::new());
    model.open_relocation();
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.relocate.title")));
    let (tag, request) = one_request(&mut screen);
    assert!(matches!(request, Request::Templates), "{request:?}");
    model.apply(tag, Ok(Reply::Templates(Vec::new())));
    screen.settle(&mut model);
    (screen, model)
}

fn plan(operation: OperationId, code: ConsequenceCode, count: u32) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: vec![Consequence { code, count }],
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("a".repeat(64)),
    }
}

fn preview_relocation(
    screen: &mut Screen,
    model: &mut Model,
    reply: std::result::Result<Reply, Failure>,
) {
    screen.enter(
        model,
        &text(screen, "files.relocate.target"),
        "/synthetic/elsewhere",
    );
    screen.press(model, &text(screen, "files.relocate.preview"));
    let (tag, request) = one_request(screen);
    let Request::PlanRelocation { target, .. } = request else {
        panic!("not a plan: {request:?}");
    };
    assert_eq!(target.path(), std::path::Path::new("/synthetic/elsewhere"));
    model.apply(tag, reply);
    screen.settle(model);
}

#[test]
fn fr_file_04_v76_the_owner_who_asked_to_relocate_lands_on_the_relocation_page() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    model.open_relocation();
    assert!(model.relocation_asked);
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.relocate.title")));
    assert!(shown.shows(SYNTHETIC_ROOT), "the current path");
    assert!(!model.relocation_asked, "the request is answered once");
}

#[test]
fn fr_file_04_v76_a_blocked_plan_disables_the_start() {
    for language in LANGUAGES {
        let (mut screen, mut model) = relocation(language);
        let blocked = Failure::from(BackendError::PathCaseCollision);
        preview_relocation(&mut screen, &mut model, Err(blocked));
        let shown = screen.settle(&mut model);

        assert!(shown.shows(&text(&screen, "files.relocate.blocked")));
        assert!(shown.shows(blocked.message(crate::i18n::catalog(language))));
        assert!(!model.relocation_can_start());
        assert!(requests(&mut screen).is_empty());
    }
}

#[test]
fn fr_file_04_v76_a_clean_plan_runs_with_its_token_and_cleanup_is_a_separate_step() {
    let (mut screen, mut model) = relocation(Language::En);
    let planned = plan(OperationId::RelocationRun, ConsequenceCode::FilesCopied, 3);
    let token = planned.token.clone();
    preview_relocation(&mut screen, &mut model, Ok(Reply::RelocationPlan(planned)));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.relocate.valid")));
    assert!(shown.shows(&text(&screen, "files.relocate.rollback")));
    assert!(model.relocation_can_start());

    screen.press(&mut model, &text(&screen, "files.relocate.start"));
    assert!(requests(&mut screen).is_empty(), "a confirmation first");
    screen.press(&mut model, &text(&screen, "files.relocate.accept"));
    let (tag, request) = one_request(&mut screen);
    let Request::Relocate { token: sent, .. } = request else {
        panic!("not a relocation: {request:?}");
    };
    assert_eq!(sent, token);

    let report = FsOperationReport {
        id: FsOperationId(id(7)),
        kind: FsOperationKind::Relocate,
        state: FsOperationState::Done,
        total_steps: 4,
        done_steps: 4,
    };
    model.apply(tag, Ok(Reply::Relocated(report)));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.cleanup.title")));
    // The new root is read again; nothing is cleaned up by itself.
    let queued = requests(&mut screen);
    assert!(
        queued
            .iter()
            .all(|(_, request)| matches!(request, Request::Settings)),
        "{queued:?}"
    );

    screen.press(&mut model, &text(&screen, "files.cleanup.preview"));
    let (tag, request) = one_request(&mut screen);
    assert!(matches!(request, Request::PlanCleanup(found) if found == FsOperationId(id(7))));
    let cleanup = plan(
        OperationId::RelocationCleanup,
        ConsequenceCode::FilesTrashed,
        3,
    );
    let cleanup_token = cleanup.token.clone();
    model.apply(tag, Ok(Reply::CleanupPlan(cleanup)));
    screen.settle(&mut model);
    screen.press(&mut model, &text(&screen, "files.cleanup.start"));
    screen.press(&mut model, &text(&screen, "files.cleanup.accept"));
    let (_, request) = one_request(&mut screen);
    let Request::Cleanup { operation, token } = request else {
        panic!("not a cleanup: {request:?}");
    };
    assert_eq!((operation, token), (FsOperationId(id(7)), cleanup_token));
}

#[test]
fn fr_file_07_v76_a_rolled_back_relocation_is_reported_and_offers_no_cleanup() {
    let (mut screen, mut model) = relocation(Language::En);
    let planned = plan(OperationId::RelocationRun, ConsequenceCode::FilesCopied, 3);
    preview_relocation(&mut screen, &mut model, Ok(Reply::RelocationPlan(planned)));
    screen.press(&mut model, &text(&screen, "files.relocate.start"));
    screen.press(&mut model, &text(&screen, "files.relocate.accept"));
    let (tag, _) = one_request(&mut screen);
    let report = FsOperationReport {
        id: FsOperationId(id(7)),
        kind: FsOperationKind::Relocate,
        state: FsOperationState::RolledBack,
        total_steps: 4,
        done_steps: 1,
    };
    model.apply(tag, Ok(Reply::Relocated(report)));
    let shown = screen.settle(&mut model);

    assert!(shown.shows("rolled back"));
    assert!(!shown.shows(&text(&screen, "files.cleanup.title")));
}

#[test]
fn fr_file_07_v76_renaming_existing_folders_previews_then_runs_with_the_token() {
    let (mut screen, mut model) = relocation(Language::En);
    screen.enter(
        &mut model,
        &text(&screen, "files.rename.pattern"),
        "{code} {name}",
    );
    screen.press(&mut model, &text(&screen, "files.rename.preview"));
    let (tag, request) = one_request(&mut screen);
    let Request::PlanRename { rename, .. } = request else {
        panic!("not a plan: {request:?}");
    };
    assert_eq!(rename.kind, FolderKind::Client);
    assert!(rename.name_pattern.contains("{code} {name}"));
    let planned = plan(
        OperationId::FoldersBulkRename,
        ConsequenceCode::FoldersRenamed,
        5,
    );
    let token = planned.token.clone();
    model.apply(tag, Ok(Reply::RenamePlan(planned)));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&text(&screen, "files.rename.valid")));

    screen.press(&mut model, &text(&screen, "files.rename.start"));
    screen.press(&mut model, &text(&screen, "files.rename.accept"));
    let (_, request) = one_request(&mut screen);
    let Request::Rename { token: sent, .. } = request else {
        panic!("not a rename: {request:?}");
    };
    assert_eq!(sent, token);
}

#[test]
fn fr_file_07_v76_an_interrupted_operation_offers_recovery() {
    let (mut screen, mut model) = relocation(Language::En);
    screen.enter(
        &mut model,
        &text(&screen, "files.relocate.target"),
        "/synthetic/elsewhere",
    );
    screen.press(&mut model, &text(&screen, "files.relocate.preview"));
    let (tag, _) = one_request(&mut screen);
    model.apply(tag, Err(Failure::from(BackendError::FsOperationPending)));
    screen.settle(&mut model);

    screen.press(&mut model, &text(&screen, "files.recover.action"));
    let (_, request) = one_request(&mut screen);
    assert!(matches!(request, Request::Recover), "{request:?}");
}

#[test]
fn fr_file_01_a_new_epoch_drops_what_was_read_and_a_stale_reply_changes_nothing() {
    let (mut screen, mut model) = ready(Language::En, vec![managed(1, "brief.docx")]);
    model.invalidate();
    // The old page is gone; the module reads again.
    screen.settle(&mut model);
    let queued = requests(&mut screen);
    assert!(
        queued
            .iter()
            .any(|(_, request)| matches!(request, Request::Settings)),
        "{queued:?}"
    );
    let stale = crate::worker::Tags::default().next("files_list");
    model.apply(
        stale,
        Ok(Reply::List(Page {
            rows: vec![managed(5, "old.pdf")],
            next: None,
            total: None,
        })),
    );
    let shown = screen.settle(&mut model);
    assert!(!shown.shows("old.pdf"));
}

#[test]
fn fr_file_08_v127_a_new_file_is_associated_only_when_the_owner_asks() {
    for language in LANGUAGES {
        let mut found = report(&[], &[]);
        found.new.push(FoundFile {
            relative_path: "Jobs/J-1042/notes.txt".to_owned(),
            record: Some(record()),
        });
        found.new.push(FoundFile {
            relative_path: "Jobs/J-1042/stray.bin".to_owned(),
            record: None,
        });
        let (mut screen, mut model) = ready(language, Vec::new());
        model.rescanned(Ok(found));
        let mut queued = open_reconcile(&mut screen, &mut model);
        incidents(&mut model, &mut queued, Vec::new());
        assert!(
            queued.is_empty(),
            "a new file needs no entry read: {queued:?}"
        );
        let shown = screen.settle(&mut model);
        assert!(shown.shows("Jobs/J-1042/notes.txt"));
        assert!(shown.shows(&text(&screen, "files.reconcile.new_unassigned")));

        screen.press(&mut model, &text(&screen, "files.reconcile.adopt"));
        let (tag, request) = one_request(&mut screen);
        let Request::Reconcile(resolutions) = request else {
            panic!("not a resolution: {request:?}");
        };
        assert!(matches!(
            resolutions.as_slice(),
            [FileResolution::Adopt { found, record: target }]
                if found == "Jobs/J-1042/notes.txt" && *target == record()
        ));
        let done = ReconcileReport {
            applied: 1,
            refused: Vec::new(),
        };
        model.apply(tag, Ok(Reply::Reconciled(done)));
        let shown = screen.settle(&mut model);
        assert!(
            !shown.shows("Jobs/J-1042/notes.txt"),
            "the answered finding goes"
        );
        assert!(shown.shows("Jobs/J-1042/stray.bin"));
    }
}

#[test]
fn fr_file_08_v127_a_refused_resolution_keeps_the_finding_and_says_so() {
    let missing = linked(2, "reference.pdf", FileState::Missing);
    let (mut screen, mut model) = reconcile(Language::En, report(&[2], &[]), vec![missing]);
    screen.press(&mut model, &text(&screen, "files.reconcile.keep_missing"));
    let (tag, _) = one_request(&mut screen);
    let refused = ReconcileReport {
        applied: 0,
        refused: vec![entry(2)],
    };
    model.apply(tag, Ok(Reply::Reconciled(refused)));
    let shown = screen.settle(&mut model);

    assert!(shown.shows(&text(&screen, "files.reconcile.refused")));
    assert!(shown.shows("reference.pdf"));
}

#[test]
fn fr_file_08_v127_a_modified_file_informs_and_offers_no_action() {
    let mut found = report(&[], &[]);
    found.modified.push(entry(1));
    let (mut screen, mut model) = reconcile(Language::En, found, vec![managed(1, "brief.docx")]);
    let shown = screen.settle(&mut model);

    assert!(shown.shows(&text(&screen, "files.reconcile.modified_note")));
    assert!(shown.shows("brief.docx"));
    assert!(!shown.shows(&text(&screen, "files.reconcile.keep_missing")));
}

#[test]
fn fr_file_08_v127_a_failed_start_up_scan_is_shown_and_is_not_an_empty_report() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    let failure = Failure::from(BackendError::BusinessRootUnavailable);
    model.rescanned(Err(failure));
    let mut queued = open_reconcile(&mut screen, &mut model);
    incidents(&mut model, &mut queued, Vec::new());
    let shown = screen.settle(&mut model);

    assert!(shown.shows(failure.message(crate::i18n::catalog(Language::En))));
    assert!(!shown.shows(&text(&screen, "files.reconcile.nothing")));
}

#[test]
fn fr_i18n_04_the_files_fragment_has_the_same_contexts_in_italian_and_english() {
    use crate::i18n::po;
    let english = include_str!("../../../../../locales/en/LC_MESSAGES/fragments/files.po");
    let italian = include_str!("../../../../../locales/it/LC_MESSAGES/fragments/files.po");
    let contexts = |source: &str| -> Vec<String> {
        po::parse(source)
            .expect("a catalog")
            .into_iter()
            .filter_map(|entry| entry.context)
            .collect()
    };
    let (english_contexts, italian_contexts) = (contexts(english), contexts(italian));
    assert_eq!(english_contexts, italian_contexts);
    assert!(english_contexts.len() > 60, "{}", english_contexts.len());
    for entry in po::parse(italian).expect("a catalog") {
        assert!(
            entry.translations.iter().all(|form| !form.is_empty()),
            "{:?}",
            entry.context
        );
    }
}

#[test]
fn refreshing_the_root_reads_it_and_the_first_page_again() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    model.refresh_root();
    screen.settle(&mut model);
    let queued = requests(&mut screen);
    let asked = |wanted: fn(&Request) -> bool| queued.iter().any(|(_, request)| wanted(request));
    assert!(
        asked(|request| matches!(request, Request::Settings)),
        "{queued:?}"
    );
    assert!(
        asked(|request| matches!(request, Request::List(_))),
        "{queued:?}"
    );
}

#[test]
fn refreshing_the_root_keeps_the_form_and_a_pending_write() {
    let (mut screen, mut model) = open_form(Language::En);
    screen.press(&mut model, &text(&screen, "files.add.submit"));
    let (write, request) = one_request(&mut screen);
    assert!(matches!(request, Request::Associate(_)), "{request:?}");
    assert!(model.is_saving());

    model.refresh_root();
    screen.settle(&mut model);

    assert!(model.form.is_some(), "the form stays open");
    assert!(model.is_saving(), "the write is not marked failed");
    let result = AssociateResult {
        applied: Vec::new(),
        conflicts: Vec::new(),
    };
    model.apply(write, Ok(Reply::Associated(result)));
    assert!(!model.is_saving(), "the write completed with its result");
}

// --- the fixed commit bar (FR-17, FR-18, NFR-08) ----------------------------------

/// A headless window of a given size that lays the page out as the shell does:
/// inside a scroll area only for `PageLayout::ShellScroll`.
struct Window {
    ctx: egui::Context,
    tags: crate::worker::Tags,
    commands: Vec<Command>,
    size: egui::Vec2,
}

/// The accessible names with their bounds, and the focused name.
struct Shot {
    focused: String,
    bounds: Vec<(String, egui::Rect)>,
}

impl Shot {
    /// The bounds of the control with exactly this name.
    fn rect(&self, name: &str) -> egui::Rect {
        let found = self.bounds.iter().find(|(found, _)| found == name);
        found.map(|(_, rect)| *rect).unwrap_or_else(|| {
            let names: Vec<_> = self.bounds.iter().map(|(name, _)| name).collect();
            panic!("no control named {name:?} in {names:?}")
        })
    }
}

fn accessible_name(update: &egui::accesskit::TreeUpdate, node: &egui::accesskit::Node) -> String {
    let labelled = node.labelled_by().iter().find_map(|id| {
        let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
        label.label().or_else(|| label.value())
    });
    let own = node.label().or_else(|| node.value());
    labelled.or(own).unwrap_or_default().to_owned()
}

impl Window {
    fn new(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            tags: crate::worker::Tags::default(),
            commands: Vec::new(),
            size: egui::vec2(width, height),
        }
    }

    fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Shot {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size);
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let (tags, commands) = (&mut self.tags, &mut self.commands);
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let layout = feature.page_layout();
                let mut cx = crate::features::Context::new(Language::En, tags, commands);
                match layout {
                    crate::features::PageLayout::ShellScroll => {
                        let area = egui::ScrollArea::vertical();
                        crate::widgets::scroll::show(ui, area, |ui| feature.show(ui, &mut cx));
                    }
                    crate::features::PageLayout::OwnScroll => feature.show(ui, &mut cx),
                }
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
        let bounds = update.nodes.iter().filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            let rect = egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            );
            Some((accessible_name(&update, node), rect))
        });
        Shot {
            focused: focused.map_or_else(String::new, |(_, node)| accessible_name(&update, node)),
            bounds: bounds.collect(),
        }
    }

    fn settle(&mut self, feature: &mut impl Feature) -> Shot {
        for _ in 0..3 {
            self.frame(feature, Vec::new());
        }
        self.frame(feature, Vec::new())
    }

    /// Turns the wheel over the page by `delta` points (negative: towards the
    /// end) and lets the scrolling finish.
    fn wheel(&mut self, feature: &mut impl Feature, delta: f32) -> Shot {
        let over = egui::pos2(self.size.x / 2.0, self.size.y / 3.0);
        let turn = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(feature, vec![egui::Event::PointerMoved(over), turn]);
        for _ in 0..60 {
            self.frame(feature, Vec::new());
        }
        self.settle(feature)
    }

    fn tab(&mut self, feature: &mut impl Feature) -> Shot {
        let key = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(feature, vec![key]);
        // Scrolling to the focus is animated.
        for _ in 0..30 {
            self.frame(feature, Vec::new());
        }
        self.settle(feature)
    }

    /// The names that Tab visits, from the first stop until it comes round.
    fn tab_order(&mut self, feature: &mut impl Feature) -> Vec<String> {
        let mut order = vec![self.settle(feature).focused];
        for _ in 0..60 {
            let next = self.tab(feature).focused;
            if order.last() == Some(&next) {
                continue;
            }
            if !next.is_empty() && order.contains(&next) {
                break;
            }
            order.push(next);
        }
        order
    }
}

const WINDOWS: [(f32, f32); 2] = [(900.0, 640.0), (1440.0, 900.0)];
/// Room that the focus outline takes around a control.
const OUTLINE: f32 = 3.0;

fn many_conflicts() -> Vec<FileConflictView> {
    (0..40)
        .map(|n| FileConflictView {
            source_name: format!("source-{n}.pdf"),
            target: format!("Jobs/J-1042/source-{n}.pdf"),
        })
        .collect()
}

/// The association with a path typed and a long list of names that exist, so that
/// the page is taller than any window of the tests.
fn tall_form() -> Model {
    let (mut screen, mut model) = open_form(Language::En);
    screen.press(&mut model, &text(&screen, "files.add.submit"));
    let (tag, _) = one_request(&mut screen);
    let result = AssociateResult {
        applied: Vec::new(),
        conflicts: many_conflicts(),
    };
    model.apply(tag, Ok(Reply::Associated(result)));
    model
}

#[test]
fn fr_file_02_the_association_is_drawn_in_its_own_scroll_and_closing_it_gives_the_page_back() {
    let (mut screen, mut model) = ready(Language::En, Vec::new());
    assert_eq!(model.page_layout(), PageLayout::ShellScroll);

    model.add_files_for(record());
    screen.settle(&mut model);
    assert_eq!(model.page_layout(), PageLayout::OwnScroll);

    model.close_editor();
    assert_eq!(model.page_layout(), PageLayout::ShellScroll);
}

#[test]
fn nfr_08_the_association_actions_stay_inside_the_window_at_every_scroll_position() {
    let submit = Screen::new(Language::En).tr("files.add.submit");
    let cancel = Screen::new(Language::En).tr("shell.commit.cancel");
    for (width, height) in WINDOWS {
        let mut model = tall_form();
        let mut window = Window::new(width, height);
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, window.size);
        window.settle(&mut model);
        let mut tops = Vec::new();
        for delta in [0.0, -400.0, -100_000.0] {
            let shown = window.wheel(&mut model, delta);
            for name in [&submit, &cancel] {
                let rect = shown.rect(name);
                assert!(
                    viewport.contains_rect(rect),
                    "{name} at {rect:?} outside {viewport:?} ({width}x{height}, wheel {delta})"
                );
            }
            tops.push(shown.rect(&text_of_sources()).top());
        }
        assert!(
            tops[0] > tops[2],
            "the fields scrolled under the bar: {tops:?} ({width}x{height})"
        );
    }
}

fn text_of_sources() -> String {
    let texts = crate::i18n::catalog(Language::En);
    texts.tr_args(
        "shell.field.required",
        &[("label", texts.tr("files.add.sources"))],
    )
}

#[test]
fn fr_file_02_tab_visits_the_fields_then_the_action_then_cancel() {
    let screen = Screen::new(Language::En);
    let (submit, cancel) = (
        screen.tr("files.add.submit"),
        screen.tr("shell.commit.cancel"),
    );
    let folder = screen.tr("files.adopt.folder");
    let mut model = tall_form();
    let mut window = Window::new(900.0, 640.0);

    let order = window.tab_order(&mut model);

    let at = |name: &String| order.iter().position(|found| found == name);
    let (folder, submit, cancel) = (at(&folder), at(&submit), at(&cancel));
    assert!(
        folder.is_some() && submit.is_some() && cancel.is_some(),
        "{order:?}"
    );
    assert!(folder < submit, "fields before the action: {order:?}");
    assert_eq!(
        cancel,
        submit.map(|n| n + 1),
        "Cancel right after: {order:?}"
    );
}

#[test]
fn fr_file_02_a_focused_low_field_and_its_outline_stay_above_the_bar() {
    let screen = Screen::new(Language::En);
    let (submit, folder) = (
        screen.tr("files.add.submit"),
        screen.tr("files.adopt.folder"),
    );
    for (width, height) in WINDOWS {
        let mut model = tall_form();
        let mut window = Window::new(width, height);
        let mut shown = window.settle(&mut model);
        for _ in 0..60 {
            if shown.focused == folder {
                break;
            }
            shown = window.tab(&mut model);
        }
        assert_eq!(shown.focused, folder, "{width}x{height}");
        let field = shown.rect(&folder).expand(OUTLINE);
        assert!(
            field.bottom() <= shown.rect(&submit).top(),
            "{field:?} reaches the bar ({width}x{height})"
        );
        assert!(field.top() >= 0.0, "{field:?} above the window");
    }
}

#[test]
fn fr_file_02_closing_and_reopening_the_form_does_not_fail_a_write_in_flight() {
    let (mut screen, mut model) = open_form(Language::En);
    screen.press(&mut model, &text(&screen, "files.add.submit"));
    let (write, _) = one_request(&mut screen);
    assert!(model.is_saving());

    model.close_editor();
    model.add_files_for(record());
    screen.settle(&mut model);
    let result = AssociateResult {
        applied: Vec::new(),
        conflicts: Vec::new(),
    };
    model.apply(write, Ok(Reply::Associated(result)));
    let shown = screen.settle(&mut model);

    assert!(!model.is_saving());
    let failure = Failure::BackendUnavailable.message(crate::i18n::catalog(Language::En));
    assert!(!shown.shows(failure), "no write was marked failed");
}

/// FR-27 and FR-28 (OQ-03): what ends, removes or overwrites is destructive;
/// moving a file is not.
mod roles {
    use super::*;
    use crate::widgets::grid::view_bar::role_probe::{
        THEMES, assert_destructive, assert_not_destructive, drawn, key,
    };

    fn painted(
        screen: &mut Screen,
        model: &mut Model,
        dark: bool,
    ) -> Vec<egui::epaint::ClippedShape> {
        let (language, tags, mut commands) = (screen.language, &mut screen.tags, Vec::new());
        drawn(dark, |ui| {
            let mut cx = crate::features::Context::new(language, tags, &mut commands);
            model.show(ui, &mut cx);
        })
    }

    /// Cancel has the focus, and neither Enter nor Escape sends a write.
    fn assert_safe_dialog(screen: &mut Screen, model: &mut Model) {
        assert_eq!(
            screen.settle(model).focused,
            text(screen, "policy.confirm.cancel")
        );
        for pressed in [egui::Key::Enter, egui::Key::Escape] {
            screen.frame(model, vec![key(pressed)]);
            screen.settle(model);
        }
        assert!(requests(screen).is_empty(), "no write without an accept");
    }

    #[test]
    fn removing_a_reference_and_deleting_are_destructive_buttons() {
        for dark in THEMES {
            let rows = vec![managed(1, "brief.docx")];
            let (mut screen, mut model) = ready(Language::En, rows);
            select(&mut screen, &mut model, view_of(managed(1, "brief.docx")));
            let shapes = painted(&mut screen, &mut model, dark);
            for destructive in ["files.action.remove_reference", "files.action.delete"] {
                assert_destructive(&shapes, dark, &text(&screen, destructive));
            }
            assert_not_destructive(&shapes, dark, &text(&screen, "files.action.open"));
        }
    }

    #[test]
    fn the_removal_and_deletion_dialogs_accept_destructively_and_write_nothing_alone() {
        for dark in THEMES {
            for (button, accept) in [
                ("files.action.remove_reference", "files.remove.accept"),
                ("files.action.delete", "files.delete.accept"),
            ] {
                let (mut screen, mut model) = ready(Language::En, vec![managed(1, "brief.docx")]);
                select(&mut screen, &mut model, view_of(managed(1, "brief.docx")));
                screen.press(&mut model, &text(&screen, button));
                let shapes = painted(&mut screen, &mut model, dark);
                assert_destructive(&shapes, dark, &text(&screen, accept));
                assert_safe_dialog(&mut screen, &mut model);
            }
        }
    }

    #[test]
    fn replacing_on_conflict_is_destructive_and_keeping_both_or_skipping_is_not() {
        for dark in THEMES {
            let (mut screen, mut model, _) = conflicted(Language::En);
            let shapes = painted(&mut screen, &mut model, dark);
            assert_destructive(&shapes, dark, &text(&screen, "files.conflict.replace"));
            for neutral in ["files.conflict.keep_both", "files.conflict.skip"] {
                assert_not_destructive(&shapes, dark, &text(&screen, neutral));
            }
        }
    }

    #[test]
    fn the_replace_dialog_accepts_destructively_and_writes_nothing_alone() {
        for dark in THEMES {
            let (mut screen, mut model, _) = conflicted(Language::En);
            screen.press(&mut model, &text(&screen, "files.conflict.replace"));
            let shapes = painted(&mut screen, &mut model, dark);
            assert_destructive(&shapes, dark, &text(&screen, "files.replace.accept"));
            assert_safe_dialog(&mut screen, &mut model);
        }
    }

    #[test]
    fn the_move_dialog_is_not_destructive() {
        for dark in THEMES {
            let (mut screen, mut model) = open_form(Language::En);
            screen.press(&mut model, &text(&screen, "files.add.mode.move"));
            screen.press(&mut model, &text(&screen, "files.add.submit"));
            let shapes = painted(&mut screen, &mut model, dark);
            assert_not_destructive(&shapes, dark, &text(&screen, "files.add.move_accept"));
            assert_safe_dialog(&mut screen, &mut model);
        }
    }
}
