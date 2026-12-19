//! A small CSV writer: one delimiter and one line ending per file, RFC 4180
//! quoting, and the three source values kept apart.

/// One cell. `Null` is written as the marker `NULL`, `Empty` as nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Null,
    Empty,
    Text(String),
}

pub const NULL_MARKER: &str = "NULL";

pub fn text(value: impl Into<String>) -> Cell {
    Cell::Text(value.into())
}

/// Delimiter and line ending of one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub delimiter: char,
    pub eol: &'static str,
}

/// A header and its rows.
pub struct Sheet {
    layout: Layout,
    rows: Vec<Vec<Cell>>,
    width: usize,
}

impl Sheet {
    pub fn new(layout: Layout, header: &[&str]) -> Self {
        let header = header.iter().map(|name| text(*name)).collect::<Vec<_>>();
        Self {
            layout,
            width: header.len(),
            rows: vec![header],
        }
    }

    /// A row of the wrong width is a bug of the generator, not of the input.
    pub fn push(&mut self, row: Vec<Cell>) {
        assert_eq!(row.len(), self.width, "row width differs from the header");
        self.rows.push(row);
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// Rows without the header.
    pub fn data_rows(&self) -> usize {
        self.rows.len() - 1
    }

    pub fn render(&self) -> String {
        let delimiter = self.layout.delimiter;
        let mut out = String::new();
        for row in &self.rows {
            let fields = row.iter().map(|cell| field(cell, delimiter));
            let line = fields.collect::<Vec<_>>().join(&delimiter.to_string());
            out.push_str(&line);
            out.push_str(self.layout.eol);
        }
        out
    }
}

fn field(cell: &Cell, delimiter: char) -> String {
    match cell {
        Cell::Null => NULL_MARKER.to_owned(),
        Cell::Empty => String::new(),
        Cell::Text(value) => quoted(value, delimiter),
    }
}

fn quoted(value: &str, delimiter: char) -> String {
    let special = |c: char| c == delimiter || matches!(c, '"' | '\r' | '\n');
    if value.contains(special) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}
