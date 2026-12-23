//! Synthetic 5D-shaped TO3000 source files for the import engine (AD-44).
//!
//! Separate from [`crate::generate`]: nothing here is called by it, and
//! `GENERATOR_VERSION` and the three pinned manifests do not depend on it.
//!
//! The table and column names are invented in the style of the legacy
//! application; they are not its schema, and no value derives from private
//! data. Output is a pure function of the code: no clock, no random source, no
//! floating point. Files are committed under `tests/fixtures/to3000/` with
//! `manifest.json`; `tests::nfr_m6_10_regenerate` compares them byte for byte.

mod csv;
mod encode;
mod extras;
mod finance;
mod money;
mod numbers;
mod parties;
mod work;

#[cfg(test)]
mod tests;

use std::fmt::{self, Write as _};

pub use csv::Layout;
pub use encode::Encoding;
pub use numbers::Locale;

use crate::attachments::sha256_hex;
use csv::Sheet;

const FORMAT: &str = "wordledger-to3000-fixture-manifest";
const FORMAT_VERSION: u32 = 1;
const GENERATOR: &str = "to3000.v1";

/// What the import engine is expected to do with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Staged through the mapping sheet.
    Mapped,
    /// Kept as opaque payload: functionality deferred.
    Opaque,
    /// Credential or access-policy table: skipped and counted.
    Excluded,
    /// An input the importer must refuse or flag (EC-52).
    Edge,
}

impl Class {
    fn label(self) -> &'static str {
        match self {
            Self::Mapped => "mapped",
            Self::Opaque => "opaque",
            Self::Excluded => "excluded",
            Self::Edge => "edge",
        }
    }
}

/// One generated file; `dir` is `source` or `edge`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub dir: &'static str,
    pub name: String,
    pub class: Class,
    pub encoding: Encoding,
    pub layout: Layout,
    pub rows: usize,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dataset {
    pub files: Vec<SourceFile>,
}

/// A fault of the generator itself, never of an input.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// A character the file's encoding cannot hold.
    Unencodable { file: String, character: char },
    /// The euro balancing invoice left its range.
    Balance,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unencodable { file, character } => {
                write!(f, "{file}: {character:?} is not in the file's encoding")
            }
            Self::Balance => f.write_str("the balancing euro invoice is out of range"),
        }
    }
}

impl std::error::Error for Error {}

impl Dataset {
    /// The committed `manifest.json`: one line per file, fixed key order.
    pub fn manifest_json(&self) -> Result<String, fmt::Error> {
        let mut out = String::new();
        writeln!(out, "{{")?;
        writeln!(out, "  \"format\": \"{FORMAT}\",")?;
        writeln!(out, "  \"format_version\": {FORMAT_VERSION},")?;
        writeln!(out, "  \"generator\": \"{GENERATOR}\",")?;
        writeln!(out, "  \"files\": [")?;
        for (position, file) in self.files.iter().enumerate() {
            let comma = if position + 1 == self.files.len() {
                ""
            } else {
                ","
            };
            writeln!(out, "    {}{comma}", file.manifest_entry()?)?;
        }
        writeln!(out, "  ]")?;
        writeln!(out, "}}")?;
        Ok(out)
    }
}

impl SourceFile {
    fn manifest_entry(&self) -> Result<String, fmt::Error> {
        let mut out = String::new();
        let eol = if self.layout.eol == "\r\n" {
            "crlf"
        } else {
            "lf"
        };
        write!(
            out,
            "{{\"dir\": \"{}\", \"name\": \"{}\", \"class\": \"{}\", \"encoding\": \"{}\", \
             \"delimiter\": \"{}\", \"eol\": \"{eol}\", \"rows\": {}, \"bytes\": {}, \"sha256\": \"{}\"}}",
            self.dir,
            self.name,
            self.class.label(),
            self.encoding.label(),
            self.layout.delimiter,
            self.rows,
            self.bytes.len(),
            sha256_hex(&self.bytes),
        )?;
        Ok(out)
    }
}

fn source(
    dir: &'static str,
    name: &str,
    class: Class,
    encoding: Encoding,
    sheet: &Sheet,
) -> Result<SourceFile, Error> {
    let name = format!("{name}.csv");
    let bytes = encoding
        .encode(&sheet.render())
        .map_err(|character| Error::Unencodable {
            file: name.clone(),
            character,
        })?;
    Ok(SourceFile {
        dir,
        name,
        class,
        encoding,
        layout: sheet.layout(),
        rows: sheet.data_rows(),
        bytes,
    })
}

/// The 14 source files and the two edge files, in a fixed order.
pub fn generate() -> Result<Dataset, Error> {
    use Class::{Excluded, Mapped, Opaque};
    use Encoding::{Cp1252, Utf8Bom, Utf16LeBom};
    let money = finance::finance()?;
    let mut files = vec![
        source(
            "source",
            "CACCESSPOLICY",
            Excluded,
            Utf8Bom,
            &extras::access_policy(),
        )?,
        source("source", "CCLIENT", Mapped, Cp1252, &parties::clients())?,
        source(
            "source",
            "CCONTACT",
            Mapped,
            Utf16LeBom,
            &parties::contacts(),
        )?,
        source(
            "source",
            "CCUSTOMFIELD",
            Opaque,
            Utf16LeBom,
            &extras::custom_fields(),
        )?,
        source("source", "CFINLINKS", Mapped, Utf8Bom, &money.links)?,
        source("source", "CINVOICE", Mapped, Cp1252, &money.invoices)?,
        source("source", "CJOB", Mapped, Cp1252, &work::jobs())?,
        source("source", "CKNOWLEDGE", Opaque, Cp1252, &extras::knowledge())?,
        source(
            "source",
            "CMAILACCOUNT",
            Excluded,
            Cp1252,
            &extras::mail_accounts(),
        )?,
        source("source", "CPAYMENT", Mapped, Utf16LeBom, &money.payments)?,
        source("source", "CPRICEITEM", Mapped, Cp1252, &work::price_items())?,
        source(
            "source",
            "CPRICELIST",
            Mapped,
            Utf8Bom,
            &work::price_lists(),
        )?,
        source("source", "CQUOTE", Mapped, Utf8Bom, &work::quotes())?,
        source(
            "source",
            "CSAVEDFILTER",
            Opaque,
            Utf8Bom,
            &extras::saved_filters(),
        )?,
    ];
    files.push(edge(
        "utf16le-no-bom",
        Encoding::Utf16LeNoBom,
        &extras::no_bom_sheet(),
    )?);
    files.push(edge(
        "cp1252-undefined-bytes",
        Encoding::Cp1252WithUndefined,
        &extras::undefined_bytes_sheet(),
    )?);
    Ok(Dataset { files })
}

fn edge(name: &str, encoding: Encoding, sheet: &Sheet) -> Result<SourceFile, Error> {
    source("edge", name, Class::Edge, encoding, sheet)
}
