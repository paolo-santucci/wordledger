//! The answer of a command as JSON, CSV or a table. All three use the keys of
//! the contract's serialized form; CSV and table join nested keys with dots.

use std::collections::{BTreeMap, BTreeSet};

use clap::ValueEnum;
use serde_json::Value;
use wl_backend_api::{PreviewPages, RasterPage, Serialize};

use crate::exit::Failure;
use crate::sha256::sha256_hex;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum Format {
    #[default]
    Json,
    Csv,
    Table,
    /// Only `document regenerate` accepts these two, as the format of the
    /// archived file; its answer is then JSON.
    #[value(skip)]
    Pdf,
    #[value(skip)]
    Pdfa,
    /// Only `export` accepts this, as the format of the file written.
    #[value(skip)]
    Xlsx,
}

/// What a command answers: the serialized response of the backend.
#[derive(Debug)]
pub struct Reply(String);

type Row = BTreeMap<String, String>;

impl Reply {
    pub fn of<T: Serialize>(response: &T) -> Result<Self, Failure> {
        serde_json::to_string(response)
            .map(Self)
            .map_err(|_| Failure::Output)
    }

    /// The complete text for stdout. An empty page has no CSV or table text.
    pub fn render(&self, format: Format) -> Result<String, Failure> {
        let lines = match format {
            Format::Json | Format::Pdf | Format::Pdfa | Format::Xlsx => {
                return Ok(format!("{}\n", self.0));
            }
            Format::Csv => csv(&self.rows()?),
            Format::Table => table(&self.rows()?),
        };
        Ok(lines.into_iter().map(|line| line + "\n").collect())
    }

    fn rows(&self) -> Result<Vec<Row>, Failure> {
        let response = serde_json::from_str(&self.0).map_err(|_| Failure::Output)?;
        Ok(records(response).iter().map(flatten).collect())
    }
}

/// Bytes of one pixel: red, green, blue and alpha.
const PIXEL_BYTES: u64 = 4;

/// The pages as a Netpbm PAM stream (P7): one image per page, one after the
/// other. A page whose pixels do not fill its size is not written at all.
pub fn pam(pages: &[RasterPage]) -> Result<Vec<u8>, Failure> {
    let mut stream = Vec::new();
    for page in pages {
        if !fills_size(page) {
            return Err(Failure::Output);
        }
        let header = format!(
            "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
            page.width, page.height
        );
        stream.extend_from_slice(header.as_bytes());
        stream.extend_from_slice(&page.rgba);
    }
    Ok(stream)
}

fn fills_size(page: &RasterPage) -> bool {
    let pixels = u64::from(page.width) * u64::from(page.height);
    u64::try_from(page.rgba.len()).is_ok_and(|bytes| bytes == pixels * PIXEL_BYTES)
}

/// What a preview shows without its pixels: the page count of the document and
/// the size and SHA-256 (of the RGBA bytes) of each page returned.
pub fn page_metadata(preview: &PreviewPages) -> Result<Reply, Failure> {
    let pages: Vec<Value> = preview
        .pages
        .iter()
        .map(|page| {
            serde_json::json!({
                "index": page.index,
                "width": page.width,
                "height": page.height,
                "sha256": sha256_hex(&page.rgba),
            })
        })
        .collect();
    Reply::of(&serde_json::json!({"page_count": preview.page_count, "pages": pages}))
}

/// A page is one record per row, each carrying the cursor of the next page if
/// there is one; anything else is a single record.
fn records(response: Value) -> Vec<Value> {
    let mut fields = match response {
        Value::Array(entries) => return entries,
        Value::Object(fields) => fields,
        other => return vec![other],
    };
    if let Some(rows) = listing(&mut fields) {
        return rows;
    }
    if !fields.contains_key("next") || !matches!(fields.get("rows"), Some(Value::Array(_))) {
        return vec![Value::Object(fields)];
    }
    let next = fields.remove("next").filter(|cursor| !cursor.is_null());
    let Some(Value::Array(mut rows)) = fields.remove("rows") else {
        return Vec::new();
    };
    if let Some(next) = next {
        for row in rows.iter_mut().filter_map(Value::as_object_mut) {
            row.insert("next".to_owned(), next.clone());
        }
    }
    rows
}

/// The keys of the answers that are a list with a few fields beside it: one
/// record per list element, each carrying those fields.
const LISTINGS: [&str; 2] = ["hits", "widgets"];

fn listing(fields: &mut serde_json::Map<String, Value>) -> Option<Vec<Value>> {
    let key = LISTINGS
        .into_iter()
        .find(|key| matches!(fields.get(*key), Some(Value::Array(_))))?;
    let Some(Value::Array(mut rows)) = fields.remove(key) else {
        return None;
    };
    for row in rows.iter_mut().filter_map(Value::as_object_mut) {
        row.extend(fields.clone());
    }
    Some(rows)
}

fn flatten(record: &Value) -> Row {
    let mut row = Row::new();
    flatten_into(&mut row, String::new(), record);
    row
}

/// Lists stay one cell of JSON text.
fn flatten_into(row: &mut Row, key: String, value: &Value) {
    let cell = match value {
        Value::Object(fields) => {
            for (name, nested) in fields {
                let path = if key.is_empty() {
                    name.clone()
                } else {
                    format!("{key}.{name}")
                };
                flatten_into(row, path, nested);
            }
            return;
        }
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    row.insert(key, cell);
}

/// The keys of all rows. A key that is `null` in one record and an object in
/// another appears only as its dotted keys.
fn columns(rows: &[Row]) -> Vec<&str> {
    let keys: BTreeSet<&str> = rows
        .iter()
        .flat_map(Row::keys)
        .map(String::as_str)
        .collect();
    let is_parent = |key: &str| {
        let prefix = format!("{key}.");
        keys.iter().any(|other| other.starts_with(&prefix))
    };
    keys.iter().copied().filter(|key| !is_parent(key)).collect()
}

/// The header line and one line per row, as cells.
fn grid(rows: &[Row], cell: impl Fn(&str) -> String) -> Vec<Vec<String>> {
    let columns = columns(rows);
    if columns.is_empty() {
        return Vec::new();
    }
    let header = columns.iter().map(|column| cell(column)).collect();
    let body = rows.iter().map(|row| {
        columns
            .iter()
            .map(|column| cell(row.get(*column).map_or("", String::as_str)))
            .collect()
    });
    std::iter::once(header).chain(body).collect()
}

fn csv(rows: &[Row]) -> Vec<String> {
    grid(rows, csv_field)
        .into_iter()
        .map(|cells| cells.join(","))
        .collect()
}

/// RFC 4180 quoting. Values are otherwise written as stored.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn table(rows: &[Row]) -> Vec<String> {
    let grid = grid(rows, printable);
    let width = |column: usize| {
        grid.iter()
            .map(|cells| cells[column].chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..grid.first().map_or(0, Vec::len)).map(width).collect();
    grid.iter().map(|cells| aligned(cells, &widths)).collect()
}

fn aligned(cells: &[String], widths: &[usize]) -> String {
    let padded: Vec<String> = cells
        .iter()
        .zip(widths)
        .map(|(cell, &width)| format!("{cell:<width$}"))
        .collect();
    padded.join("  ").trim_end().to_owned()
}

/// Control characters are shown escaped, so stored text cannot move the cursor
/// or break a table row.
fn printable(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                character.escape_default().to_string()
            } else {
                character.to_string()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(json: &str, format: Format) -> String {
        Reply(json.to_owned()).render(format).unwrap()
    }

    #[test]
    fn json_is_the_serialized_response() {
        assert_eq!(
            render(r#"{"b":1,"a":2}"#, Format::Json),
            "{\"b\":1,\"a\":2}\n"
        );
    }

    #[test]
    fn csv_escapes_delimiters_quotes_and_newlines_and_changes_nothing_else() {
        let json = r#"{"a":"x,y","b":"say \"hi\"","c":"one\ntwo","d":"=1+1"}"#;
        assert_eq!(
            render(json, Format::Csv),
            "a,b,c,d\n\"x,y\",\"say \"\"hi\"\"\",\"one\ntwo\",=1+1\n"
        );
    }

    #[test]
    fn nested_values_have_dotted_keys_and_lists_stay_in_one_cell() {
        let json = r#"{"total":{"currency":"EUR","amount":"1.50"},"tags":["a","b"],"due":null}"#;
        assert_eq!(
            render(json, Format::Csv),
            "due,tags,total.amount,total.currency\n,\"[\"\"a\"\",\"\"b\"\"]\",1.50,EUR\n"
        );
    }

    #[test]
    fn a_page_is_one_line_per_row_with_the_next_cursor() {
        let json = r#"{"rows":[{"fee":null},{"fee":{"amount":"2"}}],"next":"c1"}"#;
        assert_eq!(render(json, Format::Csv), "fee.amount,next\n,c1\n2,c1\n");
    }

    #[test]
    fn a_list_answer_is_one_line_per_element() {
        assert_eq!(
            render(r#"[{"on":"2027-01-01"},{"on":"2027-01-02"}]"#, Format::Csv),
            "on\n2027-01-01\n2027-01-02\n"
        );
        assert_eq!(render("[]", Format::Table), "");
    }

    #[test]
    fn the_fields_beside_hits_or_widgets_are_repeated_on_each_line() {
        let hits = r#"{"hits":[{"title":"a"},{"title":"b"}],"truncated":true}"#;
        assert_eq!(
            render(hits, Format::Csv),
            "title,truncated\na,true\nb,true\n"
        );
        let widgets = r#"{"widgets":[{"widget":"open_jobs","count":2}],"as_of":"2027-01-01"}"#;
        assert_eq!(
            render(widgets, Format::Csv),
            "as_of,count,widget\n2027-01-01,2,open_jobs\n"
        );
    }

    #[test]
    fn an_empty_page_has_no_text_but_keeps_its_json() {
        let json = r#"{"rows":[],"next":null}"#;
        assert_eq!(render(json, Format::Csv), "");
        assert_eq!(render(json, Format::Table), "");
        assert_eq!(render(json, Format::Json), format!("{json}\n"));
    }

    #[test]
    fn a_table_aligns_columns_and_escapes_control_characters() {
        let json = r#"{"rows":[{"a":"\t[1m","b":"x"},{"a":"é\n","b":"y"}],"next":null}"#;
        assert_eq!(
            render(json, Format::Table),
            "a      b\n\\t[1m  x\né\\n    y\n"
        );
    }
}
