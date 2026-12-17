//! The writer's output read back by the reader (FR-75, FR-76).
mod xlsx_support;

use wl_tabular::{
    Cell, Column, ColumnKind, Limits, Table, TabularError,
    xlsx::{self, CellRef, XlsxCell},
};

fn table() -> Table {
    Table {
        columns: vec![
            Column::new("label", ColumnKind::Text),
            Column::new("price", ColumnKind::Money),
            Column::new("day", ColumnKind::Date),
        ],
        rows: vec![
            vec![
                Cell::Text("=1+1".to_owned()),
                Cell::Money {
                    amount: "12.50".to_owned(),
                    currency: "EUR".to_owned(),
                },
                Cell::Date("2026-03-31".to_owned()),
            ],
            vec![Cell::Empty, Cell::Empty, Cell::Empty],
        ],
    }
}

fn text(value: &str, quote_prefix: bool) -> XlsxCell {
    XlsxCell::Text {
        value: value.to_owned(),
        quote_prefix,
    }
}

#[test]
fn fr_other_04_xlsx_roundtrip() {
    let written = xlsx::write(&table(), &Limits::default()).unwrap();
    assert!(written.written_as_text.is_empty());
    let read = xlsx::read(&written.bytes, &Limits::default()).unwrap();
    assert_eq!(read.sheet_count, 1);
    // Header, then one data row; money expands to amount and currency.
    assert_eq!(read.rows.len(), 3);
    assert_eq!(
        read.rows[0],
        vec![
            text("label", false),
            text("price", false),
            text("price_currency", false),
            text("day", false),
        ]
    );
    assert_eq!(
        read.rows[1],
        vec![
            text("=1+1", true),
            XlsxCell::Decimal("12.50".to_owned()),
            text("EUR", false),
            XlsxCell::Date("2026-03-31".to_owned()),
        ]
    );
    assert_eq!(read.rows[2], vec![XlsxCell::Empty; 4]);
}

#[test]
fn fr_other_04_xlsx_never_writes_a_formula_or_a_shared_string() {
    let written = xlsx::write(&table(), &Limits::default()).unwrap();
    let sheet =
        String::from_utf8(xlsx_support::bytes_of(&written.bytes, xlsx_support::SHEET)).unwrap();
    assert!(!sheet.contains("<f>") && !sheet.contains("<f "));
    assert!(sheet.contains("t=\"inlineStr\""));
    assert!(
        sheet.contains(">=1+1<"),
        "the text is stored as is, quotePrefix protects it"
    );
    let styles =
        String::from_utf8(xlsx_support::bytes_of(&written.bytes, "xl/styles.xml")).unwrap();
    assert!(styles.contains("quotePrefix=\"1\""));
}

#[test]
fn fr_other_04_xlsx_text_with_formula_starts_and_awkward_characters_survives() {
    let samples = [
        "+1",
        "-1",
        "@SUM(A1)",
        "\tTab",
        "  padded  ",
        "a\r\nb",
        "x\u{1}y",
        "_x0041_",
        "ü€𝄞",
        "a&b<c>\"d'",
    ];
    let table = Table {
        columns: vec![Column::new("v", ColumnKind::Text)],
        rows: samples
            .iter()
            .map(|s| vec![Cell::Text((*s).to_owned())])
            .collect(),
    };
    let written = xlsx::write(&table, &Limits::default()).unwrap();
    let read = xlsx::read(&written.bytes, &Limits::default()).unwrap();
    for (index, sample) in samples.iter().enumerate() {
        match &read.rows[index + 1][0] {
            XlsxCell::Text {
                value,
                quote_prefix,
            } => {
                assert_eq!(value, sample);
                let formula_start = sample.starts_with(['=', '+', '-', '@', '\t', '\r']);
                assert_eq!(*quote_prefix, formula_start, "{sample:?}");
            }
            other => panic!("{sample:?} read back as {other:?}"),
        }
    }
}

#[test]
fn fr_other_04_xlsx_sixteen_digit_decimal_is_text_and_reported() {
    let table = Table {
        columns: vec![Column::new("n", ColumnKind::Decimal)],
        rows: vec![
            vec![Cell::Decimal("123456789012345".to_owned())],
            vec![Cell::Decimal("1234567890123456".to_owned())],
            vec![Cell::Decimal("-0.1234567890123456".to_owned())],
            vec![Cell::Decimal("0.000123456789012345".to_owned())],
        ],
    };
    let written = xlsx::write(&table, &Limits::default()).unwrap();
    // Sheet rows: header is row 1, so the data rows are 2..=5.
    assert_eq!(
        written.written_as_text,
        vec![CellRef { row: 3, column: 1 }, CellRef { row: 4, column: 1 }]
    );
    let read = xlsx::read(&written.bytes, &Limits::default()).unwrap();
    assert_eq!(
        read.rows[1][0],
        XlsxCell::Decimal("123456789012345".to_owned())
    );
    assert_eq!(read.rows[2][0], text("1234567890123456", false));
    assert_eq!(read.rows[3][0], text("-0.1234567890123456", true));
    // Leading zeros are not significant digits.
    assert_eq!(
        read.rows[4][0],
        XlsxCell::Decimal("0.000123456789012345".to_owned())
    );
}

#[test]
fn fr_other_04_xlsx_dates_outside_the_spreadsheet_calendar_are_text() {
    let table = Table {
        columns: vec![Column::new("d", ColumnKind::Date)],
        rows: vec![
            vec![Cell::Date("1899-12-31".to_owned())],
            vec![Cell::Date("1900-01-01".to_owned())],
            vec![Cell::Date("1900-02-28".to_owned())],
            vec![Cell::Date("1900-03-01".to_owned())],
            vec![Cell::Date("9999-12-31".to_owned())],
        ],
    };
    let written = xlsx::write(&table, &Limits::default()).unwrap();
    assert_eq!(written.written_as_text, vec![CellRef { row: 2, column: 1 }]);
    let read = xlsx::read(&written.bytes, &Limits::default()).unwrap();
    assert_eq!(read.rows[1][0], text("1899-12-31", false));
    for (index, day) in ["1900-01-01", "1900-02-28", "1900-03-01", "9999-12-31"]
        .iter()
        .enumerate()
    {
        assert_eq!(read.rows[index + 2][0], XlsxCell::Date((*day).to_owned()));
    }
}

#[test]
fn fr_other_04_xlsx_writer_refuses_non_canonical_and_misshapen_input() {
    let limits = Limits::default();
    let bad = |cell: Cell, kind: ColumnKind| Table {
        columns: vec![Column::new("c", kind)],
        rows: vec![vec![cell]],
    };
    assert_eq!(
        xlsx::write(
            &bad(Cell::Decimal("1,5".to_owned()), ColumnKind::Decimal),
            &limits
        )
        .unwrap_err(),
        TabularError::NotCanonical
    );
    assert_eq!(
        xlsx::write(
            &bad(Cell::Date("2026-02-30".to_owned()), ColumnKind::Date),
            &limits
        )
        .unwrap_err(),
        TabularError::NotCanonical
    );
    assert_eq!(
        xlsx::write(
            &bad(Cell::Text("x".to_owned()), ColumnKind::Decimal),
            &limits
        )
        .unwrap_err(),
        TabularError::ShapeMismatch
    );
    let money = Cell::Money {
        amount: "1".to_owned(),
        currency: "eur".to_owned(),
    };
    assert_eq!(
        xlsx::write(&bad(money, ColumnKind::Money), &limits).unwrap_err(),
        TabularError::NotCanonical
    );
}

#[test]
fn fr_other_04_xlsx_writer_is_bounded() {
    let wide = Table {
        columns: (0..300)
            .map(|n| Column::new(format!("c{n}"), ColumnKind::Text))
            .collect(),
        rows: vec![],
    };
    assert_eq!(
        xlsx::write(&wide, &Limits::default()).unwrap_err(),
        TabularError::TooLarge
    );
    // Money columns count twice towards the sheet width.
    let money = Table {
        columns: (0..200)
            .map(|n| Column::new(format!("m{n}"), ColumnKind::Money))
            .collect(),
        rows: vec![],
    };
    assert_eq!(
        xlsx::write(&money, &Limits::default()).unwrap_err(),
        TabularError::TooLarge
    );
    let long = Table {
        columns: vec![Column::new("t", ColumnKind::Text)],
        rows: vec![vec![Cell::Text("x".repeat(70_000))]],
    };
    assert_eq!(
        xlsx::write(&long, &Limits::default()).unwrap_err(),
        TabularError::TooLarge
    );
    let tight = Limits {
        max_bytes: 10,
        ..Limits::default()
    };
    assert_eq!(
        xlsx::write(&table(), &tight).unwrap_err(),
        TabularError::TooLarge
    );
}

#[test]
fn fr_other_04_xlsx_error_code_for_unsafe_entries() {
    assert_eq!(TabularError::UnsafeEntry.code(), "IMPORT_UNSAFE_ENTRY");
}
