//! Desktop facilities (AD-17). `Desktop` owns the viewer copies and hands every
//! OS action to a `Shell`, which tests replace. `NativeShell` uses the XDG
//! portals on Linux and the Win32 shell on Windows; no other system is wired.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use wl_application::{
    calendar::{NotifyOutcome, ReminderNotifier, StoredReminder},
    files::DesktopPort,
};
use wl_backend_api::{BackendError, DesktopOutcome, DesktopUnavailable, Result, UserChosenPath};
use wl_domain::{IdSource, files::RelPath};

use crate::{
    RandomIdSource,
    owner_only::{self, storage_error},
};

#[cfg(target_os = "linux")]
mod portal;
#[cfg(windows)]
mod windows;

/// What may be handed to a viewer or printer: documents and images. Anything
/// else could run when "opened".
const VIEWABLE: [&str; 23] = [
    "pdf", "txt", "md", "csv", "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "odt",
    "ods", "odp", "docx", "xlsx", "pptx", "rtf", "xml", "json", "eml", "p7m",
];

/// Judged by the name alone. A `:` would name an NTFS stream behind it.
fn is_viewable(path: &Path) -> bool {
    let has_stream = path
        .file_name()
        .is_none_or(|name| name.to_string_lossy().contains(':'));
    !has_stream
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|extension| {
                VIEWABLE
                    .iter()
                    .any(|viewable| viewable.eq_ignore_ascii_case(extension))
            })
}

const NOT_VIEWABLE: DesktopOutcome = DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler);

/// The raw OS actions. Choosers give `None` when the user cancels.
pub trait Shell: Send + Sync {
    fn open(&self, path: &Path) -> Result<DesktopOutcome>;
    fn print(&self, path: &Path) -> Result<DesktopOutcome>;
    /// Never deletes what it cannot trash.
    fn trash(&self, path: &Path) -> Result<DesktopOutcome>;
    fn reveal(&self, path: &Path) -> Result<DesktopOutcome>;
    fn choose_file(&self) -> Result<Option<PathBuf>>;
    fn choose_folder(&self) -> Result<Option<PathBuf>>;
    /// Shows a desktop notification. `id` names it, so showing the same one
    /// again replaces it. A system with no notification service, and Windows in
    /// M6 (OQ-30), answer `Unavailable`; the application then shows the reminder
    /// itself.
    fn notify(&self, _id: &str, _title: &str, _body: &str) -> Result<DesktopOutcome> {
        Ok(DesktopOutcome::Unavailable(
            DesktopUnavailable::PortalMissing,
        ))
    }
}

/// The shell of the running system. Calls block until the user has answered.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeShell;

#[cfg(not(any(target_os = "linux", windows)))]
impl Shell for NativeShell {
    fn open(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(UNAVAILABLE)
    }
    fn print(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(UNAVAILABLE)
    }
    fn trash(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(UNAVAILABLE)
    }
    fn reveal(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(UNAVAILABLE)
    }
    fn choose_file(&self) -> Result<Option<PathBuf>> {
        Err(BackendError::Unsupported)
    }
    fn choose_folder(&self) -> Result<Option<PathBuf>> {
        Err(BackendError::Unsupported)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
const UNAVAILABLE: DesktopOutcome = DesktopOutcome::Unavailable(DesktopUnavailable::PortalMissing);

/// The desktop of one dataset, whose viewer copies go to `outbox`.
pub struct Desktop<S = NativeShell> {
    outbox: PathBuf,
    shell: S,
}

impl Desktop {
    pub fn new(outbox: PathBuf) -> Self {
        Self::with_shell(outbox, NativeShell)
    }
}

impl<S: Shell> Desktop<S> {
    pub fn with_shell(outbox: PathBuf, shell: S) -> Self {
        Self { outbox, shell }
    }
}

/// The title of every reminder notification: the wording around a reminder is the
/// owner's note, which is the only text of it that is not ours to translate.
const NOTIFICATION_TITLE: &str = "WordLedger";

impl<S: Shell> ReminderNotifier for Desktop<S> {
    fn notify(&self, reminder: &StoredReminder) -> Result<NotifyOutcome> {
        let note = reminder.record.note.as_deref().unwrap_or_default();
        let shown = self
            .shell
            .notify(&reminder.id.0.to_string(), NOTIFICATION_TITLE, note)?;
        Ok(match shown {
            DesktopOutcome::Done => NotifyOutcome::Delivered,
            DesktopOutcome::Unavailable(_) => NotifyOutcome::Unavailable,
        })
    }
}

impl<S: Shell> DesktopPort for Desktop<S> {
    fn open(&self, path: &Path) -> Result<DesktopOutcome> {
        if !is_viewable(path) {
            return Ok(NOT_VIEWABLE);
        }
        self.shell.open(path)
    }

    fn print(&self, path: &Path) -> Result<DesktopOutcome> {
        if !is_viewable(path) {
            return Ok(NOT_VIEWABLE);
        }
        self.shell.print(path)
    }

    fn trash(&self, path: &Path) -> Result<DesktopOutcome> {
        self.shell.trash(path)
    }

    fn reveal(&self, path: &Path) -> Result<DesktopOutcome> {
        self.shell.reveal(path)
    }

    fn choose_file(&self) -> Result<Option<UserChosenPath>> {
        Ok(self.shell.choose_file()?.map(UserChosenPath::new))
    }

    fn choose_folder(&self) -> Result<Option<UserChosenPath>> {
        Ok(self.shell.choose_folder()?.map(UserChosenPath::new))
    }

    /// Each copy has its own directory, so it keeps its name and replaces none.
    fn viewer_copy(&self, file_name: &str, bytes: &[u8]) -> Result<PathBuf> {
        let name = RelPath::parse(file_name)
            .ok()
            .filter(|name| name.components().count() == 1)
            .ok_or(BackendError::InvalidValue)?;
        owner_only::ensure_directory(&self.outbox)?;
        let directory = self.outbox.join(RandomIdSource.next_id().to_string());
        owner_only::create_directory(&directory)?;
        let path = directory.join(name.as_str());

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(storage_error)?;
        file.write_all(bytes).map_err(storage_error)?;
        let mut permissions = file.metadata().map_err(storage_error)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).map_err(storage_error)?;
        Ok(path)
    }
}
