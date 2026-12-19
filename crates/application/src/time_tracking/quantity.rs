//! Exact addition of canonical decimal quantities, in integers.

use wl_backend_api::{BackendError, Result};
use wl_domain::{ExactDecimal, Quantity};

/// A canonical decimal as its digits and its count of fractional digits.
fn split(text: &str) -> Result<(i128, u32)> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !all_digits(whole) || !all_digits(fraction) {
        return Err(BackendError::DatasetDamaged);
    }
    let magnitude: i128 = format!("{whole}{fraction}")
        .parse()
        .map_err(|_| BackendError::ArithmeticOverflow)?;
    let scale = u32::try_from(fraction.len()).map_err(|_| BackendError::ArithmeticOverflow)?;
    Ok((if negative { -magnitude } else { magnitude }, scale))
}

fn text(units: i128, scale: u32) -> String {
    let digits = format!(
        "{:0>width$}",
        units.unsigned_abs(),
        width = scale as usize + 1
    );
    let (whole, fraction) = digits.split_at(digits.len() - scale as usize);
    let sign = if units < 0 { "-" } else { "" };
    if scale == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

/// `left + right` as a canonical quantity, or `ARITHMETIC_OVERFLOW` when the
/// sum does not fit a quantity.
pub(super) fn add(left: &str, right: &str) -> Result<String> {
    let (left, left_scale) = split(left)?;
    let (right, right_scale) = split(right)?;
    let scale = left_scale.max(right_scale);
    let widen = |units: i128, from: u32| {
        10_i128
            .checked_pow(scale - from)
            .and_then(|factor| units.checked_mul(factor))
            .ok_or(BackendError::ArithmeticOverflow)
    };
    let sum = widen(left, left_scale)?
        .checked_add(widen(right, right_scale)?)
        .ok_or(BackendError::ArithmeticOverflow)?;
    let canonical =
        ExactDecimal::normalize(&text(sum, scale)).map_err(|_| BackendError::ArithmeticOverflow)?;
    Quantity::parse(&canonical)
        .map(|quantity| quantity.to_canonical_string())
        .map_err(|_| BackendError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr_other_02_quantities_add_exactly() {
        assert_eq!(add("0", "1.50").as_deref(), Ok("1.5"));
        assert_eq!(add("2.25", "1.50").as_deref(), Ok("3.75"));
        assert_eq!(add("1", "0.01").as_deref(), Ok("1.01"));
        assert_eq!(add("-1.5", "1.50").as_deref(), Ok("0"));
        assert_eq!(add("0.1", "0.2").as_deref(), Ok("0.3"));
        assert_eq!(add("12", "0.000001").as_deref(), Ok("12.000001"));
        assert_eq!(add("x", "1"), Err(BackendError::DatasetDamaged));
    }
}
