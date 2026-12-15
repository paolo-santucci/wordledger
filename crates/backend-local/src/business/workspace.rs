//! The directories drafts are checked out to (AD-14): inside the profile,
//! owner-only, each with the hashes it was written with kept beside it, out of
//! the editor's reach.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use wl_application::documents::facts::SnapshotCodec;
use wl_application::templates::{DraftWorkspace, PackageFile, WorkspaceContent};
use wl_backend_api::{BackendError, Result, TemplateVersionId, VirtualPath};
use wl_domain::files::RelPath;
use wl_persistence::sha256_hex;

use crate::backups::{create_directories, create_file, failure};
use crate::document_ports::JsonSnapshots;

/// The files an editor works on.
const FILES: &str = "files";
/// The paths and hashes of the last write.
const BASE: &str = "base.json";
/// The bounds of a template package (AD-13).
const MAX_ENTRIES: usize = 500;
const MAX_FILE_BYTES: u64 = 20 << 20;
const MAX_TOTAL_BYTES: u64 = 50 << 20;

type Base = Vec<(String, String)>;

pub(crate) struct DraftDirectories {
    root: PathBuf,
}

impl DraftDirectories {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn of(&self, draft: TemplateVersionId) -> PathBuf {
        self.root.join(draft.0.to_string())
    }
}

impl DraftWorkspace for DraftDirectories {
    fn write(&self, draft: TemplateVersionId, files: &[PackageFile]) -> Result<String> {
        self.discard(draft)?;
        let directory = self.of(draft).join(FILES);
        create_directories(&directory)?;
        let mut base = Base::new();
        for file in files {
            let path = RelPath::parse(&file.path.0).map_err(|_| BackendError::TemplateInvalid)?;
            let target = directory.join(path.as_str());
            if let Some(parent) = target.parent() {
                create_directories(parent)?;
            }
            create_file(&target)?
                .write_all(&file.bytes)
                .map_err(failure)?;
            base.push((file.path.0.clone(), sha256_hex(&file.bytes)));
        }
        create_file(&self.of(draft).join(BASE))?
            .write_all(&JsonSnapshots.encode(&base)?)
            .map_err(failure)?;
        Ok(directory.display().to_string())
    }

    fn read(&self, draft: TemplateVersionId) -> Result<Option<WorkspaceContent>> {
        let base = match fs::read(self.of(draft).join(BASE)) {
            Ok(bytes) => JsonSnapshots.decode::<Base>(&bytes)?,
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(cause) => return Err(failure(cause)),
        };
        Ok(Some(WorkspaceContent {
            base: base
                .into_iter()
                .map(|(path, sha256)| (VirtualPath(path), sha256))
                .collect(),
            files: edited(&self.of(draft).join(FILES))?,
        }))
    }

    fn discard(&self, draft: TemplateVersionId) -> Result<()> {
        match fs::remove_dir_all(self.of(draft)) {
            Err(cause) if cause.kind() != io::ErrorKind::NotFound => Err(failure(cause)),
            _ => Ok(()),
        }
    }
}

/// What the directory holds now, by path. Hidden and backup files are the
/// editor's own. A link or anything else that is not a plain file or directory
/// is refused, as is more than a package may hold.
fn edited(root: &Path) -> Result<Vec<PackageFile>> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), String::new())];
    let (mut entries, mut total) = (0, 0);
    while let Some((directory, prefix)) = pending.pop() {
        for entry in fs::read_dir(directory).map_err(failure)? {
            let entry = entry.map_err(failure)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| BackendError::TemplateInvalid)?;
            if name.starts_with('.') || name.ends_with('~') {
                continue;
            }
            entries += 1;
            let kind = entry.file_type().map_err(failure)?;
            let path = format!("{prefix}{name}");
            if entries > MAX_ENTRIES || !(kind.is_dir() || kind.is_file()) {
                return Err(BackendError::TemplateInvalid);
            }
            if kind.is_dir() {
                pending.push((entry.path(), format!("{path}/")));
                continue;
            }
            let mut bytes = Vec::new();
            File::open(entry.path())
                .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
                .map_err(failure)?;
            total += bytes.len() as u64;
            if bytes.len() as u64 > MAX_FILE_BYTES || total > MAX_TOTAL_BYTES {
                return Err(BackendError::TemplateInvalid);
            }
            found.push(PackageFile {
                path: VirtualPath(path),
                bytes: Arc::from(bytes),
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}
