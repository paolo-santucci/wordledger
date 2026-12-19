//! Source inventory: what the files are, by name, hash, size, encoding and row count.
//!
//! The functions here work on bytes already read; they never open a path and
//! never write. A file name or a header name may appear in a result, a cell
//! value never does.

use std::collections::BTreeMap;
use std::fmt::Write;

use sha2::{Digest, Sha256};
use wl_backend_api::{BackendError, Inventory, Result, SourceEncoding, SourceFile, SourceFileInfo};
use wl_tabular::{Encoding, TabularError, encoding};

use crate::decode::{DecodeOptions, SourceTable, decode_table};
use crate::mapping::{Mapping, TableMapping};

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
const UTF16LE_BOM: [u8; 2] = [0xFF, 0xFE];
const UTF16BE_BOM: [u8; 2] = [0xFE, 0xFF];
/// Bytes of a file searched for the end of its header line.
const HEADER_SEARCH_BYTES: usize = 64 * 1024;
const CSV_EXTENSION: &str = ".csv";

/// Lowercase hex SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Writing to a String cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The encoding of a TO3000 file: a UTF-16LE or UTF-8 byte order mark says so;
/// a file without one is the declared legacy CP1252, unless it holds NUL bytes,
/// which only UTF-16 without a mark does (EC-52). UTF-16BE is not supported.
pub fn detect_encoding(bytes: &[u8]) -> Result<SourceEncoding> {
    if bytes.starts_with(&UTF16BE_BOM) {
        return Err(BackendError::ImportEncodingUnsupported);
    }
    if bytes.starts_with(&UTF16LE_BOM) {
        return Ok(SourceEncoding::Utf16Le);
    }
    if bytes.starts_with(&UTF8_BOM) {
        return Ok(SourceEncoding::Utf8);
    }
    if bytes.contains(&0) {
        return Err(BackendError::ImportEncodingUnsupported);
    }
    Ok(SourceEncoding::Cp1252)
}

fn tabular_encoding(encoding: SourceEncoding) -> Encoding {
    match encoding {
        SourceEncoding::Cp1252 => Encoding::Cp1252,
        SourceEncoding::Utf16Le => Encoding::Utf16Le,
        SourceEncoding::Utf8 => Encoding::Utf8,
    }
}

/// Maps a reader refusal to the contract error; the file is named by the caller.
pub(crate) fn refused(error: TabularError) -> BackendError {
    match error {
        TabularError::TooLarge => BackendError::ImportTooLarge,
        TabularError::UnsafeEntry => BackendError::ImportUnsafeEntry,
        TabularError::Encoding => BackendError::ImportEncodingUnsupported,
        TabularError::Malformed | TabularError::ShapeMismatch | TabularError::NotCanonical => {
            BackendError::InvalidValue
        }
    }
}

/// The sheet entry a file belongs to: the file name without ".csv", compared
/// without regard to ASCII case. Other extensions belong to no table.
pub(crate) fn table_for<'a>(mapping: &'a Mapping, file_name: &str) -> Option<&'a TableMapping> {
    let split = file_name.len().checked_sub(CSV_EXTENSION.len())?;
    let (stem, extension) = file_name.split_at_checked(split)?;
    if !extension.eq_ignore_ascii_case(CSV_EXTENSION) {
        return None;
    }
    mapping
        .tables
        .iter()
        .find(|table| table.source.eq_ignore_ascii_case(stem))
}

/// ';' when the header line has more of them than ',' outside quotes, else ','.
fn sniff_delimiter(bytes: &[u8], encoding: SourceEncoding) -> u8 {
    let header = header_line(bytes, encoding);
    let Ok(decoded) = encoding::decode(header, Some(tabular_encoding(encoding))) else {
        return b',';
    };
    let (mut commas, mut semicolons, mut quoted) = (0_usize, 0_usize, false);
    for ch in decoded.text.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semicolons += 1,
            _ => {}
        }
    }
    if semicolons > commas { b';' } else { b',' }
}

/// The bytes up to the first line feed, or the first [HEADER_SEARCH_BYTES].
fn header_line(bytes: &[u8], encoding: SourceEncoding) -> &[u8] {
    let window = &bytes[..bytes.len().min(HEADER_SEARCH_BYTES)];
    let end = if encoding == SourceEncoding::Utf16Le {
        let (units, _) = window.as_chunks::<2>();
        units
            .iter()
            .position(|unit| *unit == [b'\n', 0])
            .map_or(units.len() * 2, |index| index * 2 + 2)
    } else {
        window
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(window.len(), |index| index + 1)
    };
    &window[..end]
}

/// One file read once: what the inventory lists and the rows the dry run walks.
pub(crate) struct Scanned {
    pub info: SourceFileInfo,
    pub table: SourceTable,
}

/// Hashes, detects the encoding and decodes. The null markers come from the
/// mapping sheet for a mapped table and are empty for any other file.
pub(crate) fn scan(file: &SourceFile, null_markers: BTreeMap<String, String>) -> Result<Scanned> {
    let source_encoding = detect_encoding(&file.bytes)?;
    let options = DecodeOptions {
        encoding: Some(tabular_encoding(source_encoding)),
        delimiter: sniff_delimiter(&file.bytes, source_encoding),
        column_null_markers: null_markers,
        ..DecodeOptions::default()
    };
    let table = decode_table(&file.bytes, &options).map_err(refused)?;
    let info = SourceFileInfo {
        name: file.name.clone(),
        sha256: sha256_hex(&file.bytes),
        len: file.bytes.len() as u64,
        encoding: source_encoding,
        rows: table.rows.len() as u64,
    };
    Ok(Scanned { info, table })
}

/// The files in name order, so that a result does not depend on how they arrived.
pub(crate) fn by_name(files: &[SourceFile]) -> Vec<&SourceFile> {
    let mut ordered: Vec<&SourceFile> = files.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    ordered
}

/// Reads and hashes the files. Files whose name the sheet does not know are
/// listed in `unknown_files`; they are still hashed, so that a later change shows.
pub fn inventory(files: &[SourceFile], mapping: &Mapping) -> Result<Inventory> {
    let mut listed = Vec::with_capacity(files.len());
    let mut unknown_files = Vec::new();
    for file in by_name(files) {
        if table_for(mapping, &file.name).is_none() {
            unknown_files.push(file.name.clone());
        }
        listed.push(scan(file, BTreeMap::new())?.info);
    }
    Ok(Inventory {
        files: listed,
        unknown_files,
    })
}

/// A difference between the recorded inventory and the files now in hand, in
/// name, count, size or hash, is `MIGRATION_SOURCE_CHANGED`.
pub fn verify_unchanged(recorded: &Inventory, files: &[SourceFile]) -> Result<()> {
    let ordered = by_name(files);
    let same = ordered.len() == recorded.files.len()
        && ordered.iter().zip(&recorded.files).all(|(file, known)| {
            file.name == known.name
                && file.bytes.len() as u64 == known.len
                && sha256_hex(&file.bytes) == known.sha256
        });
    if same {
        Ok(())
    } else {
        Err(BackendError::MigrationSourceChanged)
    }
}
