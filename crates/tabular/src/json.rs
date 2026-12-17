//! Typed-object JSON export, written by hand: there is no JSON dependency in
//! this crate (AD-46). Decimals and money amounts are strings, never numbers.

use crate::{
    Cell, Table,
    limits::{Limits, TabularError},
    neutralise,
};

/// `[{column: value, ...}, ...]`; money is `{"amount": "<canonical>", "currency": "EUR"}`,
/// an empty cell is `null`. Values that are not canonical are refused.
pub fn write(table: &Table, limits: &Limits) -> Result<Vec<u8>, TabularError> {
    table.check(limits)?;
    let mut out = String::from("[");
    for (index, row) in table.rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('{');
        for (position, (column, cell)) in table.columns.iter().zip(row).enumerate() {
            if position > 0 {
                out.push(',');
            }
            string(&mut out, &column.name);
            out.push(':');
            value(&mut out, cell)?;
        }
        out.push('}');
        limits.check_bytes(out.len())?;
    }
    out.push(']');
    limits.check_bytes(out.len())?;
    Ok(out.into_bytes())
}

fn value(out: &mut String, cell: &Cell) -> Result<(), TabularError> {
    match cell {
        Cell::Empty => out.push_str("null"),
        Cell::Text(text) => string(out, text),
        Cell::Decimal(text) => canonical(out, text, neutralise::is_canonical_decimal)?,
        Cell::Date(text) => canonical(out, text, neutralise::is_iso_date)?,
        Cell::Money { amount, currency } => {
            out.push_str("{\"amount\":");
            canonical(out, amount, neutralise::is_canonical_decimal)?;
            out.push_str(",\"currency\":");
            canonical(out, currency, neutralise::is_currency_code)?;
            out.push('}');
        }
    }
    Ok(())
}

fn canonical(out: &mut String, text: &str, accepts: fn(&str) -> bool) -> Result<(), TabularError> {
    if !accepts(text) {
        return Err(TabularError::NotCanonical);
    }
    string(out, text);
    Ok(())
}

fn string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}
