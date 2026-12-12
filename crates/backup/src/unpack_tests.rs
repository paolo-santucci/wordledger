use std::fs;
use std::io::{self, ErrorKind, Read, Write};

use wl_application::{ArchiveManifest, AuditSeq, ExtractLimits, PlainArchive};
use wl_backend_api::BackendError;
use wl_domain::{DatasetSummary, RecordId, UtcTimestamp};

use crate::files::CopyError;
use crate::{pack, unpack};

fn built(staging: &std::path::Path) -> PlainArchive {
    fs::create_dir(staging.join("database")).unwrap();
    fs::write(staging.join("database/business.sqlite"), [7; 4096]).unwrap();
    let manifest = ArchiveManifest {
        created_at: UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap(),
        app_version: "0.1.0".to_owned(),
        schema_version: 3,
        lineage_id: RecordId::from_bytes([0xab; 16]),
        synthetic: false,
        audit_seq: AuditSeq(1),
        entries: Vec::new(),
        summary: DatasetSummary::default(),
    };
    pack::build(staging, &manifest).unwrap()
}

/// Writes a little of the entry, then finds the disk full.
fn fill_the_disk(_: &mut dyn Read, target: &mut dyn Write) -> Result<(), CopyError> {
    target.write_all(b"part").map_err(CopyError::Write)?;
    Err(CopyError::Write(io::Error::from(ErrorKind::StorageFull)))
}

#[test]
fn a_full_disk_leaves_no_extracted_file() {
    let staging = tempfile::tempdir().unwrap();
    let plain = built(staging.path());
    let dataset = staging.path().join("dataset");

    let result = unpack::extract_with(&plain, &ExtractLimits::default(), &dataset, fill_the_disk);

    assert_eq!(result, Err(BackendError::DiskFull));
    assert!(!dataset.exists());
    assert!(plain.path.exists());
}
