//! Workbook, relationships, styles, shared strings and the first sheet.

use std::collections::HashMap;

use quick_xml::{
    XmlVersion,
    escape::resolve_predefined_entity,
    events::{BytesStart, Event},
    name::LocalName,
};

use super::{
    SHEET_MAX_ROWS, XlsxCell, XlsxLimits, XlsxRead, calendar, escape, number,
    package::{Package, resolve_target},
};
use crate::{
    limits::{Limits, TabularError},
    neutralise,
};

const WORKBOOK: &str = "xl/workbook.xml";
const WORKBOOK_RELS: &str = "xl/_rels/workbook.xml.rels";
const STYLES: &str = "xl/styles.xml";
const SHARED_STRINGS: &str = "xl/sharedStrings.xml";

/// Sheet cell references have at most three letters (A..XFD).
const MAX_REF_LETTERS: usize = 3;

pub(super) fn read(
    bytes: &[u8],
    limits: &Limits,
    container: &XlsxLimits,
) -> Result<XlsxRead, TabularError> {
    limits.check_bytes(bytes.len())?;
    let mut package = Package::open(bytes, container)?;
    let workbook = read_workbook(&mut package)?;
    let sheet_path = read_sheet_path(&mut package, &workbook.first_sheet)?;
    let styles = if package.has(STYLES) {
        read_styles(&mut package)?
    } else {
        Vec::new()
    };
    let strings = if package.has(SHARED_STRINGS) {
        read_shared_strings(&mut package, container.max_shared_strings)?
    } else {
        Vec::new()
    };
    let sheet = SheetContext {
        strings: &strings,
        styles: &styles,
        epoch_1904: workbook.epoch_1904,
        limits,
    };
    let mut rows = read_sheet(&mut package, &sheet_path, &sheet)?;
    package.drain_rest()?;
    pad(&mut rows);
    Ok(XlsxRead {
        rows,
        sheet_count: workbook.sheet_count,
    })
}

fn pad(rows: &mut [Vec<XlsxCell>]) {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    for row in rows {
        row.resize(width, XlsxCell::Empty);
    }
}

fn malformed<E>(_: E) -> TabularError {
    TabularError::Malformed
}

/// The value of the attribute whose local name is `local`.
fn attribute(start: &BytesStart<'_>, local: &str) -> Result<Option<String>, TabularError> {
    for attribute in start.attributes() {
        let attribute = attribute.map_err(malformed)?;
        if name_of(attribute.key.local_name()) == local.as_bytes() {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(malformed)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

fn is_true(value: Option<String>) -> bool {
    matches!(value.as_deref(), Some("1" | "true"))
}

fn name_of(name: LocalName<'_>) -> Vec<u8> {
    let text: &str = name.as_ref();
    text.as_bytes().to_vec()
}

fn local_name(start: &BytesStart<'_>) -> Vec<u8> {
    name_of(start.local_name())
}

/// Appends the text an event carries, resolving character and predefined
/// entity references. Custom entities need a DTD, which is refused earlier.
fn push_event_text(event: &Event<'_>, out: &mut String) -> Result<(), TabularError> {
    match event {
        Event::Text(text) => out.push_str(&text.xml10_content()),
        Event::CData(data) => out.push_str(&data.xml10_content()),
        Event::GeneralRef(reference) => {
            if let Some(character) = reference.resolve_char_ref().map_err(malformed)? {
                out.push(character);
            } else {
                let name: &str = reference;
                out.push_str(resolve_predefined_entity(name).ok_or(TabularError::Malformed)?);
            }
        }
        _ => {}
    }
    Ok(())
}

struct Workbook {
    first_sheet: String,
    sheet_count: usize,
    epoch_1904: bool,
}

fn read_workbook(package: &mut Package<'_>) -> Result<Workbook, TabularError> {
    let mut first_sheet = None;
    let mut sheet_count = 0;
    let mut epoch_1904 = false;
    package.parse_xml(WORKBOOK, u64::MAX, |event| {
        if let Event::Start(start) = event {
            match local_name(start).as_slice() {
                b"workbookPr" => epoch_1904 = is_true(attribute(start, "date1904")?),
                b"sheet" => {
                    sheet_count += 1;
                    if first_sheet.is_none() {
                        first_sheet = attribute(start, "id")?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok(Workbook {
        first_sheet: first_sheet.ok_or(TabularError::Malformed)?,
        sheet_count,
        epoch_1904,
    })
}

/// The part path the relationship `id` points at. External targets and
/// external-link or macro relationships are refused.
fn read_sheet_path(package: &mut Package<'_>, id: &str) -> Result<String, TabularError> {
    let mut target = None;
    package.parse_xml(WORKBOOK_RELS, u64::MAX, |event| {
        let Event::Start(start) = event else {
            return Ok(());
        };
        if local_name(start) != b"Relationship" {
            return Ok(());
        }
        let kind = attribute(start, "Type")?
            .unwrap_or_default()
            .to_ascii_lowercase();
        let external = attribute(start, "TargetMode")?
            .is_some_and(|mode| mode.eq_ignore_ascii_case("external"));
        if external || kind.contains("externallink") || kind.contains("vbaproject") {
            return Err(TabularError::UnsafeEntry);
        }
        if attribute(start, "Id")?.as_deref() == Some(id) {
            let raw = attribute(start, "Target")?.ok_or(TabularError::Malformed)?;
            target = Some(resolve_target(&raw)?);
        }
        Ok(())
    })?;
    target.ok_or(TabularError::Malformed)
}

/// What a cell's style says about its value.
#[derive(Debug, Clone, Copy, Default)]
struct CellStyle {
    is_date: bool,
    quote_prefix: bool,
}

fn read_styles(package: &mut Package<'_>) -> Result<Vec<CellStyle>, TabularError> {
    let mut codes: HashMap<u32, String> = HashMap::new();
    let mut formats: Vec<(u32, bool)> = Vec::new();
    let mut in_cell_xfs = false;
    package.parse_xml(STYLES, u64::MAX, |event| {
        match event {
            Event::Start(start) => match local_name(start).as_slice() {
                b"numFmt" => {
                    let id = attribute(start, "numFmtId")?.and_then(|id| id.parse().ok());
                    if let (Some(id), Some(code)) = (id, attribute(start, "formatCode")?) {
                        codes.insert(id, code);
                    }
                }
                b"cellXfs" => in_cell_xfs = true,
                b"xf" if in_cell_xfs => {
                    let id = attribute(start, "numFmtId")?
                        .and_then(|id| id.parse().ok())
                        .unwrap_or(0);
                    formats.push((id, is_true(attribute(start, "quotePrefix")?)));
                }
                _ => {}
            },
            Event::End(end) if name_of(end.local_name()) == b"cellXfs" => in_cell_xfs = false,
            _ => {}
        }
        Ok(())
    })?;
    Ok(formats
        .into_iter()
        .map(|(id, quote_prefix)| CellStyle {
            is_date: is_date_format(id, &codes),
            quote_prefix,
        })
        .collect())
}

fn is_date_format(id: u32, codes: &HashMap<u32, String>) -> bool {
    match codes.get(&id) {
        Some(code) => has_date_token(code),
        None => matches!(id, 14..=17 | 22 | 27..=36 | 50..=58),
    }
}

/// A `y` or `d` outside quotes, brackets and escapes.
fn has_date_token(code: &str) -> bool {
    let mut characters = code.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => characters
                .by_ref()
                .take_while(|next| *next != '"')
                .for_each(drop),
            '[' => characters
                .by_ref()
                .take_while(|next| *next != ']')
                .for_each(drop),
            '\\' | '_' | '*' => {
                characters.next();
            }
            'y' | 'Y' | 'd' | 'D' => return true,
            _ => {}
        }
    }
    false
}

fn read_shared_strings(
    package: &mut Package<'_>,
    ceiling: u64,
) -> Result<Vec<String>, TabularError> {
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut in_text = false;
    let mut phonetic_depth = 0_u32;
    package.parse_xml(SHARED_STRINGS, ceiling, |event| {
        match event {
            Event::Start(start) => match local_name(start).as_slice() {
                b"si" => current.clear(),
                b"rPh" => phonetic_depth += 1,
                b"t" => in_text = true,
                _ => {}
            },
            Event::End(end) => match name_of(end.local_name()).as_slice() {
                b"si" => strings.push(std::mem::take(&mut current)),
                b"rPh" => phonetic_depth = phonetic_depth.saturating_sub(1),
                b"t" => in_text = false,
                _ => {}
            },
            other if in_text && phonetic_depth == 0 => push_event_text(other, &mut current)?,
            _ => {}
        }
        Ok(())
    })?;
    Ok(strings)
}

struct SheetContext<'a> {
    strings: &'a [String],
    styles: &'a [CellStyle],
    epoch_1904: bool,
    limits: &'a Limits,
}

/// What the text events currently belong to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture {
    Nothing,
    Value,
    Inline,
}

#[derive(Default)]
struct PendingCell {
    column: usize,
    kind: String,
    style: CellStyle,
    value: String,
    inline: String,
}

struct SheetReader<'a> {
    context: &'a SheetContext<'a>,
    row_cap: usize,
    rows: Vec<Vec<XlsxCell>>,
    row: Option<Vec<XlsxCell>>,
    last_row: usize,
    cell: Option<PendingCell>,
    capture: Capture,
    phonetic_depth: u32,
    in_inline: bool,
}

fn read_sheet(
    package: &mut Package<'_>,
    path: &str,
    context: &SheetContext<'_>,
) -> Result<Vec<Vec<XlsxCell>>, TabularError> {
    let mut reader = SheetReader {
        context,
        row_cap: context.limits.max_rows.min(SHEET_MAX_ROWS),
        rows: Vec::new(),
        row: None,
        last_row: 0,
        cell: None,
        capture: Capture::Nothing,
        phonetic_depth: 0,
        in_inline: false,
    };
    package.parse_xml(path, u64::MAX, |event| reader.event(event))?;
    Ok(reader.rows)
}

impl SheetReader<'_> {
    fn event(&mut self, event: &Event<'_>) -> Result<(), TabularError> {
        match event {
            Event::Start(start) => self.start(start),
            Event::End(end) => self.end(&name_of(end.local_name())),
            other => self.text(other),
        }
    }

    fn start(&mut self, start: &BytesStart<'_>) -> Result<(), TabularError> {
        match local_name(start).as_slice() {
            b"row" => self.start_row(start),
            b"c" => self.start_cell(start),
            b"v" if self.cell.is_some() => {
                self.capture = Capture::Value;
                Ok(())
            }
            b"is" => {
                self.in_inline = true;
                Ok(())
            }
            b"rPh" => {
                self.phonetic_depth += 1;
                Ok(())
            }
            b"t" if self.in_inline && self.phonetic_depth == 0 => {
                self.capture = Capture::Inline;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn end(&mut self, name: &[u8]) -> Result<(), TabularError> {
        match name {
            b"row" => {
                if let Some(row) = self.row.take() {
                    self.rows.push(row);
                }
            }
            b"c" => return self.end_cell(),
            b"v" | b"t" => self.capture = Capture::Nothing,
            b"is" => self.in_inline = false,
            b"rPh" => self.phonetic_depth = self.phonetic_depth.saturating_sub(1),
            _ => {}
        }
        Ok(())
    }

    fn text(&mut self, event: &Event<'_>) -> Result<(), TabularError> {
        let (Some(cell), capture) = (self.cell.as_mut(), self.capture) else {
            return Ok(());
        };
        let buffer = match capture {
            Capture::Nothing => return Ok(()),
            Capture::Value => &mut cell.value,
            Capture::Inline => &mut cell.inline,
        };
        push_event_text(event, buffer)?;
        self.context.limits.check_cell(buffer.len())
    }

    fn start_row(&mut self, start: &BytesStart<'_>) -> Result<(), TabularError> {
        let number = match attribute(start, "r")? {
            Some(raw) => raw.parse::<usize>().map_err(malformed)?,
            None => self.last_row + 1,
        };
        if number > self.row_cap {
            return Err(TabularError::TooLarge);
        }
        if number <= self.last_row {
            return Err(TabularError::Malformed);
        }
        self.rows.resize_with(number - 1, Vec::new);
        self.last_row = number;
        self.row = Some(Vec::new());
        Ok(())
    }

    fn start_cell(&mut self, start: &BytesStart<'_>) -> Result<(), TabularError> {
        let row = self.row.as_ref().ok_or(TabularError::Malformed)?;
        let column = match attribute(start, "r")? {
            Some(reference) => column_of(&reference)?,
            None => row.len(),
        };
        if column < row.len() {
            return Err(TabularError::Malformed);
        }
        self.context.limits.check_columns(column + 1)?;
        let style = attribute(start, "s")?
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| self.context.styles.get(index).copied())
            .unwrap_or_default();
        self.cell = Some(PendingCell {
            column,
            kind: attribute(start, "t")?.unwrap_or_default(),
            style,
            ..PendingCell::default()
        });
        Ok(())
    }

    fn end_cell(&mut self) -> Result<(), TabularError> {
        let (Some(cell), Some(row)) = (self.cell.take(), self.row.as_mut()) else {
            return Err(TabularError::Malformed);
        };
        let column = cell.column;
        let converted = convert(cell, self.context)?;
        row.resize(column, XlsxCell::Empty);
        row.push(converted);
        Ok(())
    }
}

/// `A` is 0, `Z` 25, `AA` 26; the row digits after the letters are ignored.
fn column_of(reference: &str) -> Result<usize, TabularError> {
    let letters: Vec<u8> = reference
        .bytes()
        .take_while(u8::is_ascii_alphabetic)
        .collect();
    if letters.is_empty() || letters.len() > MAX_REF_LETTERS {
        return Err(TabularError::Malformed);
    }
    let index = letters.iter().fold(0_usize, |sum, letter| {
        sum * 26 + usize::from(letter.to_ascii_uppercase() - b'A' + 1)
    });
    Ok(index - 1)
}

fn convert(cell: PendingCell, context: &SheetContext<'_>) -> Result<XlsxCell, TabularError> {
    let PendingCell {
        kind,
        style,
        value,
        inline,
        ..
    } = cell;
    let text = |raw: &str| -> Result<XlsxCell, TabularError> {
        let value = escape::decode(raw).into_owned();
        context.limits.check_cell(value.len())?;
        Ok(if value.is_empty() {
            XlsxCell::Empty
        } else {
            XlsxCell::Text {
                value,
                quote_prefix: style.quote_prefix,
            }
        })
    };
    match kind.as_str() {
        "s" => {
            let index: usize = value.trim().parse().map_err(malformed)?;
            text(context.strings.get(index).ok_or(TabularError::Malformed)?)
        }
        "inlineStr" => text(&inline),
        "str" | "e" => text(&value),
        "b" => text(if value.trim() == "1" { "TRUE" } else { "FALSE" }),
        "d" if neutralise::is_iso_date(value.trim()) => Ok(XlsxCell::Date(value.trim().to_owned())),
        "d" => text(&value),
        _ => number_cell(&value, style, context.epoch_1904),
    }
}

fn number_cell(raw: &str, style: CellStyle, epoch_1904: bool) -> Result<XlsxCell, TabularError> {
    if raw.trim().is_empty() {
        return Ok(XlsxCell::Empty);
    }
    let decimal = number::canonical(raw).ok_or(TabularError::Malformed)?;
    if !style.is_date {
        return Ok(XlsxCell::Decimal(decimal));
    }
    let whole = decimal.split('.').next().unwrap_or_default();
    let serial: u64 = whole.parse().map_err(malformed)?;
    calendar::from_serial(serial, epoch_1904)
        .map(XlsxCell::Date)
        .ok_or(TabularError::Malformed)
}
