use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use wl_application::{
    calendar::{NotifyOutcome, ReminderNotifier, ReminderRecord, StoredReminder},
    files::DesktopPort,
};
use wl_backend_api::{DesktopOutcome, DesktopUnavailable, Result};
use wl_backend_api::{RecordKind, RecordRef, ReminderId, ReminderState};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{Desktop, Shell};

/// Records what the OS would be given and answers with one outcome.
pub(crate) struct FakeShell {
    pub outcome: DesktopOutcome,
    pub calls: Arc<Mutex<Vec<(&'static str, PathBuf)>>>,
    /// (id, title, body) of each notification asked for.
    pub notices: Arc<Mutex<Vec<(String, String, String)>>>,
}

impl FakeShell {
    pub fn answering(outcome: DesktopOutcome) -> Self {
        Self {
            outcome,
            calls: Arc::default(),
            notices: Arc::default(),
        }
    }

    fn record(&self, action: &'static str, path: &Path) -> Result<DesktopOutcome> {
        self.calls
            .lock()
            .unwrap()
            .push((action, path.to_path_buf()));
        Ok(self.outcome)
    }
}

impl Shell for FakeShell {
    fn open(&self, path: &Path) -> Result<DesktopOutcome> {
        self.record("open", path)
    }
    fn print(&self, path: &Path) -> Result<DesktopOutcome> {
        self.record("print", path)
    }
    fn trash(&self, path: &Path) -> Result<DesktopOutcome> {
        self.record("trash", path)
    }
    fn reveal(&self, path: &Path) -> Result<DesktopOutcome> {
        self.record("reveal", path)
    }
    fn choose_file(&self) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    fn choose_folder(&self) -> Result<Option<PathBuf>> {
        Ok(Some(PathBuf::from("/chosen")))
    }
    fn notify(&self, id: &str, title: &str, body: &str) -> Result<DesktopOutcome> {
        self.notices
            .lock()
            .unwrap()
            .push((id.to_owned(), title.to_owned(), body.to_owned()));
        Ok(self.outcome)
    }
}

#[test]
fn fr_tpl_18_open_passes_copy_not_blob() {
    let dataset = tempfile::tempdir().unwrap();
    let blob = dataset.path().join("files/ab/abc");
    fs::create_dir_all(blob.parent().unwrap()).unwrap();
    fs::write(&blob, b"%PDF-stored").unwrap();
    let shell = FakeShell::answering(DesktopOutcome::Done);
    let calls = shell.calls.clone();
    let desktop = Desktop::with_shell(dataset.path().join("outbox"), shell);

    let copy = desktop
        .viewer_copy("Fattura 1.pdf", &fs::read(&blob).unwrap())
        .unwrap();
    assert_eq!(desktop.open(&copy), Ok(DesktopOutcome::Done));
    assert_eq!(desktop.print(&copy), Ok(DesktopOutcome::Done));

    assert!(copy.starts_with(dataset.path().join("outbox")));
    assert_eq!(copy.file_name().unwrap(), "Fattura 1.pdf");
    assert_eq!(fs::read(&copy).unwrap(), b"%PDF-stored");
    assert!(fs::metadata(&copy).unwrap().permissions().readonly());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&copy), 0o400);
        assert_eq!(mode(copy.parent().unwrap()), 0o700);
    }
    assert_eq!(
        *calls.lock().unwrap(),
        [("open", copy.clone()), ("print", copy.clone())]
    );
    assert_eq!(fs::read(&blob).unwrap(), b"%PDF-stored");

    // A second copy of the same name does not replace the first.
    let second = desktop.viewer_copy("Fattura 1.pdf", b"other").unwrap();
    assert_ne!(second, copy);
    assert_eq!(fs::read(&copy).unwrap(), b"%PDF-stored");
}

#[test]
fn fr_tpl_18_viewer_copy_refuses_a_name_that_leaves_the_outbox() {
    let dataset = tempfile::tempdir().unwrap();
    let desktop = Desktop::with_shell(
        dataset.path().join("outbox"),
        FakeShell::answering(DesktopOutcome::Done),
    );

    for name in ["", "..", "../x.pdf", "a/b.pdf", "/etc/x"] {
        assert!(desktop.viewer_copy(name, b"x").is_err(), "{name:?}");
    }
    assert!(!dataset.path().join("outbox").exists());
}

#[test]
fn fr_tpl_18_only_documents_and_images_reach_the_shell() {
    let refused = DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler);
    let shell = FakeShell::answering(DesktopOutcome::Done);
    let calls = shell.calls.clone();
    let desktop = Desktop::with_shell("unused".into(), shell);

    for name in [
        "a.exe",
        "a.bat",
        "a.lnk",
        "a.hta",
        "a.pdf.exe",
        "a",
        "a.pdf.",
        "a.exe:b.pdf",
    ] {
        let path = Path::new("/synthetic").join(name);
        assert_eq!(desktop.open(&path), Ok(refused), "{name}");
        assert_eq!(desktop.print(&path), Ok(refused), "{name}");
    }
    assert!(calls.lock().unwrap().is_empty());

    for name in ["a.PDF", "b.Jpeg", "c.p7m", "d.xml"] {
        let path = Path::new("/synthetic").join(name);
        assert_eq!(desktop.open(&path), Ok(DesktopOutcome::Done), "{name}");
        assert_eq!(desktop.print(&path), Ok(DesktopOutcome::Done), "{name}");
    }
    assert_eq!(calls.lock().unwrap().len(), 8);
}

#[test]
fn fr_tpl_18_unavailable_handlers_are_typed_outcomes() {
    for reason in [
        DesktopUnavailable::NoHandler,
        DesktopUnavailable::PortalMissing,
        DesktopUnavailable::Cancelled,
    ] {
        let desktop = Desktop::with_shell(
            "unused".into(),
            FakeShell::answering(DesktopOutcome::Unavailable(reason)),
        );
        let path = Path::new("/synthetic.pdf");
        assert_eq!(desktop.open(path), Ok(DesktopOutcome::Unavailable(reason)));
        assert_eq!(desktop.print(path), Ok(DesktopOutcome::Unavailable(reason)));
        assert_eq!(
            desktop.reveal(path),
            Ok(DesktopOutcome::Unavailable(reason))
        );
        assert_eq!(desktop.choose_file(), Ok(None));
        assert_eq!(
            desktop.choose_folder().unwrap().unwrap().path(),
            Path::new("/chosen")
        );
    }
}

fn reminder(note: Option<&str>) -> StoredReminder {
    StoredReminder {
        id: ReminderId(RecordId::from_bytes([7; 16])),
        revision: 0,
        record: ReminderRecord {
            subject: RecordRef {
                kind: RecordKind::Job,
                id: RecordId::from_bytes([1; 16]),
                code: None,
                number: None,
            },
            due_at: UtcTimestamp::parse_rfc3339("2026-03-10T10:00:00.000Z").unwrap(),
            note: note.map(str::to_owned),
        },
        state: ReminderState::Pending,
        notified_at: None,
    }
}

#[test]
fn fr_other_05_notify_hands_the_note_to_the_shell() {
    let shell = FakeShell::answering(DesktopOutcome::Done);
    let notices = shell.notices.clone();
    let desktop = Desktop::with_shell("unused".into(), shell);

    assert_eq!(
        desktop.notify(&reminder(Some("Call the client"))),
        Ok(NotifyOutcome::Delivered)
    );
    assert_eq!(
        *notices.lock().unwrap(),
        [(
            RecordId::from_bytes([7; 16]).to_string(),
            "WordLegger".to_owned(),
            "Call the client".to_owned()
        )]
    );
    assert_eq!(
        desktop.notify(&reminder(None)),
        Ok(NotifyOutcome::Delivered)
    );
    assert_eq!(notices.lock().unwrap()[1].2, "");
}

#[test]
fn fr_other_05_notify_unavailable_is_an_outcome_not_an_error() {
    for reason in [
        DesktopUnavailable::PortalMissing,
        DesktopUnavailable::NoHandler,
    ] {
        let desktop = Desktop::with_shell(
            "unused".into(),
            FakeShell::answering(DesktopOutcome::Unavailable(reason)),
        );
        assert_eq!(
            desktop.notify(&reminder(Some("x"))),
            Ok(NotifyOutcome::Unavailable)
        );
    }
}

/// A shell that never overrides `notify`, as on Windows in M6 (OQ-30).
struct NoNotifications;

impl Shell for NoNotifications {
    fn open(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(DesktopOutcome::Done)
    }
    fn print(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(DesktopOutcome::Done)
    }
    fn trash(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(DesktopOutcome::Done)
    }
    fn reveal(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(DesktopOutcome::Done)
    }
    fn choose_file(&self) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    fn choose_folder(&self) -> Result<Option<PathBuf>> {
        Ok(None)
    }
}

#[test]
fn fr_other_05_a_shell_without_notifications_reports_unavailable() {
    let desktop = Desktop::with_shell("unused".into(), NoNotifications);
    assert_eq!(
        NoNotifications.notify("id", "t", "b"),
        Ok(DesktopOutcome::Unavailable(
            DesktopUnavailable::PortalMissing
        ))
    );
    assert_eq!(
        desktop.notify(&reminder(Some("x"))),
        Ok(NotifyOutcome::Unavailable)
    );
}
