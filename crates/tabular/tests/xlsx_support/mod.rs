//! Builders for XLSX packages the tests read back. Not a test binary.
#![allow(dead_code)]

use std::io::{Cursor, Read, Write};

use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const SHEET: &str = "xl/worksheets/sheet1.xml";

pub fn options(method: CompressionMethod) -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(method)
}

/// A ZIP with the given (name, bytes, method) entries.
pub fn zip_of(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data, method) in entries {
        writer.start_file(*name, options(*method)).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// Every (name, bytes) entry of an archive.
pub fn entries_of(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = ZipArchive::new(Cursor::new(archive)).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut file = zip.by_index(index).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            (file.name().unwrap().into_owned(), data)
        })
        .collect()
}

/// The archive with one more entry (stored, so its size is exact).
pub fn with_entry(archive: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
    let mut entries = entries_of(archive);
    entries.push((name.to_owned(), data.to_vec()));
    rebuild(&entries, CompressionMethod::Stored)
}

/// The archive with the named entry's bytes replaced.
pub fn with_replaced(archive: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
    let mut entries = entries_of(archive);
    let entry = entries.iter_mut().find(|(entry, _)| entry == name).unwrap();
    entry.1 = data.to_vec();
    rebuild(&entries, CompressionMethod::Deflated)
}

pub fn rebuild(entries: &[(String, Vec<u8>)], method: CompressionMethod) -> Vec<u8> {
    let borrowed: Vec<(&str, &[u8], CompressionMethod)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.as_slice(), method))
        .collect();
    zip_of(&borrowed)
}

pub fn bytes_of(archive: &[u8], name: &str) -> Vec<u8> {
    entries_of(archive)
        .into_iter()
        .find(|(entry, _)| entry == name)
        .unwrap()
        .1
}

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const DOC_RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A hand-made package such as another producer would write: the sheet XML,
/// optional shared strings, optional styles and extra workbook attributes.
pub fn package(
    sheet_data: &str,
    shared_strings: Option<&str>,
    styles: Option<&str>,
    workbook_pr: &str,
) -> Vec<u8> {
    let workbook = format!(
        "<?xml version=\"1.0\"?><workbook xmlns=\"{MAIN}\" xmlns:r=\"{DOC_RELS}\">{workbook_pr}\
         <sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    );
    let rels = format!(
        "<?xml version=\"1.0\"?><Relationships xmlns=\"{RELS}\">\
         <Relationship Id=\"rId1\" Type=\"{DOC_RELS}/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>"
    );
    let sheet = format!(
        "<?xml version=\"1.0\"?><worksheet xmlns=\"{MAIN}\"><sheetData>{sheet_data}</sheetData></worksheet>"
    );
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", rels.into_bytes()),
        (SHEET, sheet.into_bytes()),
    ];
    if let Some(strings) = shared_strings {
        let xml = format!("<?xml version=\"1.0\"?><sst xmlns=\"{MAIN}\">{strings}</sst>");
        entries.push(("xl/sharedStrings.xml", xml.into_bytes()));
    }
    if let Some(styles) = styles {
        let xml =
            format!("<?xml version=\"1.0\"?><styleSheet xmlns=\"{MAIN}\">{styles}</styleSheet>");
        entries.push(("xl/styles.xml", xml.into_bytes()));
    }
    let borrowed: Vec<(&str, &[u8], CompressionMethod)> = entries
        .iter()
        .map(|(name, data)| (*name, data.as_slice(), CompressionMethod::Deflated))
        .collect();
    zip_of(&borrowed)
}
