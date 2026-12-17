//! Hostile packages: zip bombs, traversal, external links, macros, DTDs (NFR-M6-06).
mod xlsx_support;

use wl_tabular::{
    Cell, Column, ColumnKind, Limits, Table, TabularError,
    xlsx::{self, XlsxLimits},
};
use xlsx_support::{SHEET, bytes_of, package, rebuild, with_entry, with_replaced, zip_of};
use zip::CompressionMethod::{Deflated, Stored};

fn good() -> Vec<u8> {
    let table = Table {
        columns: vec![Column::new("a", ColumnKind::Text)],
        rows: vec![vec![Cell::Text("x".to_owned())]],
    };
    xlsx::write(&table, &Limits::default()).unwrap().bytes
}

fn read(bytes: &[u8]) -> Result<xlsx::XlsxRead, TabularError> {
    xlsx::read(bytes, &Limits::default())
}

#[test]
fn fr_other_04_xlsx_hostile() {
    // 1 001 entries.
    let names: Vec<String> = (0..1_001).map(|n| format!("pad/{n}.txt")).collect();
    let entries: Vec<(&str, &[u8], zip::CompressionMethod)> = names
        .iter()
        .map(|name| (name.as_str(), &b""[..], Stored))
        .collect();
    assert_eq!(read(&zip_of(&entries)).unwrap_err(), TabularError::TooLarge);

    // Exactly 1 000 entries are not refused for their number.
    let ok: Vec<(&str, &[u8], zip::CompressionMethod)> = names
        .iter()
        .take(1_000)
        .map(|name| (name.as_str(), &b""[..], Stored))
        .collect();
    assert_eq!(read(&zip_of(&ok)).unwrap_err(), TabularError::Malformed);

    // Traversal, absolute and backslash names.
    for name in ["../x", "xl/../../x", "/etc/x", "xl\\..\\x", "./x"] {
        assert_eq!(
            read(&with_entry(&good(), name, b"x")).unwrap_err(),
            TabularError::UnsafeEntry,
            "{name}"
        );
    }

    // External links, macros and their parts.
    for name in [
        "xl/externalLinks/externalLink1.xml",
        "xl/EXTERNALLINKS/externalLink1.xml",
        "xl/vbaProject.bin",
        "xl/vbaprojectsignature.bin",
        "xl/macrosheets/sheet1.xml",
    ] {
        assert_eq!(
            read(&with_entry(&good(), name, b"x")).unwrap_err(),
            TabularError::UnsafeEntry,
            "{name}"
        );
    }

    // A DOCTYPE in any parsed part.
    let doctype = "<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"b\">]><worksheet/>";
    for part in [SHEET, "xl/workbook.xml", "xl/styles.xml"] {
        assert_eq!(
            read(&with_replaced(&good(), part, doctype.as_bytes())).unwrap_err(),
            TabularError::UnsafeEntry,
            "{part}"
        );
    }
    let strings = package("", Some("<si><t>a</t></si>"), None, "");
    let with_dtd = with_replaced(&strings, "xl/sharedStrings.xml", doctype.as_bytes());
    assert_eq!(read(&with_dtd).unwrap_err(), TabularError::UnsafeEntry);
}

#[test]
fn fr_other_04_xlsx_hostile_relationship_to_an_external_link() {
    let rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
        <Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLink\" Target=\"file:///etc/passwd\" TargetMode=\"External\"/>\
        </Relationships>";
    let bytes = with_replaced(&good(), "xl/_rels/workbook.xml.rels", rels.as_bytes());
    assert_eq!(read(&bytes).unwrap_err(), TabularError::UnsafeEntry);
    let traversal = rels
        .replace("worksheets/sheet1.xml", "../../x.xml")
        .replace("externalLink", "other");
    let bytes = with_replaced(&good(), "xl/_rels/workbook.xml.rels", traversal.as_bytes());
    assert_eq!(read(&bytes).unwrap_err(), TabularError::UnsafeEntry);
}

#[test]
fn fr_other_04_xlsx_compression_ratio_boundary_is_exact() {
    let zeros = vec![0_u8; 2_000_000];
    let bomb = with_replaced(&good(), SHEET, &zeros);
    // The default ratio of 100 refuses a megabyte of zeros in a few kilobytes.
    assert_eq!(read(&bomb).unwrap_err(), TabularError::TooLarge);

    // The same entry passes the ratio check when the limit is just enough and
    // fails (for the content, not the ratio) one below it.
    let compressed = {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bomb)).unwrap();
        zip.by_name(SHEET).unwrap().compressed_size()
    };
    let needed = (zeros.len() as u64).div_ceil(compressed);
    let at = XlsxLimits {
        max_ratio: needed,
        ..XlsxLimits::default()
    };
    assert_eq!(
        xlsx::read_with(&bomb, &Limits::default(), &at).unwrap_err(),
        TabularError::Malformed
    );
    let below = XlsxLimits {
        max_ratio: needed - 1,
        ..XlsxLimits::default()
    };
    assert_eq!(
        xlsx::read_with(&bomb, &Limits::default(), &below).unwrap_err(),
        TabularError::TooLarge
    );
}

#[test]
fn fr_other_04_xlsx_expansion_is_counted_not_trusted() {
    // Total expansion across entries, including entries the reader never parses.
    let filler = vec![b'x'; 600];
    let archive = with_entry(&good(), "docProps/filler.txt", &filler);
    let tight = XlsxLimits {
        max_expanded: 500,
        ..XlsxLimits::default()
    };
    assert_eq!(
        xlsx::read_with(&archive, &Limits::default(), &tight).unwrap_err(),
        TabularError::TooLarge
    );
    let roomy = XlsxLimits {
        max_expanded: 1 << 20,
        ..XlsxLimits::default()
    };
    assert!(xlsx::read_with(&archive, &Limits::default(), &roomy).is_ok());

    // Shared strings have their own, smaller, ceiling.
    let strings = format!("<si><t>{}</t></si>", "s".repeat(4_000));
    let shared = package("", Some(&strings), None, "");
    let small = XlsxLimits {
        max_shared_strings: 1_000,
        ..XlsxLimits::default()
    };
    assert_eq!(
        xlsx::read_with(&shared, &Limits::default(), &small).unwrap_err(),
        TabularError::TooLarge
    );

    // A header that claims a tiny size does not shrink what is counted.
    let big = vec![b'y'; 50_000];
    let mut lying = with_entry(&good(), "docProps/big.txt", &big);
    let needle = 50_000_u32.to_le_bytes();
    let mut index = 0;
    while let Some(found) = lying[index..]
        .windows(4)
        .position(|window| window == needle)
    {
        let at = index + found;
        lying[at..at + 4].copy_from_slice(&1_u32.to_le_bytes());
        index = at + 4;
    }
    let tiny = XlsxLimits {
        max_expanded: 10_000,
        ..XlsxLimits::default()
    };
    assert!(xlsx::read_with(&lying, &Limits::default(), &tiny).is_err());
}

#[test]
fn fr_other_04_xlsx_sheet_bounds_rows_columns_and_cells() {
    let rows = |count: usize| -> String {
        (1..=count)
            .map(|n| format!("<row r=\"{n}\"><c r=\"A{n}\"><v>1</v></c></row>"))
            .collect()
    };
    let limits = Limits {
        max_rows: 5,
        ..Limits::default()
    };
    assert!(xlsx::read(&package(&rows(5), None, None, ""), &limits).is_ok());
    assert_eq!(
        xlsx::read(&package(&rows(6), None, None, ""), &limits).unwrap_err(),
        TabularError::TooLarge
    );

    // A sparse row number beyond the limit is refused without allocating it.
    let sparse = "<row r=\"1048576\"><c r=\"A1048576\"><v>1</v></c></row>";
    assert_eq!(
        read(&package(sparse, None, None, "")).unwrap_err(),
        TabularError::TooLarge
    );
    let past_excel = "<row r=\"1048577\"><c r=\"A1048577\"><v>1</v></c></row>";
    let loose = Limits {
        max_rows: usize::MAX,
        ..Limits::default()
    };
    assert_eq!(
        xlsx::read(&package(past_excel, None, None, ""), &loose).unwrap_err(),
        TabularError::TooLarge
    );

    let column_257 = "<row r=\"1\"><c r=\"IW1\"><v>1</v></c></row>";
    assert_eq!(
        read(&package(column_257, None, None, "")).unwrap_err(),
        TabularError::TooLarge
    );
    let column_256 = "<row r=\"1\"><c r=\"IV1\"><v>1</v></c></row>";
    assert_eq!(
        read(&package(column_256, None, None, "")).unwrap().rows[0].len(),
        256
    );

    let cell = format!(
        "<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>{}</t></is></c></row>",
        "z".repeat(70_000)
    );
    assert_eq!(
        read(&package(&cell, None, None, "")).unwrap_err(),
        TabularError::TooLarge
    );
}

#[test]
fn fr_other_04_xlsx_file_size_is_checked_first() {
    let tight = Limits {
        max_bytes: 100,
        ..Limits::default()
    };
    assert_eq!(
        xlsx::read(&good(), &tight).unwrap_err(),
        TabularError::TooLarge
    );
}

#[test]
fn fr_other_04_xlsx_garbage_is_malformed_not_a_panic() {
    assert_eq!(read(b"not a zip").unwrap_err(), TabularError::Malformed);
    assert_eq!(read(b"").unwrap_err(), TabularError::Malformed);
    let no_sheet = rebuild(&[("hello.txt".to_owned(), b"x".to_vec())], Deflated);
    assert_eq!(read(&no_sheet).unwrap_err(), TabularError::Malformed);
    let broken = with_replaced(&good(), SHEET, b"<worksheet><sheetData><row>");
    assert_eq!(read(&broken).unwrap_err(), TabularError::Malformed);
    let cut = &good()[..40];
    assert_eq!(read(cut).unwrap_err(), TabularError::Malformed);
    assert!(!bytes_of(&good(), SHEET).is_empty());
}
