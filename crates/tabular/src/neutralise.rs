//! Formula-injection neutralisation and the canonical value grammars.

use std::borrow::Cow;

/// Characters a spreadsheet reads as the start of a formula.
const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Prefixes an apostrophe to text a spreadsheet would execute.
pub fn text(value: &str) -> Cow<'_, str> {
    match value.chars().next() {
        Some(first) if FORMULA_STARTS.contains(&first) => Cow::Owned(format!("'{value}")),
        _ => Cow::Borrowed(value),
    }
}

/// A numeric cell: written as is only when it is a canonical decimal.
pub fn numeric(value: &str) -> Cow<'_, str> {
    if value.is_empty() || is_canonical_decimal(value) {
        Cow::Borrowed(value)
    } else {
        text(value)
    }
}

/// A date cell: written as is only when it is an ISO date.
pub fn date(value: &str) -> Cow<'_, str> {
    if value.is_empty() || is_iso_date(value) {
        Cow::Borrowed(value)
    } else {
        text(value)
    }
}

/// `-?(0|[1-9][0-9]*)(\.[0-9]+)?`
pub fn is_canonical_decimal(value: &str) -> bool {
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let whole_ok = whole == "0"
        || (whole.bytes().all(|b| b.is_ascii_digit())
            && !whole.is_empty()
            && !whole.starts_with('0'));
    let fraction_ok = fraction
        .is_none_or(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
    whole_ok && fraction_ok
}

/// `YYYY-MM-DD` shape; calendar validity is the caller's.
pub fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// Three upper-case ASCII letters.
pub fn is_currency_code(value: &str) -> bool {
    value.len() == 3 && value.bytes().all(|b| b.is_ascii_uppercase())
}
