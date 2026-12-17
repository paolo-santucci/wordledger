//! FR-OTHER-04: formula-injection neutralisation on CSV output.
use wl_tabular::{Cell, Column, ColumnKind, Limits, Table, csv, neutralise};

fn written(columns: Vec<Column>, rows: Vec<Vec<Cell>>) -> Vec<u8> {
    csv::write(&Table { columns, rows }, &Limits::default()).unwrap()
}

fn read_back(bytes: &[u8]) -> Vec<Vec<String>> {
    csv::read(bytes, &csv::ReadOptions::default(), &Limits::default())
        .unwrap()
        .rows
}

#[test]
fn fr_other_04_neutralise_text_cells_get_a_leading_apostrophe() {
    let hostile = [
        "=1+1",
        "+SUM(A1)",
        "-2+3",
        "@cmd",
        "\tTAB",
        "\rCR",
        "=HYPERLINK(\"x\")",
    ];
    let rows = hostile
        .iter()
        .map(|text| vec![Cell::Text((*text).to_owned())])
        .collect();
    let bytes = written(vec![Column::new("note", ColumnKind::Text)], rows);

    let back = read_back(&bytes);

    for (index, text) in hostile.iter().enumerate() {
        assert_eq!(back[index + 1][0], format!("'{text}"), "cell {text:?}");
    }
}

#[test]
fn fr_other_04_neutralise_leaves_harmless_text_alone() {
    let bytes = written(
        vec![Column::new("note", ColumnKind::Text)],
        vec![vec![Cell::Text("abc=1".to_owned())], vec![Cell::Empty]],
    );
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text, "\u{feff}note\r\nabc=1\r\n\"\"\r\n");
}

#[test]
fn fr_other_04_neutralise_numeric_column_is_unprefixed_only_when_canonical() {
    let bytes = written(
        vec![
            Column::new("amount", ColumnKind::Decimal),
            Column::new("label", ColumnKind::Text),
        ],
        vec![
            vec![
                Cell::Decimal("-12.50".to_owned()),
                Cell::Text("-12.50".to_owned()),
            ],
            vec![Cell::Decimal("-1e5".to_owned()), Cell::Text("x".to_owned())],
            vec![Cell::Decimal("=1+1".to_owned()), Cell::Text("x".to_owned())],
            vec![Cell::Decimal("+3".to_owned()), Cell::Text("x".to_owned())],
        ],
    );
    let back = read_back(&bytes);
    assert_eq!(back[1], ["-12.50", "'-12.50"]);
    assert_eq!(back[2][0], "'-1e5");
    assert_eq!(back[3][0], "'=1+1");
    assert_eq!(back[4][0], "'+3");
}

#[test]
fn fr_other_04_neutralise_money_has_its_own_currency_column() {
    let bytes = written(
        vec![Column::new("price", ColumnKind::Money)],
        vec![vec![Cell::Money {
            amount: "12.50".to_owned(),
            currency: "EUR".to_owned(),
        }]],
    );
    let back = read_back(&bytes);
    assert_eq!(back[0], ["price", "price_currency"]);
    assert_eq!(back[1], ["12.50", "EUR"]);
}

#[test]
fn fr_other_04_neutralise_canonical_decimal_grammar() {
    for ok in ["0", "-0", "12", "-12.50", "0.001", "10"] {
        assert!(neutralise::is_canonical_decimal(ok), "{ok}");
    }
    for bad in [
        "", "-", "+1", "01", "1.", ".5", "1e5", "1,5", " 1", "1 ", "--1", "-.5",
    ] {
        assert!(!neutralise::is_canonical_decimal(bad), "{bad:?}");
    }
    assert_eq!(neutralise::text("=1"), "'=1");
    assert_eq!(neutralise::text("abc=1"), "abc=1");
}

#[test]
fn fr_other_04_inferred_rows_prefix_text_columns_and_keep_numeric_ones() {
    let rows = vec![
        vec!["name".to_owned(), "amount".to_owned()],
        vec!["=cmd".to_owned(), "-1.50".to_owned()],
        vec!["-5".to_owned(), String::new()],
    ];
    let text = csv::render_rows(&rows, &Limits::default()).unwrap();
    assert_eq!(text, "name,amount\r\n'=cmd,-1.50\r\n'-5,\r\n");
}
