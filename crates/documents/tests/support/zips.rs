//! Synthetic template packages, built in memory.

use std::io::{Cursor, Write};

use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

pub const MANIFEST: &str = r##"{
  "format": 1, "code": "synthetic-invoice", "doc_type": "invoice",
  "schema": { "type": "invoice", "major": 1 }, "languages": ["it", "en"],
  "name": { "it": "Sintetico", "en": "Synthetic" }, "main": "main.typ", "paper": "a4",
  "parameters": [
    { "key": "accent", "type": "colour", "default": "#1F4E79", "label": { "it": "Colore", "en": "Colour" } },
    { "key": "margin_mm", "type": "decimal", "min": "10", "max": "40", "default": "20", "label": { "it": "Margine", "en": "Margin" } },
    { "key": "copies", "type": "integer", "min": 1, "max": 3, "default": 1, "label": { "it": "Copie", "en": "Copies" } },
    { "key": "show_logo", "type": "boolean", "default": true, "label": { "it": "Logo", "en": "Logo" } },
    { "key": "layout", "type": "choice", "choices": ["compact", "standard"], "default": "standard", "label": { "it": "Disposizione", "en": "Layout" } },
    { "key": "footer", "type": "text", "max_chars": 10, "default": "", "label": { "it": "Piede", "en": "Footer" } }
  ],
  "licence": "CC0-1.0"
}"##;

pub fn valid_entries() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("template.json", MANIFEST.as_bytes().to_vec()),
        ("main.typ", b"= Synthetic\n".to_vec()),
        ("assets/logo.svg", b"<svg/>".to_vec()),
    ]
}

pub fn options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

/// The valid package plus `extra` entries.
pub fn zip_with(extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    zip_from(valid_entries().iter().chain(extra))
}

pub fn zip_from<'a>(entries: impl IntoIterator<Item = &'a (&'a str, Vec<u8>)>) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer.start_file(*name, options()).expect("entry");
        writer.write_all(bytes).expect("content");
    }
    writer.finish().expect("archive").into_inner()
}

pub fn zip_with_symlink() -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in valid_entries() {
        writer.start_file(name, options()).expect("entry");
        writer.write_all(&bytes).expect("content");
    }
    writer
        .add_symlink("link.typ", "/etc/passwd", options())
        .expect("symlink");
    writer.finish().expect("archive").into_inner()
}
