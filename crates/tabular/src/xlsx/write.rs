//! The one-sheet package: inline strings, quotePrefix for anything a
//! spreadsheet would execute, typed numbers and dates.

use std::{
    borrow::Cow,
    io::{Cursor, Write},
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{CellRef, SHEET_MAX_ROWS, XlsxWrite, calendar, escape, number};
use crate::{
    Cell, ColumnKind, Table,
    limits::{Limits, TabularError},
    neutralise,
};

const STYLE_QUOTE_PREFIX: u8 = 1;
const STYLE_DATE: u8 = 2;

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const DOC_RELS_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";

/// A value ready to be placed in a sheet cell.
enum Value<'a> {
    Text(&'a str),
    Number(&'a str),
    Serial(u32),
}

pub(super) fn write(table: &Table, limits: &Limits) -> Result<XlsxWrite, TabularError> {
    table.check(limits)?;
    limits.check_columns(sheet_width(table))?;
    if table.rows.len() + 1 > SHEET_MAX_ROWS {
        return Err(TabularError::TooLarge);
    }
    let mut sheet = SheetWriter::new(limits);
    sheet.header(table)?;
    for row in &table.rows {
        sheet.data_row(row)?;
    }
    let (xml, written_as_text) = sheet.finish()?;
    let bytes = package(&xml)?;
    limits.check_bytes(bytes.len())?;
    Ok(XlsxWrite {
        bytes,
        written_as_text,
    })
}

fn sheet_width(table: &Table) -> usize {
    table
        .columns
        .iter()
        .map(|column| {
            if column.kind == ColumnKind::Money {
                2
            } else {
                1
            }
        })
        .sum()
}

struct SheetWriter<'a> {
    limits: &'a Limits,
    xml: String,
    row: usize,
    column: usize,
    as_text: Vec<CellRef>,
}

impl<'a> SheetWriter<'a> {
    fn new(limits: &'a Limits) -> Self {
        let xml = format!("{XML_DECLARATION}<worksheet xmlns=\"{MAIN_NS}\"><sheetData>");
        Self {
            limits,
            xml,
            row: 0,
            column: 0,
            as_text: Vec::new(),
        }
    }

    fn finish(mut self) -> Result<(String, Vec<CellRef>), TabularError> {
        self.xml.push_str("</sheetData></worksheet>");
        self.limits.check_bytes(self.xml.len())?;
        Ok((self.xml, self.as_text))
    }

    fn header(&mut self, table: &Table) -> Result<(), TabularError> {
        self.begin_row();
        for column in &table.columns {
            self.cell(Value::Text(&column.name))?;
            if column.kind == ColumnKind::Money {
                self.cell(Value::Text(&format!("{}_currency", column.name)))?;
            }
        }
        self.end_row()
    }

    fn data_row(&mut self, row: &[Cell]) -> Result<(), TabularError> {
        self.begin_row();
        for cell in row {
            self.data_cell(cell)?;
        }
        self.end_row()
    }

    fn data_cell(&mut self, cell: &Cell) -> Result<(), TabularError> {
        match cell {
            Cell::Empty => {
                self.column += 1;
                Ok(())
            }
            Cell::Text(text) => self.cell(Value::Text(text)),
            Cell::Decimal(amount) => self.decimal(amount),
            Cell::Date(date) => self.date(date),
            Cell::Money { amount, currency } => {
                self.decimal(amount)?;
                if !neutralise::is_currency_code(currency) {
                    return Err(TabularError::NotCanonical);
                }
                self.cell(Value::Text(currency))
            }
        }
    }

    fn decimal(&mut self, amount: &str) -> Result<(), TabularError> {
        if !neutralise::is_canonical_decimal(amount) {
            return Err(TabularError::NotCanonical);
        }
        if number::significant_digits(amount) > number::EXACT_DIGITS {
            self.report_text();
            return self.cell(Value::Text(amount));
        }
        self.cell(Value::Number(amount))
    }

    fn date(&mut self, date: &str) -> Result<(), TabularError> {
        match calendar::to_serial(date)? {
            Some(serial) => self.cell(Value::Serial(serial)),
            None => {
                self.report_text();
                self.cell(Value::Text(date))
            }
        }
    }

    /// The next cell, which is about to be written, as a typed value kept as text.
    fn report_text(&mut self) {
        self.as_text.push(CellRef {
            row: self.row,
            column: self.column + 1,
        });
    }

    fn begin_row(&mut self) {
        self.row += 1;
        self.column = 0;
        self.xml.push_str(&format!("<row r=\"{}\">", self.row));
    }

    fn end_row(&mut self) -> Result<(), TabularError> {
        self.xml.push_str("</row>");
        self.limits.check_bytes(self.xml.len())
    }

    fn cell(&mut self, value: Value<'_>) -> Result<(), TabularError> {
        self.column += 1;
        let reference = format!("{}{}", column_letters(self.column), self.row);
        match value {
            Value::Text(text) => {
                self.limits.check_cell(text.len())?;
                let style = match neutralise::text(text) {
                    Cow::Owned(_) => format!(" s=\"{STYLE_QUOTE_PREFIX}\""),
                    Cow::Borrowed(_) => String::new(),
                };
                self.xml.push_str(&format!(
                    "<c r=\"{reference}\" t=\"inlineStr\"{style}><is><t xml:space=\"preserve\">"
                ));
                escape::push_content(&mut self.xml, text);
                self.xml.push_str("</t></is></c>");
            }
            Value::Number(digits) => {
                self.xml
                    .push_str(&format!("<c r=\"{reference}\"><v>{digits}</v></c>"));
            }
            Value::Serial(serial) => {
                self.xml.push_str(&format!(
                    "<c r=\"{reference}\" s=\"{STYLE_DATE}\"><v>{serial}</v></c>"
                ));
            }
        }
        Ok(())
    }
}

/// 1 is A, 26 is Z, 27 is AA.
fn column_letters(mut column: usize) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.push(b'A' + (column % 26) as u8);
        column /= 26;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_default()
}

fn package(sheet: &str) -> Result<Vec<u8>, TabularError> {
    let parts: [(&str, String); 6] = [
        ("[Content_Types].xml", content_types()),
        ("_rels/.rels", package_rels()),
        ("xl/workbook.xml", workbook()),
        ("xl/_rels/workbook.xml.rels", workbook_rels()),
        ("xl/styles.xml", styles()),
        ("xl/worksheets/sheet1.xml", sheet.to_owned()),
    ];
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in &parts {
        zip.start_file(*name, options)
            .map_err(|_| TabularError::Malformed)?;
        zip.write_all(content.as_bytes())
            .map_err(|_| TabularError::Malformed)?;
    }
    let cursor = zip.finish().map_err(|_| TabularError::Malformed)?;
    Ok(cursor.into_inner())
}

fn content_types() -> String {
    format!(
        "{XML_DECLARATION}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
         </Types>"
    )
}

fn package_rels() -> String {
    format!(
        "{XML_DECLARATION}<Relationships xmlns=\"{PACKAGE_RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{DOC_RELS_NS}/officeDocument\" Target=\"xl/workbook.xml\"/>\
         </Relationships>"
    )
}

fn workbook() -> String {
    format!(
        "{XML_DECLARATION}<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{DOC_RELS_NS}\">\
         <sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    )
}

fn workbook_rels() -> String {
    format!(
        "{XML_DECLARATION}<Relationships xmlns=\"{PACKAGE_RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{DOC_RELS_NS}/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{DOC_RELS_NS}/styles\" Target=\"styles.xml\"/>\
         </Relationships>"
    )
}

/// Style 0 is the default, 1 is text with `quotePrefix`, 2 is an ISO date.
fn styles() -> String {
    format!(
        "{XML_DECLARATION}<styleSheet xmlns=\"{MAIN_NS}\">\
         <numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"yyyy\\-mm\\-dd\"/></numFmts>\
         <fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
         <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\
         <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
         <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
         <cellXfs count=\"3\">\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
         <xf numFmtId=\"49\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\" quotePrefix=\"1\"/>\
         <xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\
         </cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>"
    )
}
