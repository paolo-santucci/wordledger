//! Template packages and standalone source bundles, built in memory.
//!
//! A package is checked entry by entry before any content is returned, so a
//! refused archive leaves nothing behind (NFR-M5-04). Archives written here are
//! deterministic: entries are sorted and carry a fixed time and mode.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use serde_json::{Value, json};
use zip::write::{SimpleFileOptions, ZipWriter};
use zip::{CompressionMethod, DateTime, ZipArchive};

use crate::VirtualPath;
use crate::font;
use crate::framing::sha256_hex;
use crate::manifest::Manifest;

const MIB: u64 = 1024 * 1024;
/// Entries above [`MIB`] may expand at most this many times.
const MAX_EXPANSION_RATIO: u64 = 100;
const MANIFEST_NAME: &str = "template.json";
const DATA_NAME: &str = "data.json";
const PARAMS_NAME: &str = "params.json";
const SAMPLE_NAME: &str = "sample.json";
/// Root names that only a source bundle writes, compared without case.
const BUNDLE_NAMES: [&str; 2] = ["manifest.json", "readme.txt"];
const WASM_MAGIC: &[u8] = b"\0asm";
/// Documents use the compiler's own fonts (AD-09): a font is an unsafe entry.
const FONT_REFUSED: PackageError = PackageError::UnsafeEntry("font file");
const UNIX_TYPE_MASK: u32 = 0o170_000;
const UNIX_REGULAR: u32 = 0o100_000;

/// Why a package or bundle is refused. The reasons are fixed texts, so no
/// entry name or content reaches a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageError {
    TooLarge(&'static str),
    UnsafeEntry(&'static str),
    Invalid(&'static str),
}

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(reason) => write!(formatter, "package is too large: {reason}"),
            Self::UnsafeEntry(reason) => write!(formatter, "unsafe package entry: {reason}"),
            Self::Invalid(reason) => write!(formatter, "invalid package: {reason}"),
        }
    }
}

impl std::error::Error for PackageError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimits {
    pub max_archive_bytes: u64,
    pub max_entries: u32,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            max_archive_bytes: 50 * MIB,
            max_entries: 500,
            max_file_bytes: 20 * MIB,
            max_total_bytes: 50 * MIB,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub path: VirtualPath,
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub manifest: Manifest,
    /// Every file, `template.json` included, by path.
    pub files: Vec<PackageFile>,
}

/// Validates a whole package ZIP and only then returns its content.
pub fn unpack(zip: &[u8], limits: &ImportLimits) -> Result<Package, PackageError> {
    if zip.len() as u64 > limits.max_archive_bytes {
        return Err(PackageError::TooLarge("archive"));
    }
    let mut archive = ZipArchive::new(Cursor::new(zip)).map_err(|_| unreadable())?;
    if archive.len() > limits.max_entries as usize {
        return Err(PackageError::TooLarge("too many entries"));
    }
    if archive.has_duplicate_names() {
        return Err(PackageError::UnsafeEntry("duplicate name"));
    }
    let entries = inspect(&mut archive, limits)?;
    let mut files = Vec::with_capacity(entries.len());
    for (index, path, size) in entries {
        files.push(extract(&mut archive, index, path, size)?);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    let manifest = check_content(&files)?;
    Ok(Package { manifest, files })
}

fn unreadable() -> PackageError {
    PackageError::Invalid("not a readable ZIP archive")
}

/// Checks every header before anything is decompressed and returns the index,
/// path and declared size of each file.
fn inspect(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    limits: &ImportLimits,
) -> Result<Vec<(usize, VirtualPath, u64)>, PackageError> {
    let mut entries = Vec::new();
    let mut paths = PathSet::default();
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|_| unreadable())?;
        let kind = entry.unix_mode().map_or(0, |mode| mode & UNIX_TYPE_MASK);
        let name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| PackageError::UnsafeEntry("name is not ASCII"))?;
        if entry.is_dir() {
            check_directory(name)?;
            continue;
        }
        if entry.is_symlink() || !(kind == 0 || kind == UNIX_REGULAR) {
            return Err(PackageError::UnsafeEntry("not a regular file"));
        }
        if entry.encrypted() {
            return Err(PackageError::UnsafeEntry("encrypted entry"));
        }
        let path = paths.admit(name)?;
        let size = entry.size();
        total = total.saturating_add(size);
        if size > limits.max_file_bytes || total > limits.max_total_bytes {
            return Err(PackageError::TooLarge("expanded content"));
        }
        if size > MIB && size / MAX_EXPANSION_RATIO > entry.compressed_size() {
            return Err(PackageError::TooLarge("compression ratio"));
        }
        entries.push((index, path, size));
    }
    paths.check_no_file_is_a_directory()?;
    Ok(entries)
}

fn check_directory(name: &str) -> Result<(), PackageError> {
    let inner = name.strip_suffix('/').unwrap_or(name);
    VirtualPath::new(format!("{inner}/entry.txt"))
        .map(drop)
        .map_err(|_| PackageError::UnsafeEntry("directory name"))
}

/// The declared size is not trusted: reading stops one byte past it.
fn extract(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    index: usize,
    path: VirtualPath,
    size: u64,
) -> Result<PackageFile, PackageError> {
    let entry = archive.by_index(index).map_err(|_| unreadable())?;
    let mut bytes = Vec::new();
    entry
        .take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 != size {
        return Err(PackageError::UnsafeEntry("size differs from its header"));
    }
    if bytes.starts_with(WASM_MAGIC) {
        return Err(PackageError::UnsafeEntry("WebAssembly module"));
    }
    if font::has_font_magic(&bytes) {
        return Err(FONT_REFUSED);
    }
    Ok(PackageFile {
        path,
        bytes: Arc::from(bytes),
    })
}

fn check_content(files: &[PackageFile]) -> Result<Manifest, PackageError> {
    let manifest_json =
        find(files, MANIFEST_NAME).ok_or(PackageError::Invalid("template.json is missing"))?;
    let manifest = Manifest::parse(manifest_json)?;
    if find(files, manifest.main.as_str()).is_none() {
        return Err(PackageError::Invalid("the main source is missing"));
    }
    manifest.resolve_params(find(files, PARAMS_NAME))?;
    if let Some(sample) = find(files, SAMPLE_NAME) {
        serde_json::from_slice::<Value>(sample)
            .map_err(|_| PackageError::Invalid("sample.json is not JSON"))?;
    }
    Ok(manifest)
}

fn find<'a>(files: &'a [PackageFile], path: &str) -> Option<&'a [u8]> {
    let file = files.iter().find(|file| file.path.as_str() == path)?;
    Some(&file.bytes)
}

/// The paths of one archive: safe, unreserved and distinct without case.
#[derive(Default)]
struct PathSet(HashSet<String>);

impl PathSet {
    fn admit(&mut self, name: &str) -> Result<VirtualPath, PackageError> {
        if font::has_font_name(name) {
            return Err(FONT_REFUSED);
        }
        let path = VirtualPath::new(name)
            .map_err(|_| PackageError::UnsafeEntry("path or file type is not allowed"))?;
        let folded = path.as_str().to_ascii_lowercase();
        let file_name = folded.rsplit('/').next().unwrap_or(&folded);
        if file_name == DATA_NAME || BUNDLE_NAMES.contains(&folded.as_str()) {
            return Err(PackageError::UnsafeEntry("reserved name"));
        }
        if !self.0.insert(folded) {
            return Err(PackageError::UnsafeEntry("duplicate name"));
        }
        Ok(path)
    }

    fn check_no_file_is_a_directory(&self) -> Result<(), PackageError> {
        let nested = self.0.iter().any(|path| {
            path.match_indices('/')
                .any(|(end, _)| self.0.contains(&path[..end]))
        });
        if nested {
            return Err(PackageError::UnsafeEntry("a file is also a directory"));
        }
        Ok(())
    }
}

/// A package ZIP of `files`: the same bytes for the same files.
pub fn pack(files: &[PackageFile]) -> Result<Vec<u8>, PackageError> {
    archive_of(&checked_entries(files)?)
}

fn checked_entries(files: &[PackageFile]) -> Result<BTreeMap<String, &[u8]>, PackageError> {
    let mut paths = PathSet::default();
    let mut entries = BTreeMap::new();
    for file in files {
        let path = paths.admit(file.path.as_str())?;
        if font::has_font_magic(&file.bytes) {
            return Err(FONT_REFUSED);
        }
        entries.insert(path.to_string(), &*file.bytes);
    }
    paths.check_no_file_is_a_directory()?;
    Ok(entries)
}

fn archive_of(entries: &BTreeMap<String, &[u8]>) -> Result<Vec<u8>, PackageError> {
    let failed = |_| PackageError::Invalid("the archive could not be written");
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer.start_file(name, options).map_err(failed)?;
        writer
            .write_all(bytes)
            .map_err(|_| PackageError::Invalid("the archive could not be written"))?;
    }
    Ok(writer.finish().map_err(failed)?.into_inner())
}

/// What a standalone source bundle is made of (FR-35).
/// What a standalone source bundle is made of (FR-35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleInput {
    /// The template files and assets.
    pub files: Vec<PackageFile>,
    pub main: VirtualPath,
    /// The stored render snapshot, byte for byte.
    pub data_json: Arc<[u8]>,
    pub original_pdf: Option<Arc<[u8]>>,
    /// The compiler version, which names its built-in font set.
    pub compiler: String,
    /// The hash of that font set, as the worker reported it.
    pub fonts_sha256: String,
    /// Whether the compilation instructions ask for PDF/A-2u.
    pub pdf_a: bool,
    pub timestamp_unix: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub bytes: Vec<u8>,
    /// Resources left out because they may not be redistributed (EC-41). A
    /// bundle holds no font, so nothing is left out today.
    pub omitted: Vec<String>,
}

/// A ZIP that compiles offline with an independent Typst CLI. It holds the
/// template files, the snapshot, the issued PDF if any, `manifest.json`,
/// `README.txt` and `SHA256SUMS` over all of them. It never holds a font: the
/// compilation uses the built-in fonts of the pinned compiler (AD-09).
pub fn bundle(input: &BundleInput) -> Result<Bundle, PackageError> {
    let mut entries = checked_entries(&input.files)?;
    if !entries.contains_key(input.main.as_str()) {
        return Err(PackageError::Invalid("the main source is missing"));
    }
    let params = default_params(&entries)?;
    if let Some(params) = &params {
        entries.insert(PARAMS_NAME.to_owned(), params);
    }
    entries.insert(DATA_NAME.to_owned(), &input.data_json);
    if let Some(pdf) = &input.original_pdf {
        entries.insert("original.pdf".to_owned(), pdf);
    }
    let readme = readme(input);
    entries.insert("README.txt".to_owned(), readme.as_bytes());
    let manifest = bundle_manifest(input, &entries);
    entries.insert("manifest.json".to_owned(), manifest.as_bytes());
    let sums: String = entries
        .iter()
        .map(|(path, bytes)| format!("{}  {path}\n", sha256_hex(bytes)))
        .collect();
    entries.insert("SHA256SUMS".to_owned(), sums.as_bytes());

    let bytes = archive_of(&entries)?;
    Ok(Bundle {
        bytes,
        omitted: Vec::new(),
    })
}

/// `params.json` from the manifest defaults, when a template ships none.
fn default_params(entries: &BTreeMap<String, &[u8]>) -> Result<Option<Vec<u8>>, PackageError> {
    let Some(manifest) = entries.get(MANIFEST_NAME) else {
        return Ok(None);
    };
    if entries.contains_key(PARAMS_NAME) {
        return Ok(None);
    }
    let params = Manifest::parse(manifest)?.resolve_params(None)?;
    Ok(Some(Value::Object(params).to_string().into_bytes()))
}

fn readme(input: &BundleInput) -> String {
    let standard = if input.pdf_a {
        "--pdf-standard a-2u "
    } else {
        ""
    };
    format!(
        "WordLegger source bundle\n\
         \n\
         Compiler: {}\n\
         \n\
         The document uses the built-in fonts of this compiler version and no\n\
         others, so the bundle holds no fonts.\n\
         \n\
         Unzip into an empty directory and run there, with no network access:\n\
         \n\
         typst compile --root . --ignore-system-fonts {standard}\
         --creation-timestamp {} {} out.pdf\n\
         \n\
         SHA256SUMS lists the hash of every other file.\n",
        input.compiler, input.timestamp_unix, input.main
    )
}

fn bundle_manifest(input: &BundleInput, entries: &BTreeMap<String, &[u8]>) -> String {
    let files: Vec<Value> = entries
        .iter()
        .map(|(path, bytes)| json!({ "path": path, "bytes": bytes.len(), "sha256": sha256_hex(bytes) }))
        .collect();
    json!({
        "format": 1,
        "compiler": input.compiler,
        "fonts_sha256": input.fonts_sha256,
        "font_set": {
            "source": "compiler built-in",
            "compiler": input.compiler,
            "sha256": input.fonts_sha256,
        },
        "pdf_standard": if input.pdf_a { "a-2u" } else { "plain" },
        "creation_timestamp": input.timestamp_unix,
        "main": input.main.as_str(),
        "complete": true,
        "omitted": Vec::<String>::new(),
        "files": files,
    })
    .to_string()
}
