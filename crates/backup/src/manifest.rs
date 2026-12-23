//! `manifest.json`: keys in the order of the fields below, integers that may
//! grow as decimal strings, LF line ends.

use serde::{Deserialize, Serialize};
use wl_application::{ArchiveManifest, AuditSeq, ManifestEntry};
use wl_backend_api::{ArchiveRejection, BackendError, Result};
use wl_domain::{DatasetSummary, RecordId, UtcTimestamp};

use crate::files::rejected;
use crate::layout;

const FORMAT: &str = "wordledger-archive";
/// The identifier archives carried before the application was renamed; they
/// stay readable, so a backup made earlier can still be restored.
const LEGACY_FORMAT: &str = "wordlegger-archive";
const FORMAT_VERSION: u32 = 1;
const EMPTY: &str = "empty";
const EXCLUDED: [&str; 3] = ["access.sqlite", "profile.sqlite", "identity"];

/// Read before the rest, so that a newer format is named as such.
#[derive(Deserialize)]
struct Header {
    format: String,
    format_version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    format_version: u32,
    created_at: UtcTimestamp,
    app_version: String,
    schema_version: u32,
    lineage_id: RecordId,
    synthetic: bool,
    audit_seq: String,
    entries: Vec<Entry>,
    sections: Sections,
    summary: DatasetSummary,
    excluded: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    size: String,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sections {
    documents: String,
    templates: String,
    assets: String,
    legacy: String,
}

impl Sections {
    fn empty() -> Self {
        let [documents, templates, assets, legacy] = layout::EMPTY_SECTIONS.map(|_| EMPTY.into());
        Self {
            documents,
            templates,
            assets,
            legacy,
        }
    }

    fn all_empty(&self) -> bool {
        [&self.documents, &self.templates, &self.assets, &self.legacy]
            .iter()
            .all(|section| *section == EMPTY)
    }
}

/// `entries` replace those of `manifest` and must be sorted by path.
pub(crate) fn encode(manifest: &ArchiveManifest, entries: &[ManifestEntry]) -> Result<Vec<u8>> {
    let document = Document {
        format: FORMAT.to_owned(),
        format_version: FORMAT_VERSION,
        created_at: manifest.created_at,
        app_version: manifest.app_version.clone(),
        schema_version: manifest.schema_version,
        lineage_id: manifest.lineage_id,
        synthetic: manifest.synthetic,
        audit_seq: manifest.audit_seq.0.to_string(),
        entries: entries
            .iter()
            .map(|entry| Entry {
                path: entry.path.clone(),
                size: entry.size.to_string(),
                sha256: entry.sha256.clone(),
            })
            .collect(),
        sections: Sections::empty(),
        summary: manifest.summary.clone(),
        excluded: EXCLUDED.map(str::to_owned).to_vec(),
    };
    let mut bytes = serde_json::to_vec_pretty(&document).map_err(|_| BackendError::InvalidValue)?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub(crate) fn decode(bytes: &[u8]) -> Result<ArchiveManifest> {
    let invalid = || rejected(ArchiveRejection::ManifestInvalid);
    let header: Header = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if header.format != FORMAT && header.format != LEGACY_FORMAT {
        return Err(invalid());
    }
    if header.format_version != FORMAT_VERSION {
        return Err(rejected(ArchiveRejection::UnsupportedFormatVersion));
    }
    let document: Document = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if !document.sections.all_empty() {
        return Err(invalid());
    }
    let audit_seq = document.audit_seq.parse().map_err(|_| invalid())?;
    Ok(ArchiveManifest {
        created_at: document.created_at,
        app_version: document.app_version,
        schema_version: document.schema_version,
        lineage_id: document.lineage_id,
        synthetic: document.synthetic,
        audit_seq: AuditSeq(audit_seq),
        entries: decode_entries(document.entries, document.synthetic)?,
        summary: document.summary,
    })
}

/// Paths must be allowed, sorted and unique.
fn decode_entries(entries: Vec<Entry>, synthetic: bool) -> Result<Vec<ManifestEntry>> {
    let sorted = entries.windows(2).all(|pair| pair[0].path < pair[1].path);
    if !sorted {
        return Err(rejected(ArchiveRejection::ManifestInvalid));
    }
    entries
        .into_iter()
        .map(|entry| {
            if !layout::is_entry(&entry.path, synthetic) {
                return Err(rejected(ArchiveRejection::ForbiddenContent));
            }
            let size = entry.size.parse();
            Ok(ManifestEntry {
                size: size.map_err(|_| rejected(ArchiveRejection::ManifestInvalid))?,
                path: entry.path,
                sha256: entry.sha256,
            })
        })
        .collect()
}
