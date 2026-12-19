//! Decimal text as spreadsheets write it, and as this crate keeps it.

use crate::neutralise;

/// Significant digits a spreadsheet number keeps exactly (an IEEE double).
pub(super) const EXACT_DIGITS: usize = 15;

/// Largest decimal exponent the reader expands; beyond it the cell is refused.
const MAX_EXPONENT: i64 = 400;

/// Digits after the leading zeros of a canonical decimal.
pub(super) fn significant_digits(canonical: &str) -> usize {
    canonical
        .bytes()
        .filter(u8::is_ascii_digit)
        .skip_while(|digit| *digit == b'0')
        .count()
}

/// Rewrites `-?digits[.digits][E[+-]digits]` as a canonical decimal, keeping
/// every digit (trailing zeros included). `None` for anything else.
pub(super) fn canonical(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let (negative, unsigned) = match raw.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, raw),
    };
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().ok()?),
        None => (unsigned, 0),
    };
    if exponent.abs() > MAX_EXPONENT {
        return None;
    }
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if !digits_only(whole) || !digits_only(fraction) || (whole.is_empty() && fraction.is_empty()) {
        return None;
    }
    let digits = format!("{whole}{fraction}");
    let point = i64::try_from(whole.len()).ok()? + exponent;
    let (int_part, frac_part) = if point <= 0 {
        (
            "0".to_owned(),
            format!("{}{digits}", "0".repeat(usize::try_from(-point).ok()?)),
        )
    } else {
        let point = usize::try_from(point).ok()?;
        if point >= digits.len() {
            (
                format!("{digits}{}", "0".repeat(point - digits.len())),
                String::new(),
            )
        } else {
            (digits[..point].to_owned(), digits[point..].to_owned())
        }
    };
    let int_part = match int_part.trim_start_matches('0') {
        "" => "0",
        trimmed => trimmed,
    };
    let zero = int_part == "0" && frac_part.bytes().all(|byte| byte == b'0');
    let sign = if negative && !zero { "-" } else { "" };
    let text = if frac_part.is_empty() {
        format!("{sign}{int_part}")
    } else {
        format!("{sign}{int_part}.{frac_part}")
    };
    neutralise::is_canonical_decimal(&text).then_some(text)
}
