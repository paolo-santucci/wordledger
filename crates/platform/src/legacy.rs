//! The data of the product's former name, WordLegger, moves to the folder of
//! its current name, WordLedger, the first time the new name is used.
//!
//! Fail closed: an entry is moved only when the new folder has nothing under
//! that name, so nothing is ever overwritten or merged; a move that fails (an
//! entry in use, a folder on another disk) leaves the entry where it was; and
//! the former folder is removed only when it is empty. What stays behind is
//! the owner's, and is never read.

use std::{
    fs,
    path::{Path, PathBuf},
};

use directories::ProjectDirs;

/// The data folder the product had under its former name.
pub(crate) fn former_data_dir() -> Option<PathBuf> {
    ProjectDirs::from("io", "WordLegger", "WordLeggerDev")
        .map(|dirs| dirs.data_local_dir().to_path_buf())
}

/// Moves what `former` holds into `current`, entry by entry, and returns how
/// many entries moved. Errors are not reported: the next start tries again.
pub(crate) fn adopt(former: &Path, current: &Path) -> usize {
    if former == current || !former.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(former) else {
        return 0;
    };
    if fs::create_dir_all(current).is_err() {
        return 0;
    }
    let mut moved = 0;
    for entry in entries.flatten() {
        let target = current.join(entry.file_name());
        // A link counts as something there too: nothing is replaced.
        if fs::symlink_metadata(&target).is_ok() {
            continue;
        }
        if fs::rename(entry.path(), &target).is_ok() {
            moved += 1;
        }
    }
    // Only an empty folder goes; the product's own parent folders (Windows
    // keeps one per organisation and application) go with it when empty.
    if fs::remove_dir(former).is_ok() {
        let mut parent = former.parent();
        for _ in 0..2 {
            let Some(folder) = parent else { break };
            let ours = folder
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.to_ascii_lowercase().starts_with("wordlegger"));
            if !ours || fs::remove_dir(folder).is_err() {
                break;
            }
            parent = folder.parent();
        }
    }
    moved
}
