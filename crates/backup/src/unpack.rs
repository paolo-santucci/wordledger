//! Extraction into a dataset directory. The whole archive is checked before the
//! first byte is written, and what is written is checked again.

use std::collections::BTreeSet;
use std::fs::{self, DirBuilder};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use wl_application::{ArchiveManifest, ExtractLimits, ManifestEntry, PlainArchive};
use wl_backend_api::{ArchiveRejection, Result};

use crate::files::{self, CopyError, Hashing, io_error, rejected};
use crate::{layout, pack};

/// How an entry reaches its file; tests replace it to fill the disk.
type CopyEntry = fn(&mut dyn Read, &mut dyn Write) -> std::result::Result<(), CopyError>;

pub(crate) fn extract(
    plain: &PlainArchive,
    limits: &ExtractLimits,
    dataset_dir: &Path,
) -> Result<ArchiveManifest> {
    extract_with(plain, limits, dataset_dir, |mut source, mut target| {
        files::copy(&mut source, &mut target)
    })
}

pub(crate) fn extract_with(
    plain: &PlainArchive,
    limits: &ExtractLimits,
    dataset_dir: &Path,
    copy: CopyEntry,
) -> Result<ArchiveManifest> {
    let (mut archive, manifest) = pack::check(plain, limits)?;
    // Not recursive: an existing directory is refused, so what is removed below
    // was created here.
    private_directory().create(dataset_dir).map_err(io_error)?;
    let written = write_dataset(&mut archive, &manifest.entries, dataset_dir, copy);
    if written.is_err() {
        // The failure to report is the first one.
        let _ = fs::remove_dir_all(dataset_dir);
    }
    written.map(|()| manifest)
}

fn write_dataset(
    archive: &mut pack::Archive,
    entries: &[ManifestEntry],
    dataset_dir: &Path,
    copy: CopyEntry,
) -> Result<()> {
    let mut directories = BTreeSet::from([dataset_dir.to_owned()]);
    for entry in entries {
        let Some(relative) = layout::dataset_path(&entry.path) else {
            continue;
        };
        let target = dataset_dir.join(relative);
        directories.extend(create_parents(&target, dataset_dir)?);
        write_entry(archive, entry, &target, copy)?;
    }
    for directory in &directories {
        files::sync_directory(directory).map_err(io_error)?;
    }
    Ok(())
}

/// Creates the directories between the dataset directory and `target`, and
/// returns them.
fn create_parents(target: &Path, dataset_dir: &Path) -> Result<Vec<PathBuf>> {
    let parents: Vec<PathBuf> = target
        .ancestors()
        .skip(1)
        .take_while(|parent| *parent != dataset_dir)
        .map(Path::to_owned)
        .collect();
    if let Some(parent) = parents.first() {
        private_directory()
            .recursive(true)
            .create(parent)
            .map_err(io_error)?;
    }
    Ok(parents)
}

fn private_directory() -> DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}

/// Reading stops one byte past the declared size.
fn write_entry(
    archive: &mut pack::Archive,
    expected: &ManifestEntry,
    target: &Path,
    copy: CopyEntry,
) -> Result<()> {
    let damaged = ArchiveRejection::HashMismatch;
    let entry = archive
        .by_name(&expected.path)
        .map_err(|_| rejected(damaged))?;
    let mut limited = entry.take(expected.size.saturating_add(1));
    let file = files::create_new_owner_only(target).map_err(io_error)?;
    let mut hashing = Hashing::new(file);
    copy(&mut limited, &mut hashing).map_err(|error| match error {
        CopyError::Read(error) => files::read_error(error, damaged),
        CopyError::Write(error) => io_error(error),
    })?;
    let (file, size, sha256) = hashing.finish();
    if size > expected.size {
        return Err(rejected(ArchiveRejection::Oversize));
    }
    if size != expected.size || sha256 != expected.sha256 {
        return Err(rejected(damaged));
    }
    file.sync_all().map_err(io_error)
}
