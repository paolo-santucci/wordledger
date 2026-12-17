//! JSON typed-object export: decimals are strings, never numbers.
use wl_tabular::{Cell, Column, ColumnKind, Limits, Table, TabularError, json};

fn table() -> Table {
    Table {
        columns: vec![
            Column::new("name", ColumnKind::Text),
            Column::new("price", ColumnKind::Money),
            Column::new("qty", ColumnKind::Decimal),
            Column::new("day", ColumnKind::Date),
        ],
        rows: vec![
            vec![
                Cell::Text("a\"b\\c\n\u{1}=x".to_owned()),
                Cell::Money {
                    amount: "12.50".to_owned(),
                    currency: "EUR".to_owned(),
                },
                Cell::Decimal("3".to_owned()),
                Cell::Date("2027-01-10".to_owned()),
            ],
            vec![Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty],
        ],
    }
}

#[test]
fn fr_mig_01_json_money_is_a_string_amount_with_currency() {
    let text = String::from_utf8(json::write(&table(), &Limits::default()).unwrap()).unwrap();
    assert_eq!(
        text,
        "[{\"name\":\"a\\\"b\\\\c\\n\u{5c}u0001=x\",\"price\":{\"amount\":\"12.50\",\"currency\":\"EUR\"},\"qty\":\"3\",\"day\":\"2027-01-10\"},\
         {\"name\":null,\"price\":null,\"qty\":null,\"day\":null}]"
    );
    assert!(!text.contains("12.5,") && !text.contains(":12.5"));
}

#[test]
fn fr_mig_01_json_refuses_non_canonical_values_and_shape_errors() {
    let mut bad = table();
    bad.rows[0][1] = Cell::Money {
        amount: "12,5".to_owned(),
        currency: "EUR".to_owned(),
    };
    assert_eq!(
        json::write(&bad, &Limits::default()).unwrap_err(),
        TabularError::NotCanonical
    );

    let mut mismatch = table();
    mismatch.rows[0][2] = Cell::Text("x".to_owned());
    assert_eq!(
        json::write(&mismatch, &Limits::default()).unwrap_err(),
        TabularError::ShapeMismatch
    );

    let mut short = table();
    short.rows[0].pop();
    assert_eq!(
        json::write(&short, &Limits::default()).unwrap_err(),
        TabularError::ShapeMismatch
    );
}

#[test]
fn fr_mig_01_json_output_is_bounded() {
    let limits = Limits {
        max_bytes: 20,
        ..Limits::default()
    };
    assert_eq!(
        json::write(&table(), &limits).unwrap_err(),
        TabularError::TooLarge
    );
    let limits = Limits {
        max_rows: 1,
        ..Limits::default()
    };
    assert_eq!(
        json::write(&table(), &limits).unwrap_err(),
        TabularError::TooLarge
    );
}
