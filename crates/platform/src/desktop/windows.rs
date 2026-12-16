//! `NativeShell` on Windows: the Win32 shell and common dialogs (AD-17).
//! Every `unsafe` block of this crate is in this module.
//!
//! Each call runs on a thread of its own in a single-threaded apartment, as the
//! shell requires, whatever the caller's thread has initialized. No pointer
//! given to Windows outlives the call it is passed to.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr, thread,
};

use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION,
        ERROR_PATH_NOT_FOUND, GetLastError,
    },
    Storage::FileSystem::GetDriveTypeW,
    System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    },
    System::WindowsProgramming::DRIVE_FIXED,
    UI::{
        Controls::Dialogs::{
            CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
            OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        Shell::{
            BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, FO_DELETE, FOF_ALLOWUNDO,
            FOF_NO_CONNECTED_ELEMENTS, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
            FOF_WANTNUKEWARNING, GPFIDL_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
            SHBrowseForFolderW, SHELLEXECUTEINFOW, SHFILEOPSTRUCTW, SHFileOperationW,
            SHGetPathFromIDListEx, SHQUERYRBINFO, SHQueryRecycleBinW, ShellExecuteExW,
        },
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};
use wl_backend_api::{BackendError, DesktopOutcome, DesktopUnavailable, Result};

use super::{NativeShell, Shell};

/// `SHFileOperationW` takes no longer path, terminator included.
const MAX_PATH: usize = 260;
/// The longest path of any Windows API, terminator included.
const LONG_PATH: usize = 32_768;
/// The status of a file operation the user abandoned (`DE_OPCANCELLED`).
const OPERATION_CANCELLED: i32 = 0x75;
/// Recycle without asking, but warn before anything would be destroyed instead:
/// without `FOF_WANTNUKEWARNING` a volume with no Recycle Bin deletes silently.
/// `FOF_NO_CONNECTED_ELEMENTS` keeps `x_files` folders beside `x.html`.
const TRASH_FLAGS: u32 = FOF_ALLOWUNDO
    | FOF_WANTNUKEWARNING
    | FOF_NOCONFIRMATION
    | FOF_NOERRORUI
    | FOF_SILENT
    | FOF_NO_CONNECTED_ELEMENTS;

/// The apartment of the current thread, left when dropped.
struct Apartment;

impl Apartment {
    fn enter() -> Result<Self> {
        let model = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        // SAFETY: the reserved pointer must be null. Success, `S_FALSE`
        // included, is balanced by the `CoUninitialize` of `Drop`.
        let status = unsafe { CoInitializeEx(ptr::null(), model) };
        if status < 0 {
            return Err(BackendError::Storage);
        }
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: `Self` exists only after a successful `CoInitializeEx`, and is
        // dropped on the thread that made it since it never leaves its closure.
        unsafe { CoUninitialize() }
    }
}

fn in_apartment<T: Send>(call: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    thread::scope(|scope| {
        scope
            .spawn(|| {
                let _apartment = Apartment::enter()?;
                call()
            })
            .join()
    })
    .map_err(|_| BackendError::Storage)?
}

fn terminated(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The shell refuses the extended-length prefix that canonical paths carry.
fn without_verbatim(units: &[u16]) -> Vec<u16> {
    let prefix =
        |text: &str| units.strip_prefix(text.encode_utf16().collect::<Vec<_>>().as_slice());
    if let Some(share) = prefix(r"\\?\UNC\") {
        return r"\\".encode_utf16().chain(share.iter().copied()).collect();
    }
    match prefix(r"\\?\") {
        // Only a drive path has another spelling; a volume GUID has none.
        Some(rest) if rest.get(1) == Some(&u16::from(b':')) => rest.to_vec(),
        _ => units.to_vec(),
    }
}

/// An absolute path without wildcards, which the shell would expand, without an
/// interior NUL, which would cut it short, and without a component ending in a
/// dot or space, which Windows would silently drop and so reach another file.
/// Ends with one NUL.
fn shell_path(path: &Path) -> Result<Vec<u16>> {
    if !path.is_absolute() {
        return Err(BackendError::InvalidValue);
    }
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    let mut plain = without_verbatim(&units);
    let refused = [0, u16::from(b'*'), u16::from(b'?')];
    if plain.iter().any(|unit| refused.contains(unit)) {
        return Err(BackendError::InvalidValue);
    }
    let separators = [u16::from(b'\\'), u16::from(b'/')];
    let trimmed = [u16::from(b'.'), u16::from(b' ')];
    if plain
        .split(|unit| separators.contains(unit))
        .any(|name| name.last().is_some_and(|unit| trimmed.contains(unit)))
    {
        return Err(BackendError::InvalidValue);
    }
    plain.push(0);
    Ok(plain)
}

fn path_from(buffer: &[u16]) -> PathBuf {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    PathBuf::from(OsString::from_wide(&buffer[..end]))
}

/// The outcome of a shell verb that failed with `error`.
fn failed(error: u32) -> Result<DesktopOutcome> {
    match error {
        ERROR_NO_ASSOCIATION => Ok(DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler)),
        ERROR_CANCELLED => Ok(DesktopOutcome::Unavailable(DesktopUnavailable::Cancelled)),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Err(BackendError::FileMissing),
        ERROR_ACCESS_DENIED => Err(BackendError::PermissionDenied),
        _ => Err(BackendError::Storage),
    }
}

/// Runs `verb` on `file`, a NUL-terminated path from [`shell_path`].
fn execute(verb: &str, file: Vec<u16>) -> Result<DesktopOutcome> {
    let verb = terminated(verb);
    in_apartment(move || {
        let mut request = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // This thread ends right after the call, and a failure is reported
            // to the caller rather than in a dialog of the shell's.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        // SAFETY: `cbSize` is the size of the structure; `lpVerb` and `lpFile`
        // are NUL-terminated and outlive the call; every other pointer is null,
        // which is accepted. No process handle is requested, so none leaks.
        if unsafe { ShellExecuteExW(&mut request) } != 0 {
            return Ok(DesktopOutcome::Done);
        }
        // SAFETY: no precondition; read on the same thread right after the failure.
        failed(unsafe { GetLastError() })
    })
}

/// Opens or prints a file that exists: for a missing `x.pdf` the shell would try
/// `x.pdf.exe` and the like.
fn execute_on_file(verb: &str, path: &Path) -> Result<DesktopOutcome> {
    let file = shell_path(path)?;
    if !path.is_file() {
        return Err(BackendError::FileMissing);
    }
    execute(verb, file)
}

/// The trailing separator makes the shell take `folder` for a folder, never for
/// a program of a similar name beside it.
fn explore(folder: &Path) -> Result<DesktopOutcome> {
    let mut wide = shell_path(folder)?;
    wide.pop();
    if wide.last() != Some(&u16::from(b'\\')) {
        wide.push(u16::from(b'\\'));
    }
    wide.push(0);
    execute("explore", wide)
}

/// The `X:\` root of a drive-letter path; `None` for a UNC or any other form.
fn drive_root(path: &[u16]) -> Option<[u16; 4]> {
    match path {
        &[letter, colon, separator, ..]
            if colon == u16::from(b':') && separator == u16::from(b'\\') =>
        {
            Some([letter, colon, separator, 0])
        }
        _ => None,
    }
}

/// How many items the Recycle Bin of the drive at `root` holds; `None` when it
/// cannot be asked.
fn recycled_items(root: &[u16; 4]) -> Option<i64> {
    let mut information = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `root` is NUL-terminated and `information` is writable, with
    // `cbSize` set to its size; both outlive the call.
    let status = unsafe { SHQueryRecycleBinW(root.as_ptr(), &mut information) };
    // Copied out: the structure is packed on 32-bit x86.
    let items = { information.i64NumItems };
    (status >= 0).then_some(items)
}

/// The Recycle Bin of a local fixed drive, or `None` where a deletion might be
/// final.
fn recycle_bin(root: &[u16; 4]) -> Option<i64> {
    // SAFETY: `root` is NUL-terminated and outlives the call.
    let fixed = unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED;
    if fixed { recycled_items(root) } else { None }
}

/// What the status of a file operation says, before looking at the disk.
fn operation_outcome(status: i32, aborted: bool) -> DesktopOutcome {
    if aborted || status == OPERATION_CANCELLED || status == ERROR_CANCELLED as i32 {
        DesktopOutcome::Unavailable(DesktopUnavailable::Cancelled)
    } else if status == 0 {
        DesktopOutcome::Done
    } else {
        DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler)
    }
}

/// Only a `NotFound` shows that nothing is there any more.
fn is_gone(path: &Path) -> bool {
    matches!(path.symlink_metadata(), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// Moves `from`, doubly NUL-terminated, to the Recycle Bin.
fn delete_to_bin(from: Vec<u16>) -> Result<DesktopOutcome> {
    in_apartment(move || {
        let mut operation = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            fFlags: TRASH_FLAGS as u16,
            ..Default::default()
        };
        // SAFETY: `pFrom` is doubly NUL-terminated, holds one absolute path
        // without wildcards and outlives the call; the other pointers are null,
        // as `FO_DELETE` without `FOF_WANTMAPPINGHANDLE` allows.
        let status = unsafe { SHFileOperationW(&mut operation) };
        // Copied out: the structure is packed on 32-bit x86.
        let aborted = { operation.fAnyOperationsAborted };
        Ok(operation_outcome(status, aborted != 0))
    })
}

/// `Done` only when `path` is gone and the Recycle Bin gained an item. A file
/// that went without reaching the bin is an error.
fn recycle(path: &Path) -> Result<DesktopOutcome> {
    const UNAVAILABLE: DesktopOutcome = DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler);
    let mut from = shell_path(path)?;
    // Longer paths are refused here rather than risk a truncated one.
    let Some(root) = drive_root(&from).filter(|_| from.len() <= MAX_PATH) else {
        return Ok(UNAVAILABLE);
    };
    if is_gone(path) {
        return Err(BackendError::FileMissing);
    }
    let Some(before) = recycle_bin(&root) else {
        return Ok(UNAVAILABLE);
    };
    // `pFrom` is a list of paths, ended by an empty one.
    from.push(0);
    let outcome = delete_to_bin(from)?;
    if outcome != DesktopOutcome::Done {
        return Ok(outcome);
    }
    if !is_gone(path) {
        return Ok(UNAVAILABLE);
    }
    match recycled_items(&root) {
        Some(after) if after > before => Ok(DesktopOutcome::Done),
        _ => Err(BackendError::Storage),
    }
}

fn open_dialog() -> Result<Option<PathBuf>> {
    in_apartment(|| {
        let mut buffer = vec![0_u16; LONG_PATH];
        let mut request = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: LONG_PATH as u32,
            Flags: OFN_EXPLORER
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_HIDEREADONLY
                | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        // SAFETY: `lStructSize` is the size of the structure; `lpstrFile` points
        // to `nMaxFile` writable units, the first being NUL (no initial name),
        // and `buffer` outlives the call; the other pointers are null.
        if unsafe { GetOpenFileNameW(&mut request) } != 0 {
            return Ok(Some(path_from(&buffer)));
        }
        // SAFETY: no precondition; reads the error of the dialog just closed.
        match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            _ => Err(BackendError::Storage),
        }
    })
}

fn folder_dialog() -> Result<Option<PathBuf>> {
    in_apartment(|| {
        let title = terminated("WordLegger");
        let mut display = [0_u16; MAX_PATH];
        let request = BROWSEINFOW {
            pszDisplayName: display.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        // SAFETY: `pszDisplayName` has the `MAX_PATH` units the API requires and
        // `lpszTitle` is NUL-terminated; both outlive the call. There is no
        // callback, and this thread is a single-threaded apartment.
        let list = unsafe { SHBrowseForFolderW(&request) };
        if list.is_null() {
            return Ok(None);
        }
        let mut buffer = vec![0_u16; LONG_PATH];
        // SAFETY: `list` is the non-null list just returned and `buffer` has the
        // `LONG_PATH` writable units announced.
        let found = unsafe {
            SHGetPathFromIDListEx(list, buffer.as_mut_ptr(), LONG_PATH as u32, GPFIDL_DEFAULT)
        };
        // SAFETY: the shell allocated `list` with the COM task allocator and
        // passed its ownership here; it is freed once and not used again.
        unsafe { CoTaskMemFree(list.cast()) };
        if found == 0 {
            return Err(BackendError::InvalidValue);
        }
        Ok(Some(path_from(&buffer)))
    })
}

impl Shell for NativeShell {
    fn open(&self, path: &Path) -> Result<DesktopOutcome> {
        execute_on_file("open", path)
    }

    fn print(&self, path: &Path) -> Result<DesktopOutcome> {
        execute_on_file("print", path)
    }

    fn trash(&self, path: &Path) -> Result<DesktopOutcome> {
        recycle(path)
    }

    /// Opens the folder itself, or the one that holds a file.
    fn reveal(&self, path: &Path) -> Result<DesktopOutcome> {
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().ok_or(BackendError::InvalidValue)?
        };
        explore(folder)
    }

    fn choose_file(&self) -> Result<Option<PathBuf>> {
        open_dialog()
    }

    fn choose_folder(&self) -> Result<Option<PathBuf>> {
        folder_dialog()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr_file_06_recycling_warns_before_destroying() {
        assert_ne!(TRASH_FLAGS & FOF_WANTNUKEWARNING, 0);
        assert_ne!(TRASH_FLAGS & FOF_ALLOWUNDO, 0);
        assert!(u16::try_from(TRASH_FLAGS).is_ok());
    }

    #[test]
    fn fr_file_03_the_shell_gets_plain_absolute_paths_without_wildcards() {
        let plain = |text: &str| shell_path(Path::new(text));
        assert_eq!(plain(r"\\?\C:\a\b.txt"), Ok(terminated(r"C:\a\b.txt")));
        assert_eq!(
            plain(r"\\?\UNC\host\share\a"),
            Ok(terminated(r"\\host\share\a"))
        );
        for refused in [
            r"a.txt",
            r"C:\a\*.txt",
            r"C:\a?",
            "C:\\a\0b",
            r"C:\a.\b",
            r"C:\a \b",
            r"C:\a.pdf.",
            r"C:\a.pdf ",
        ] {
            assert_eq!(plain(refused), Err(BackendError::InvalidValue), "{refused}");
        }
    }

    #[test]
    fn fr_file_06_only_a_drive_letter_path_can_be_recycled() {
        let root = |text: &str| drive_root(&terminated(text));
        assert_eq!(root(r"C:\a").map(|r| r.to_vec()), Some(terminated(r"C:\")));
        assert_eq!(root(r"\\host\share\a"), None);
        assert_eq!(root(r"\\?\Volume{0}\a"), None);
    }

    #[test]
    fn fr_file_06_an_abandoned_deletion_is_cancelled() {
        let cancelled = DesktopOutcome::Unavailable(DesktopUnavailable::Cancelled);
        assert_eq!(operation_outcome(OPERATION_CANCELLED, false), cancelled);
        assert_eq!(operation_outcome(0, true), cancelled);
        assert_eq!(operation_outcome(0, false), DesktopOutcome::Done);
    }

    #[test]
    fn fr_tpl_18_shell_failures_are_typed() {
        assert_eq!(
            failed(ERROR_NO_ASSOCIATION),
            Ok(DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler))
        );
        assert_eq!(
            failed(ERROR_CANCELLED),
            Ok(DesktopOutcome::Unavailable(DesktopUnavailable::Cancelled))
        );
    }
}
