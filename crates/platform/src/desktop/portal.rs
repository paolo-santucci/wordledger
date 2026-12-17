//! `NativeShell` on Linux: the XDG desktop portals, inside and outside Flatpak.
//! Files are handed over as descriptors, never as paths.

use std::{
    collections::HashMap,
    ffi::OsString,
    fs::{File, OpenOptions},
    os::{
        fd::AsFd,
        unix::{ffi::OsStringExt, fs::OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

use wl_backend_api::{BackendError, DesktopOutcome, DesktopUnavailable, Result};
use wl_domain::IdSource;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{DynamicType, Fd, OwnedObjectPath, OwnedValue, Value},
};

use super::{NativeShell, Shell};
use crate::{RandomIdSource, owner_only::storage_error};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const TITLE: &str = "WordLegger";
/// The names of a bus error that mean there is no portal to ask.
const ABSENT: [&str; 5] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownInterface",
    "org.freedesktop.DBus.Error.UnknownMethod",
];

type Options<'a> = HashMap<&'static str, Value<'a>>;
type Response = (u32, HashMap<String, OwnedValue>);

enum Failure {
    PortalMissing,
    Other(BackendError),
}

impl From<zbus::Error> for Failure {
    fn from(error: zbus::Error) -> Self {
        match &error {
            zbus::Error::MethodError(name, ..) if ABSENT.contains(&name.as_str()) => {
                Self::PortalMissing
            }
            zbus::Error::MethodError(name, ..)
                if name.as_str() == "org.freedesktop.portal.Error.NotAllowed" =>
            {
                Self::Other(BackendError::PermissionDenied)
            }
            _ => Self::Other(BackendError::Storage),
        }
    }
}

fn session() -> std::result::Result<Connection, Failure> {
    Connection::session().map_err(|_| Failure::PortalMissing)
}

/// Calls a portal method that answers through a `Response` signal, and waits for
/// it. The signal is subscribed before the call so that it cannot be missed.
fn request<B>(
    connection: &Connection,
    interface: &str,
    method: &str,
    body: impl FnOnce(Options<'static>) -> B,
) -> std::result::Result<Response, Failure>
where
    B: zbus::export::serde::Serialize + DynamicType,
{
    let sender = connection
        .unique_name()
        .ok_or(Failure::PortalMissing)?
        .trim_start_matches(':')
        .replace('.', "_");
    let token = format!("wordlegger_{}", RandomIdSource.next_id()).replace('-', "_");
    let handle = format!("{OBJECT}/request/{sender}/{token}");
    let pending = Proxy::new(
        connection,
        SERVICE,
        handle,
        "org.freedesktop.portal.Request",
    )?;
    let mut responses = pending.receive_signal("Response")?;
    let options = Options::from([("handle_token", Value::from(token))]);
    let _: OwnedObjectPath =
        Proxy::new(connection, SERVICE, OBJECT, interface)?.call(method, &body(options))?;
    let message = responses
        .next()
        .ok_or(Failure::Other(BackendError::Storage))?;
    Ok(message.body().deserialize()?)
}

/// 0 is success, 1 the user's cancel and anything else a refusal to handle.
fn outcome_of(response: u32) -> DesktopOutcome {
    match response {
        0 => DesktopOutcome::Done,
        1 => DesktopOutcome::Unavailable(DesktopUnavailable::Cancelled),
        _ => DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler),
    }
}

fn reported(result: std::result::Result<DesktopOutcome, Failure>) -> Result<DesktopOutcome> {
    match result {
        Ok(outcome) => Ok(outcome),
        Err(Failure::PortalMissing) => Ok(DesktopOutcome::Unavailable(
            DesktopUnavailable::PortalMissing,
        )),
        Err(Failure::Other(error)) => Err(error),
    }
}

fn open_for_portal(path: &Path) -> Result<File> {
    File::open(path).map_err(storage_error)
}

fn choose(directory: bool) -> Result<Option<PathBuf>> {
    let chosen = session().and_then(|connection| {
        request(
            &connection,
            "org.freedesktop.portal.FileChooser",
            "OpenFile",
            |mut options| {
                options.insert("directory", Value::from(directory));
                ("", TITLE, options)
            },
        )
    });
    let (response, mut results) = match chosen {
        Ok(chosen) => chosen,
        Err(Failure::PortalMissing) => return Err(BackendError::Unsupported),
        Err(Failure::Other(error)) => return Err(error),
    };
    match response {
        0 => {
            let uris = results.remove("uris").ok_or(BackendError::Storage)?;
            let uris = Vec::<String>::try_from(uris).map_err(|_| BackendError::Storage)?;
            let uri = uris.first().ok_or(BackendError::Storage)?;
            local_path(uri).map(Some).ok_or(BackendError::InvalidValue)
        }
        1 => Ok(None),
        _ => Err(BackendError::Storage),
    }
}

/// The path of a `file` URI on this host; `None` for any other URI.
fn local_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(rest.len());
    let mut input = rest.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let digits = [input.next()?, input.next()?];
            let digits = std::str::from_utf8(&digits).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    (!bytes.contains(&0)).then(|| PathBuf::from(OsString::from_vec(bytes)))
}

impl Shell for NativeShell {
    fn open(&self, path: &Path) -> Result<DesktopOutcome> {
        let file = open_for_portal(path)?;
        reported(session().and_then(|connection| {
            let (response, _) = request(
                &connection,
                "org.freedesktop.portal.OpenURI",
                "OpenFile",
                |options| ("", Fd::from(file.as_fd()), options),
            )?;
            Ok(outcome_of(response))
        }))
    }

    fn print(&self, path: &Path) -> Result<DesktopOutcome> {
        let file = open_for_portal(path)?;
        reported(session().and_then(|connection| {
            let (response, _) = request(
                &connection,
                "org.freedesktop.portal.Print",
                "Print",
                |options| ("", TITLE, Fd::from(file.as_fd()), options),
            )?;
            Ok(outcome_of(response))
        }))
    }

    fn trash(&self, path: &Path) -> Result<DesktopOutcome> {
        // `O_PATH` hands over a read-only file too; the portal checks access.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
            .open(path)
            .map_err(storage_error)?;
        reported(session().and_then(|connection| {
            let trashed: u32 =
                Proxy::new(&connection, SERVICE, OBJECT, "org.freedesktop.portal.Trash")?
                    .call("TrashFile", &(Fd::from(file.as_fd()),))?;
            Ok(if trashed == 1 {
                DesktopOutcome::Done
            } else {
                DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler)
            })
        }))
    }

    fn reveal(&self, path: &Path) -> Result<DesktopOutcome> {
        let file = open_for_portal(path)?;
        reported(session().and_then(|connection| {
            let (response, _) = request(
                &connection,
                "org.freedesktop.portal.OpenURI",
                "OpenDirectory",
                |options| ("", Fd::from(file.as_fd()), options),
            )?;
            Ok(outcome_of(response))
        }))
    }

    /// `AddNotification` answers at once and has no `Request` to wait for.
    fn notify(&self, id: &str, title: &str, body: &str) -> Result<DesktopOutcome> {
        reported(session().and_then(|connection| {
            let notification =
                Options::from([("title", Value::from(title)), ("body", Value::from(body))]);
            Proxy::new(
                &connection,
                SERVICE,
                OBJECT,
                "org.freedesktop.portal.Notification",
            )?
            .call_method("AddNotification", &(id, notification))?;
            Ok(DesktopOutcome::Done)
        }))
    }

    fn choose_file(&self) -> Result<Option<PathBuf>> {
        choose(false)
    }

    fn choose_folder(&self) -> Result<Option<PathBuf>> {
        choose(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr_tpl_18_portal_responses_are_typed_outcomes() {
        use DesktopUnavailable::{Cancelled, NoHandler, PortalMissing};
        assert_eq!(outcome_of(0), DesktopOutcome::Done);
        assert_eq!(outcome_of(1), DesktopOutcome::Unavailable(Cancelled));
        assert_eq!(outcome_of(2), DesktopOutcome::Unavailable(NoHandler));
        assert_eq!(
            reported(Err(Failure::PortalMissing)),
            Ok(DesktopOutcome::Unavailable(PortalMissing))
        );
    }

    #[test]
    fn fr_file_03_only_local_file_uris_become_paths() {
        assert_eq!(
            local_path("file:///tmp/Attivit%C3%A0%201.pdf"),
            Some(PathBuf::from("/tmp/Attività 1.pdf"))
        );
        assert_eq!(local_path("file://localhost/a"), Some(PathBuf::from("/a")));
        for refused in [
            "https://example.test/a",
            "file://host/a",
            "file:///a%0",
            "file:///a%00",
        ] {
            assert_eq!(local_path(refused), None, "{refused}");
        }
    }
}
