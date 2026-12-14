//! Synthetic managed files: a one-page PDF per issued invoice and a text note per
//! [`JOBS_PER_NOTE`] jobs.

use std::fmt::Write;

use sha2::{Digest, Sha256};
use wl_domain::{DomainError, FileRow, FinInvoiceRow, JobRow, RecordId};

use crate::rng::{SplitMix64, Stamps};
use crate::sizes::JOBS_PER_NOTE;

const PDF_STEMS: [&str; 4] = [
    "Fattura-città",
    "Rechnung-Müller",
    "Τιμολόγιο-Π",
    "請求書-東京",
];
const NOTE_STEMS: [&str; 4] = ["Nota-attività", "Prüfung", "Σημείωση-Π", "覚書-東京"];
const NOTE_LINES: [&str; 4] = [
    "Consegna concordata entro venerdì.",
    "Rückfrage zur Terminologie offen.",
    "Ο πελάτης ζήτησε αναθεώρηση.",
    "用語集を確認してください。",
];

pub fn files(
    seed: u64,
    invoices: &[FinInvoiceRow],
    jobs: &[JobRow],
    stamps: &mut Stamps,
) -> Result<(Vec<FileRow>, Vec<Vec<u8>>), DomainError> {
    let mut rng = SplitMix64::stream(seed, "file");
    let mut rows = Vec::new();
    let mut contents = Vec::new();
    let issued = (invoices.iter()).filter_map(|invoice| Some((invoice, invoice.issue.as_ref()?)));
    for (index, (invoice, issue)) in issued.enumerate() {
        let stem = PDF_STEMS[index % PDF_STEMS.len()];
        let text = format!(
            "{} {} {} ref {:016x}",
            invoice.code,
            invoice.currency,
            issue.posting.total_minor,
            rng.next_u64()
        );
        let bytes = pdf(&text).into_bytes();
        let name = format!("{stem}-{}.pdf", invoice.code);
        rows.push(row(
            &bytes,
            "application/pdf",
            name,
            ("invoice", invoice.id),
            stamps,
        )?);
        contents.push(bytes);
    }
    for (index, job) in jobs.iter().step_by(JOBS_PER_NOTE).enumerate() {
        let stem = NOTE_STEMS[index % NOTE_STEMS.len()];
        let text = format!(
            "Nota {}\n{}\nref {:016x}\n",
            job.code,
            rng.pick(&NOTE_LINES),
            rng.next_u64()
        );
        let bytes = text.into_bytes();
        let name = format!("{stem}-{}.txt", job.code);
        rows.push(row(&bytes, "text/plain", name, ("job", job.id), stamps)?);
        contents.push(bytes);
    }
    Ok((rows, contents))
}

fn row(
    bytes: &[u8],
    media_type: &str,
    original_name: String,
    (owner_kind, owner_id): (&str, RecordId),
    stamps: &mut Stamps,
) -> Result<FileRow, DomainError> {
    let (id, created_at) = stamps.next()?;
    Ok(FileRow {
        id,
        sha256: sha256_hex(bytes),
        byte_len: bytes.len() as u64,
        media_type: media_type.to_owned(),
        original_name,
        owner_kind: Some(owner_kind.to_owned()),
        owner_id: Some(owner_id),
        created_at,
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// A minimal PDF 1.4 showing one line of ASCII `text`, which must not contain
/// parentheses or backslashes. Byte offsets are those of the assembled text.
fn pdf(text: &str) -> String {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET\n");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut document = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::with_capacity(objects.len());
    for (number, body) in (1..).zip(&objects) {
        offsets.push(document.len());
        document += &format!("{number} 0 obj\n{body}\nendobj\n");
    }
    let table_at = document.len();
    let size = objects.len() + 1;
    document += &format!("xref\n0 {size}\n0000000000 65535 f \n");
    for offset in offsets {
        document += &format!("{offset:010} 00000 n \n");
    }
    document += &format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{table_at}\n%%EOF\n");
    document
}
