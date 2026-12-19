//! The calls of the files module, run against the scripted backend: what is
//! sent, with which confirmation, and what a contract breach becomes.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::worker::{Reply, Request, handle};
use crate::messages::Failure;

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn entry(n: u8) -> FileEntryId {
    FileEntryId(id(n))
}

fn row(n: u8, name: &str) -> FileEntryRow {
    FileEntryRow {
        id: entry(n),
        record: RecordRef {
            kind: RecordKind::Job,
            id: id(1),
            code: Some("J-1042".to_owned()),
            number: None,
        },
        mode: FileMode::Managed,
        state: FileState::Present,
        ownership: FileOwnership::Managed,
        name: name.to_owned(),
        relative_path: Some(format!("Jobs/{name}")),
        revision: 3,
    }
}

fn view(n: u8, name: &str) -> FileEntryView {
    FileEntryView {
        row: row(n, name),
        versions: Vec::new(),
        protected: false,
        include_content: false,
        external_path_display: None,
    }
}

fn plan(operation: OperationId, code: ConsequenceCode) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: vec![Consequence { code, count: 2 }],
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("b".repeat(64)),
    }
}

fn key() -> IdempotencyKey {
    IdempotencyKey("files-test".to_owned())
}

fn arguments(backend: &MockBackend, method: &str) -> String {
    let calls = backend.calls();
    let call = calls
        .iter()
        .find(|call| call.method == method)
        .unwrap_or_else(|| panic!("{method} was not called: {calls:?}"));
    call.arguments.clone()
}

#[test]
fn fr_file_06_a_deletion_carries_the_owner_and_the_permanent_choice_only_when_given() {
    for permanent in [None, Some(UserConfirmed::by_owner())] {
        let backend = MockBackend::new();
        let report = DeleteReport {
            entry: entry(1),
            trashed: permanent.is_none(),
        };
        backend.queue("file_delete", Ok(Outcome::Applied(report)));
        let request = Request::Delete {
            id: entry(1),
            revision: 3,
            confirmed: UserConfirmed::by_owner(),
            permanent,
        };

        let reply = handle(&backend, request).map_err(|failure| format!("{failure:?}"));

        assert!(matches!(reply, Ok(Reply::Deleted(found)) if found.entry == entry(1)));
        let sent = arguments(&backend, "file_delete");
        assert!(sent.contains("Owner"), "{sent}");
        assert_eq!(sent.contains("Some("), permanent.is_some(), "{sent}");
    }
}

#[test]
fn fr_file_06_a_refused_permanent_deletion_comes_back_as_the_refusal() {
    let backend = MockBackend::new();
    backend.queue::<Outcome<DeleteReport>>(
        "file_delete",
        Err(BackendError::PermanentDeleteNotConfirmed),
    );
    let request = Request::Delete {
        id: entry(1),
        revision: 3,
        confirmed: UserConfirmed::by_owner(),
        permanent: None,
    };

    let reply = handle(&backend, request);

    assert!(matches!(
        reply,
        Err(Failure::Backend(BackendError::PermanentDeleteNotConfirmed))
    ));
}

#[test]
fn fr_file_08_a_rescan_receives_the_cancel_token_of_the_window() {
    let backend = MockBackend::new();
    let report = RescanReport {
        new: Vec::new(),
        modified: Vec::new(),
        missing: Vec::new(),
        moved: Vec::new(),
    };
    backend.queue("files_rescan", Ok(report));
    let cancel = CancelToken::default();
    cancel.cancel();

    let reply = handle(&backend, Request::Rescan { cancel });

    assert!(matches!(reply, Ok(Reply::Rescanned(_))));
    let sent = arguments(&backend, "files_rescan");
    assert!(sent.contains("All") && sent.contains("true"), "{sent}");
}

#[test]
fn fr_file_08_the_names_of_a_report_are_read_and_a_vanished_entry_is_skipped() {
    let backend = MockBackend::new();
    backend.queue("file_get", Ok(view(1, "brief.docx")));
    backend.queue::<FileEntryView>("file_get", Err(BackendError::NotFound));
    backend.queue("file_get", Ok(view(3, "notes.txt")));

    let reply = handle(
        &backend,
        Request::Entries(vec![entry(1), entry(2), entry(3)]),
    );

    let Ok(Reply::Entries(rows)) = reply else {
        panic!("not the entries");
    };
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["brief.docx", "notes.txt"]);
}

#[test]
fn fr_file_08_the_names_read_for_a_report_are_bounded() {
    let backend = MockBackend::new();
    let many: Vec<FileEntryId> = (0..250).map(|n| entry(n % 250)).collect();
    for _ in 0..250 {
        backend.queue("file_get", Ok(view(1, "brief.docx")));
    }

    let reply = handle(&backend, Request::Entries(many));

    assert!(matches!(reply, Ok(Reply::Entries(rows)) if rows.len() == super::worker::MAX_ENTRIES));
    assert_eq!(backend.calls().len(), super::worker::MAX_ENTRIES);
}

#[test]
fn fr_file_10_an_open_incident_comes_with_the_entry_it_is_about() {
    let backend = MockBackend::new();
    let incident = IncidentView {
        id: IncidentId(id(9)),
        subject: IncidentSubject::FileEntry(entry(4)),
        expected_sha256: "cd".repeat(32),
        observed_sha256: None,
        detected_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        resolved_at: None,
        recovery: RecoveryRoute::RestoreWorkingCopy,
    };
    let blob = IncidentView {
        subject: IncidentSubject::Blob,
        id: IncidentId(id(10)),
        ..incident.clone()
    };
    backend.queue(
        "file_incidents",
        Ok(Page {
            rows: vec![incident, blob],
            next: None,
            total: None,
        }),
    );
    backend.queue("file_get", Ok(view(4, "INV-2026-042.pdf")));

    let reply = handle(&backend, Request::Incidents);

    let Ok(Reply::Incidents { rows, more }) = reply else {
        panic!("not the incidents");
    };
    assert!(!more);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].entry.as_ref().map(|row| row.id), Some(entry(4)));
    assert!(rows[1].entry.is_none(), "a blob has no entry");
    assert!(arguments(&backend, "file_incidents").contains("open_only: true"));
}

#[test]
fn fr_file_04_a_plan_is_a_dry_run_and_a_run_applies_the_confirmed_token() {
    let backend = MockBackend::new();
    let shown = plan(OperationId::RelocationRun, ConsequenceCode::FilesCopied);
    backend.queue(
        "relocation_run",
        Ok(Outcome::<FsOperationReport>::Planned(shown.clone())),
    );
    let target = UserChosenPath::new("/synthetic/elsewhere".into());

    let planned = handle(
        &backend,
        Request::PlanRelocation {
            target: target.clone(),
            key: key(),
        },
    );

    assert!(matches!(planned, Ok(Reply::RelocationPlan(found)) if found == shown));
    assert!(arguments(&backend, "relocation_run").contains("DryRun"));

    let report = FsOperationReport {
        id: FsOperationId(id(7)),
        kind: FsOperationKind::Relocate,
        state: FsOperationState::Done,
        total_steps: 2,
        done_steps: 2,
    };
    backend.queue("relocation_run", Ok(Outcome::Applied(report)));
    let run = Request::Relocate {
        target,
        token: shown.token.clone(),
        key: key(),
        cancel: CancelToken::default(),
    };

    let applied = handle(&backend, run);

    assert!(matches!(applied, Ok(Reply::Relocated(done)) if done.done_steps == 2));
    let calls = backend.calls();
    assert!(calls[1].arguments.contains("Confirm"), "{calls:?}");
    assert!(calls[1].arguments.contains(&"b".repeat(64)), "{calls:?}");
}

#[test]
fn fr_file_04_a_plan_that_applied_something_is_not_believed() {
    let backend = MockBackend::new();
    let report = FsOperationReport {
        id: FsOperationId(id(7)),
        kind: FsOperationKind::Relocate,
        state: FsOperationState::Done,
        total_steps: 2,
        done_steps: 2,
    };
    backend.queue("relocation_run", Ok(Outcome::Applied(report)));
    let target = UserChosenPath::new("/synthetic/elsewhere".into());

    let reply = handle(&backend, Request::PlanRelocation { target, key: key() });

    assert!(matches!(reply, Err(Failure::BackendUnavailable)));
}

#[test]
fn fr_file_07_a_cleanup_is_planned_then_confirmed_with_the_token() {
    let backend = MockBackend::new();
    let shown = plan(
        OperationId::RelocationCleanup,
        ConsequenceCode::FilesTrashed,
    );
    backend.queue(
        "relocation_cleanup",
        Ok(Outcome::<CleanupReport>::Planned(shown.clone())),
    );
    backend.queue(
        "relocation_cleanup",
        Ok(Outcome::Applied(CleanupReport {
            removed: 2,
            kept: 0,
        })),
    );

    let planned = handle(&backend, Request::PlanCleanup(FsOperationId(id(7))));
    let cleaned = handle(
        &backend,
        Request::Cleanup {
            operation: FsOperationId(id(7)),
            token: shown.token,
        },
    );

    assert!(matches!(planned, Ok(Reply::CleanupPlan(_))));
    assert!(matches!(cleaned, Ok(Reply::CleanedUp(report)) if report.removed == 2));
    let calls = backend.calls();
    assert!(calls[0].arguments.contains("DryRun"));
    assert!(calls[1].arguments.contains("Confirm"));
}

#[test]
fn fr_file_03_an_association_and_an_adoption_are_passed_as_asked() {
    let backend = MockBackend::new();
    let result = AssociateResult {
        applied: Vec::new(),
        conflicts: Vec::new(),
    };
    backend.queue("files_associate", Ok(result));
    let record = RecordRef {
        kind: RecordKind::Job,
        id: id(1),
        code: None,
        number: None,
    };
    let associate = Associate {
        record: record.clone(),
        sources: vec![UserChosenPath::new("/external/a.pdf".into())],
        mode: AssociateMode::Copy,
        include_content: false,
        subfolder: None,
        on_conflict: Some(ConflictResolution::Skip),
    };

    let reply = handle(&backend, Request::Associate(associate));

    assert!(matches!(reply, Ok(Reply::Associated(_))));
    assert!(arguments(&backend, "files_associate").contains("Skip"));
    let folder = RecordFolderView {
        record: record.clone(),
        mode: Some(FileMode::Linked),
        relative_path: None,
        external_path_display: Some("/external/Client files".to_owned()),
        revision: Some(1),
    };
    backend.queue("folder_adopt", Ok(folder));
    let adopt = Request::Adopt {
        record,
        folder: UserChosenPath::new("/external/Client files".into()),
    };

    let adopted = handle(&backend, adopt);

    assert!(matches!(adopted, Ok(Reply::Adopted(_))));
}
