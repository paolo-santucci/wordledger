//! FR-MIG-01: decoding keeps NULL, empty and text apart, in every encoding.

use wl_migration::decode::{DecodeOptions, SourceValue, decode_table};
use wl_tabular::Encoding;

const CSV: &str =
    "id,name,total,note\r\nC-0042,Caff\u{e8} \"Sole\" \u{20ac},12.50,\r\nC-0043,NULL,?,\"a,b\"\r\n";

fn cp1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '\u{20ac}' => 0x80,
            c if (c as u32) < 0x100 => c as u32 as u8,
            other => panic!("not CP1252: {other}"),
        })
        .collect()
}

fn utf16le_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn utf8_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

fn declared_cp1252() -> DecodeOptions {
    DecodeOptions {
        encoding: Some(Encoding::Cp1252),
        ..DecodeOptions::default()
    }
}

#[test]
fn fr_mig_01_decode_cp1252_keeps_euro_and_quotes() {
    let table = decode_table(&cp1252(CSV), &declared_cp1252()).unwrap();
    assert_eq!(table.header, ["id", "name", "total", "note"]);
    assert_eq!(
        table.rows[0].values[1],
        SourceValue::Text("Caff\u{e8} \"Sole\" \u{20ac}".to_owned())
    );
    assert!(table.undefined_bytes.is_empty());
}

#[test]
fn fr_mig_01_decode_utf16le_equals_utf8_row_by_row() {
    let utf8 = decode_table(&utf8_bom(CSV), &DecodeOptions::default()).unwrap();
    let utf16 = decode_table(&utf16le_bom(CSV), &DecodeOptions::default()).unwrap();
    let cp = decode_table(&cp1252(CSV), &declared_cp1252()).unwrap();
    assert_eq!(utf8, utf16);
    assert_eq!(utf8, cp);
}

#[test]
fn fr_mig_01_decode_empty_null_and_question_mark_stay_distinct() {
    let table = decode_table(CSV.as_bytes(), &DecodeOptions::default()).unwrap();
    assert_eq!(table.rows[0].values[3], SourceValue::Empty);
    assert_eq!(table.rows[1].values[1], SourceValue::Null);
    assert_eq!(table.rows[1].values[2], SourceValue::Text("?".to_owned()));
    assert_eq!(table.rows[1].values[3], SourceValue::Text("a,b".to_owned()));
}

#[test]
fn fr_mig_01_decode_per_column_null_marker() {
    let mut options = DecodeOptions::default();
    options
        .column_null_markers
        .insert("total".to_owned(), "?".to_owned());
    let table = decode_table(CSV.as_bytes(), &options).unwrap();
    assert_eq!(table.rows[1].values[2], SourceValue::Null);
    // the default marker still applies elsewhere
    assert_eq!(table.rows[1].values[1], SourceValue::Null);
}

#[test]
fn fr_mig_01_decode_source_identifiers_survive_unchanged() {
    let table = decode_table(CSV.as_bytes(), &DecodeOptions::default()).unwrap();
    assert_eq!(
        table.rows[0].values[0],
        SourceValue::Text("C-0042".to_owned())
    );
    assert_eq!(table.rows[0].number, 1);
    assert_eq!(table.rows[1].number, 2);
}

#[test]
fn fr_mig_01_decode_flags_undefined_cp1252_bytes() {
    let mut bytes = cp1252("id\r\nA");
    bytes.push(0x81);
    let table = decode_table(&bytes, &declared_cp1252()).unwrap();
    assert_eq!(table.undefined_bytes.len(), 1);
    assert_eq!(table.undefined_bytes[0].byte, 0x81);
}

#[test]
fn fr_mig_01_decode_refuses_unsound_input() {
    let ragged = "a,b\r\n1\r\n";
    assert!(decode_table(ragged.as_bytes(), &DecodeOptions::default()).is_err());
    let duplicate = "a,a\r\n1,2\r\n";
    assert!(decode_table(duplicate.as_bytes(), &DecodeOptions::default()).is_err());
    assert!(decode_table(b"", &DecodeOptions::default()).is_err());
    // UTF-16LE without a BOM and not declared is not guessed
    let no_bom: Vec<u8> = "a,b\r\n1,2\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(decode_table(&no_bom, &DecodeOptions::default()).is_err());
}
