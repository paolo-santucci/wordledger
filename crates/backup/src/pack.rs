//! The deterministic ZIP: packing a staging tree and checking it again.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use wl_application::{ArchiveManifest, ExtractLimits, ManifestEntry, PlainArchive};
use wl_backend_api::{ArchiveRejection, BackendError, Result};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipArchive, ZipWriter};

use crate::files::{self, PLAIN_NAME, SEALED_NAME, io_error, rejected};
use crate::{layout, manifest};

const README_TEXT: &str = "WordLedger archive. Recovery without WordLedger: see docs/recovery/recovery.en.md.\n\
Archivio WordLedger. Recupero senza WordLedger: vedi docs/recovery/recovery.it.md.\n";
/// Above this an entry is written with ZIP64 sizes, leaving room for Deflate
/// to expand incompressible data.
const ZIP64_FROM: u64 = 0xF000_0000;
/// Far above the manifest of the largest archive restore accepts.
const MANIFEST_LIMIT: u64 = 512 * 1024 * 1024;
const FILE_TYPE_MASK: u32 = 0o170_000;
const REGULAR_FILE: u32 = 0o100_000;
/// Building and verifying accept what restoring would refuse as too large.
const UNLIMITED: ExtractLimits = ExtractLimits {
    max_entries: u64::MAX,
    max_total_bytes: u64::MAX,
};

/// What goes into one entry.
enum Source {
    Staged(PathBuf),
    Generated(Vec<u8>),
}

impl Source {
    fn open(&self) -> Result<Box<dyn Read + '_>> {
        Ok(match self {
            Self::Staged(path) => Box::new(File::open(path).map_err(io_error)?),
            Self::Generated(bytes) => Box::new(bytes.as_slice()),
        })
    }

    fn describe(&self, name: &str) -> Result<ManifestEntry> {
        let (size, sha256) = files::measure(&mut self.open()?).map_err(io_error)?;
        Ok(ManifestEntry {
            path: name.to_owned(),
            size,
            sha256,
        })
    }
}

pub(crate) fn build(staging: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive> {
    let mut sources = BTreeMap::new();
    collect(staging, "", manifest.synthetic, &mut sources)?;
    if !sources.contains_key(layout::DATABASE) {
        return Err(rejected(ArchiveRejection::MissingEntry));
    }
    let readme = Source::Generated(README_TEXT.into());
    sources.insert(layout::README.to_owned(), readme);
    let entries = sources
        .iter()
        .map(|(name, source)| source.describe(name))
        .collect::<Result<Vec<_>>>()?;

    let document = manifest::encode(manifest, &entries)?;
    let sums = sums(&entries, &document)?;
    sources.insert(layout::MANIFEST.to_owned(), Source::Generated(document));
    sources.insert(layout::SUMS.to_owned(), Source::Generated(sums));

    let path = staging.join(PLAIN_NAME);
    write_zip(&path, &sources)?;
    describe_archive(path, manifest)
}

/// Gathers the files under `directory`, named relative to the staging root.
fn collect(
    directory: &Path,
    prefix: &str,
    synthetic: bool,
    found: &mut BTreeMap<String, Source>,
) -> Result<()> {
    for entry in fs::read_dir(directory).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let file_name = entry.file_name();
        let part = file_name.to_str().filter(|part| part.is_ascii());
        let part = part.ok_or_else(|| rejected(ArchiveRejection::UnsafePath))?;
        let name = format!("{prefix}{part}");
        let kind = entry.file_type().map_err(io_error)?;
        if kind.is_symlink() {
            return Err(rejected(ArchiveRejection::LinkEntry));
        }
        if kind.is_dir() {
            collect(&entry.path(), &format!("{name}/"), synthetic, found)?;
        } else if name != PLAIN_NAME && name != SEALED_NAME {
            if !kind.is_file() || !layout::is_staged(&name, synthetic) {
                return Err(rejected(ArchiveRejection::ForbiddenContent));
            }
            found.insert(name, Source::Staged(entry.path()));
        }
    }
    Ok(())
}

/// `SHA256SUMS` in GNU format: every entry but itself, sorted by path.
fn sums(entries: &[ManifestEntry], document: &[u8]) -> Result<Vec<u8>> {
    let (_, document_sha256) = files::measure(&mut &*document).map_err(io_error)?;
    let lines: BTreeMap<&str, &str> = entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry.sha256.as_str()))
        .chain([(layout::MANIFEST, document_sha256.as_str())])
        .collect();
    let text: String = lines
        .iter()
        .map(|(path, sha256)| format!("{sha256}  {path}\n"))
        .collect();
    Ok(text.into_bytes())
}

/// Nothing here depends on the machine, the clock or file metadata.
fn write_zip(path: &Path, sources: &BTreeMap<String, Source>) -> Result<()> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(DateTime::default())
        .unix_permissions(0o600)
        .system(System::Unix);
    let mut writer = ZipWriter::new(files::replace_owner_only(path)?);
    for (name, source) in sources {
        let large = match source {
            Source::Staged(path) => fs::metadata(path).map_err(io_error)?.len() >= ZIP64_FROM,
            Source::Generated(bytes) => bytes.len() as u64 >= ZIP64_FROM,
        };
        writer
            .start_file(name.as_str(), options.large_file(large))
            .map_err(write_error)?;
        io::copy(&mut source.open()?, &mut writer).map_err(io_error)?;
    }
    let file = writer.finish().map_err(write_error)?;
    file.sync_all().map_err(io_error)
}

fn write_error(error: ZipError) -> BackendError {
    match error {
        ZipError::Io(error) => io_error(error),
        _ => BackendError::Storage,
    }
}

fn describe_archive(path: PathBuf, manifest: &ArchiveManifest) -> Result<PlainArchive> {
    let mut file = File::open(&path).map_err(io_error)?;
    let (bytes, sha256) = files::measure(&mut file).map_err(io_error)?;
    Ok(PlainArchive {
        path,
        bytes,
        sha256,
        created_at: manifest.created_at,
    })
}

pub(crate) type Archive = ZipArchive<BufReader<File>>;

pub(crate) fn verify(plain: &PlainArchive) -> Result<ArchiveManifest> {
    Ok(check(plain, &UNLIMITED)?.1)
}

/// Every rule an archive must satisfy, in an order that reads no content
/// before the names and the limits have passed. Writes nothing.
pub(crate) fn check(
    plain: &PlainArchive,
    limits: &ExtractLimits,
) -> Result<(Archive, ArchiveManifest)> {
    let mut file = File::open(&plain.path).map_err(io_error)?;
    let measured = files::measure(&mut file).map_err(io_error)?;
    file.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let mut archive = open_zip(file)?;
    if archive.len() as u64 > limits.max_entries {
        return Err(rejected(ArchiveRejection::Oversize));
    }
    check_headers(&mut archive)?;
    let (document, manifest) = read_manifest(&mut archive)?;
    check_names(&mut archive, &manifest.entries)?;
    check_total(&manifest.entries, limits.max_total_bytes)?;
    for entry in &manifest.entries {
        check_content(&mut archive, entry)?;
    }
    let expected = sums(&manifest.entries, &document)?;
    if read_capped(&mut archive, layout::SUMS, expected.len() as u64)? != expected {
        return Err(rejected(ArchiveRejection::HashMismatch));
    }
    // Last, so that a specific finding wins over "not the file described".
    if measured != (plain.bytes, plain.sha256.clone()) {
        return Err(rejected(ArchiveRejection::HashMismatch));
    }
    Ok((archive, manifest))
}

/// Every name in the central directory is safe, unique without regard to case
/// and part of the layout, and names a regular file.
fn check_headers(archive: &mut Archive) -> Result<()> {
    let damaged = |error| entry_error(error, ArchiveRejection::HashMismatch);
    let mut folded = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(damaged)?;
        let name = entry.name().map_err(damaged)?;
        if !layout::is_safe(&name) {
            return Err(rejected(ArchiveRejection::UnsafePath));
        }
        let kind = entry.unix_mode().unwrap_or_default() & FILE_TYPE_MASK;
        if kind != 0 && kind != REGULAR_FILE {
            return Err(rejected(ArchiveRejection::LinkEntry));
        }
        if !folded.insert(name.to_ascii_lowercase()) {
            return Err(rejected(ArchiveRejection::DuplicateEntry));
        }
        let listing = [layout::MANIFEST, layout::SUMS].contains(&&*name);
        if !listing && !layout::is_entry(&name, true) {
            return Err(rejected(ArchiveRejection::ForbiddenContent));
        }
    }
    Ok(())
}

fn check_total(entries: &[ManifestEntry], limit: u64) -> Result<()> {
    let total = entries
        .iter()
        .try_fold(0u64, |total, entry| total.checked_add(entry.size));
    match total {
        Some(total) if total <= limit => Ok(()),
        _ => Err(rejected(ArchiveRejection::Oversize)),
    }
}

/// The manifest of an archive file, without checking its entries.
pub(crate) fn manifest_of(file: File) -> Result<ArchiveManifest> {
    Ok(read_manifest(&mut open_zip(file)?)?.1)
}

fn open_zip(file: File) -> Result<Archive> {
    let archive = ZipArchive::new(BufReader::new(file))
        .map_err(|error| entry_error(error, ArchiveRejection::Truncated))?;
    if archive.has_duplicate_names() {
        return Err(rejected(ArchiveRejection::DuplicateEntry));
    }
    Ok(archive)
}

fn entry_error(error: ZipError, reason: ArchiveRejection) -> BackendError {
    match error {
        ZipError::Io(error) => files::read_error(error, reason),
        _ => rejected(reason),
    }
}

fn read_manifest(archive: &mut Archive) -> Result<(Vec<u8>, ArchiveManifest)> {
    let document = read_capped(archive, layout::MANIFEST, MANIFEST_LIMIT)?;
    let manifest = manifest::decode(&document)?;
    Ok((document, manifest))
}

/// A whole entry of at most `limit` bytes.
fn read_capped(archive: &mut Archive, name: &str, limit: u64) -> Result<Vec<u8>> {
    let entry = archive.by_name(name).map_err(|error| match error {
        ZipError::FileNotFound if name == layout::MANIFEST => {
            rejected(ArchiveRejection::ManifestMissing)
        }
        ZipError::FileNotFound => rejected(ArchiveRejection::MissingEntry),
        other => entry_error(other, ArchiveRejection::HashMismatch),
    })?;
    let mut bytes = Vec::new();
    entry
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| files::read_error(error, ArchiveRejection::HashMismatch))?;
    if bytes.len() as u64 > limit {
        return Err(rejected(ArchiveRejection::Oversize));
    }
    Ok(bytes)
}

/// The archive holds the listed entries, the manifest and the sums, no more.
fn check_names(archive: &mut Archive, entries: &[ManifestEntry]) -> Result<()> {
    let mut expected: BTreeSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    if !expected.contains(layout::DATABASE) {
        return Err(rejected(ArchiveRejection::MissingEntry));
    }
    expected.extend([layout::MANIFEST, layout::SUMS]);
    for index in 0..archive.len() {
        let damaged = |error| entry_error(error, ArchiveRejection::HashMismatch);
        let entry = archive.by_index(index).map_err(damaged)?;
        if !expected.remove(&*entry.name().map_err(damaged)?) {
            return Err(rejected(ArchiveRejection::UnlistedEntry));
        }
    }
    if !expected.is_empty() {
        return Err(rejected(ArchiveRejection::MissingEntry));
    }
    Ok(())
}

/// Reading stops one byte past the declared size.
fn check_content(archive: &mut Archive, expected: &ManifestEntry) -> Result<()> {
    let reason = ArchiveRejection::HashMismatch;
    let entry = archive
        .by_name(&expected.path)
        .map_err(|error| entry_error(error, reason))?;
    let mut limited = entry.take(expected.size.saturating_add(1));
    let (size, sha256) =
        files::measure(&mut limited).map_err(|error| files::read_error(error, reason))?;
    if size > expected.size {
        return Err(rejected(ArchiveRejection::Oversize));
    }
    let named = layout::content_hash(&expected.path);
    if size != expected.size
        || sha256 != expected.sha256
        || named.is_some_and(|hash| hash != sha256)
    {
        return Err(rejected(reason));
    }
    Ok(())
}
