//! Reading packages written by other producers (FR-75).
mod xlsx_support;

use wl_tabular::{
    Limits, TabularError,
    xlsx::{self, XlsxCell},
};
use xlsx_support::package;

fn read(
    sheet: &str,
    strings: Option<&str>,
    styles: Option<&str>,
    workbook_pr: &str,
) -> Vec<Vec<XlsxCell>> {
    xlsx::read(
        &package(sheet, strings, styles, workbook_pr),
        &Limits::default(),
    )
    .unwrap()
    .rows
}

fn text(value: &str) -> XlsxCell {
    XlsxCell::Text {
        value: value.to_owned(),
        quote_prefix: false,
    }
}

const STYLES: &str = "<numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"dd/mm/yyyy\"/>\
    <numFmt numFmtId=\"165\" formatCode=\"0.00&quot;d&quot;\"/></numFmts>\
    <cellStyleXfs count=\"1\"><xf numFmtId=\"14\" quotePrefix=\"1\"/></cellStyleXfs>\
    <cellXfs count=\"6\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/>\
    <xf numFmtId=\"165\"/><xf numFmtId=\"49\" quotePrefix=\"1\"/><xf numFmtId=\"20\"/></cellXfs>";

#[test]
fn shared_strings_rich_text_and_phonetic_runs() {
    let strings = "<si><t>plain</t></si>\
        <si><r><t>ri</t></r><r><rPr><b/></rPr><t xml:space=\"preserve\">ch </t></r><r><t>text</t></r><rPh sb=\"0\" eb=\"1\"><t>ignored</t></rPh></si>\
        <si><t>a&amp;b&#233;</t></si>";
    let sheet = "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c><c r=\"C1\" t=\"s\"><v>2</v></c></row>";
    assert_eq!(
        read(sheet, Some(strings), None, ""),
        vec![vec![text("plain"), text("rich text"), text("a&b\u{e9}")]]
    );
    let bad_index = "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>9</v></c></row>";
    let result = xlsx::read(
        &package(bad_index, Some(strings), None, ""),
        &Limits::default(),
    );
    assert_eq!(result.unwrap_err(), TabularError::Malformed);
}

#[test]
fn numbers_become_canonical_decimals() {
    let cells = [
        ("12.50", "12.50"),
        ("1E-3", "0.001"),
        ("1.5E+3", "1500"),
        ("-2.5e-2", "-0.025"),
        ("007", "7"),
        ("0.1", "0.1"),
        ("-0", "0"),
        ("100", "100"),
    ];
    let sheet: String = cells
        .iter()
        .enumerate()
        .map(|(n, (raw, _))| {
            format!(
                "<row r=\"{r}\"><c r=\"A{r}\"><v>{raw}</v></c></row>",
                r = n + 1
            )
        })
        .collect();
    let rows = read(&sheet, None, None, "");
    for (index, (_, expected)) in cells.iter().enumerate() {
        assert_eq!(rows[index][0], XlsxCell::Decimal((*expected).to_owned()));
    }
    let nan = "<row r=\"1\"><c r=\"A1\"><v>NaN</v></c></row>";
    let result = xlsx::read(&package(nan, None, None, ""), &Limits::default());
    assert_eq!(result.unwrap_err(), TabularError::Malformed);
}

#[test]
fn date_formats_serials_and_epochs() {
    // 46112 = 2026-03-31; 1 = 1900-01-01; 59 = 1900-02-28; 61 = 1900-03-01.
    let sheet = "<row r=\"1\">\
        <c r=\"A1\" s=\"1\"><v>46112</v></c><c r=\"B1\" s=\"2\"><v>1</v></c>\
        <c r=\"C1\" s=\"1\"><v>59</v></c><c r=\"D1\" s=\"1\"><v>61</v></c>\
        <c r=\"E1\" s=\"1\"><v>46112.75</v></c><c r=\"F1\" s=\"3\"><v>46112</v></c>\
        <c r=\"G1\" s=\"5\"><v>0.5</v></c><c r=\"H1\" s=\"0\"><v>46112</v></c></row>";
    let rows = read(sheet, None, Some(STYLES), "");
    let date = |iso: &str| XlsxCell::Date(iso.to_owned());
    assert_eq!(
        rows[0],
        vec![
            date("2026-03-31"),
            date("1900-01-01"),
            date("1900-02-28"),
            date("1900-03-01"),
            date("2026-03-31"),
            XlsxCell::Decimal("46112".to_owned()), // a quoted "d" is not a day token
            XlsxCell::Decimal("0.5".to_owned()),   // a time-only format stays a number
            XlsxCell::Decimal("46112".to_owned()), // General
        ]
    );
    // The 1904 epoch: serial 0 is 1904-01-01.
    let pr = "<workbookPr date1904=\"1\"/>";
    let sheet =
        "<row r=\"1\"><c r=\"A1\" s=\"1\"><v>0</v></c><c r=\"B1\" s=\"1\"><v>1461</v></c></row>";
    let rows = read(sheet, None, Some(STYLES), pr);
    assert_eq!(rows[0], vec![date("1904-01-01"), date("1908-01-01")]);
    // The fictitious 1900-02-29 and serial 0 in the 1900 system are refused.
    for serial in ["60", "0", "-1", "3000000"] {
        let sheet = format!("<row r=\"1\"><c r=\"A1\" s=\"1\"><v>{serial}</v></c></row>");
        let result = xlsx::read(&package(&sheet, None, Some(STYLES), ""), &Limits::default());
        assert_eq!(result.unwrap_err(), TabularError::Malformed, "{serial}");
    }
}

#[test]
fn types_quote_prefix_formulas_and_sparse_cells() {
    let sheet = "<row r=\"2\">\
        <c r=\"B2\" t=\"inlineStr\" s=\"4\"><is><t>=cmd</t></is></c>\
        <c r=\"D2\" t=\"b\"><v>1</v></c>\
        <c r=\"E2\" t=\"str\"><f>A1&amp;B1</f><v>cached</v></c>\
        <c r=\"F2\" t=\"e\"><v>#DIV/0!</v></c>\
        <c r=\"G2\" t=\"d\"><v>2026-03-31</v></c>\
        <c r=\"H2\"/>\
        <c r=\"I2\" t=\"inlineStr\"><is><t>a_x000D__x005F_x0041_</t></is></c></row>\
        <row r=\"4\"><c r=\"A4\"><v>1</v></c></row>";
    let rows = read(sheet, None, Some(STYLES), "");
    assert_eq!(rows.len(), 4, "gaps between rows are empty rows");
    assert!(
        rows.iter().all(|row| row.len() == 9),
        "rows are padded to one width"
    );
    assert_eq!(rows[0], vec![XlsxCell::Empty; 9]);
    assert_eq!(
        rows[1][1],
        XlsxCell::Text {
            value: "=cmd".to_owned(),
            quote_prefix: true
        }
    );
    assert_eq!(rows[1][0], XlsxCell::Empty);
    assert_eq!(rows[1][3], text("TRUE"));
    assert_eq!(
        rows[1][4],
        text("cached"),
        "a formula cell yields its cached value, never the formula"
    );
    assert_eq!(rows[1][5], text("#DIV/0!"));
    assert_eq!(rows[1][6], XlsxCell::Date("2026-03-31".to_owned()));
    assert_eq!(rows[1][7], XlsxCell::Empty);
    assert_eq!(rows[1][8], text("a\r_x0041_"));
    assert_eq!(rows[3][0], XlsxCell::Decimal("1".to_owned()));
}

#[test]
fn rows_and_cells_out_of_order_are_malformed() {
    let backwards =
        "<row r=\"3\"><c r=\"A3\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>1</v></c></row>";
    let result = xlsx::read(&package(backwards, None, None, ""), &Limits::default());
    assert_eq!(result.unwrap_err(), TabularError::Malformed);
    let cells_backwards = "<row r=\"1\"><c r=\"C1\"><v>1</v></c><c r=\"A1\"><v>1</v></c></row>";
    let result = xlsx::read(
        &package(cells_backwards, None, None, ""),
        &Limits::default(),
    );
    assert_eq!(result.unwrap_err(), TabularError::Malformed);
}
