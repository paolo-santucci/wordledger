//! Text as a user types and reads it, in the regional format of the interface
//! language. Stored and command-line values stay canonical (`1234.5`,
//! `2026-12-31`, `2026-12-31T09:30`).

use crate::decimal::{ExactDecimal, is_digits, split_decimal};
use crate::time::{number, require_shape};
use crate::{CivilDate, CivilDateTime, ValueError};

/// `0` stands for any ASCII digit; every other byte stands for itself.
const DATE_SHAPE: &str = "00/00/0000";
const TIME_SHAPE: &str = "00:00";
const GROUP_DIGITS: usize = 3;

/// Italian writes `1.234,56` and English `1,234.56`; both write DD/MM/YYYY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionalFormat {
    It,
    En,
}

impl RegionalFormat {
    fn group_separator(self) -> char {
        match self {
            Self::It => '.',
            Self::En => ',',
        }
    }

    fn decimal_separator(self) -> char {
        match self {
            Self::It => ',',
            Self::En => '.',
        }
    }
}

/// The canonical text of an entered decimal. Grouping is optional, but where
/// present it must be in groups of three.
pub fn parse_decimal(format: RegionalFormat, text: &str) -> Result<String, ValueError> {
    let unsigned = text.strip_prefix('-');
    let sign = if unsigned.is_some() { "-" } else { "" };
    let unsigned = unsigned.unwrap_or(text);
    let (integer, fraction) = match unsigned.split_once(format.decimal_separator()) {
        Some((integer, fraction)) if is_digits(fraction) => {
            (integer, fraction.trim_end_matches('0'))
        }
        Some(_) => return Err(ValueError::Malformed),
        None => (unsigned, ""),
    };
    let integer = ungroup(integer, format.group_separator())?;
    let canonical = match fraction {
        "" if integer == "0" => integer,
        "" => format!("{sign}{integer}"),
        _ => format!("{sign}{integer}.{fraction}"),
    };
    ExactDecimal::parse(&canonical).map_err(|_| ValueError::Malformed)?;
    Ok(canonical)
}

fn ungroup(integer: &str, separator: char) -> Result<String, ValueError> {
    if !integer.contains(separator) {
        return Ok(integer.to_owned());
    }
    let mut groups = integer.split(separator);
    let first_is_short = groups
        .next()
        .is_some_and(|first| (1..=GROUP_DIGITS).contains(&first.len()) && !first.starts_with('0'));
    if first_is_short && groups.all(|group| group.len() == GROUP_DIGITS) {
        Ok(integer.replace(separator, ""))
    } else {
        Err(ValueError::Malformed)
    }
}

/// Groups a canonical decimal or money amount. Trailing zeros are kept.
pub fn format_decimal(format: RegionalFormat, canonical: &str) -> Result<String, ValueError> {
    let parts = split_decimal(canonical).map_err(|_| ValueError::Malformed)?;
    let mut text = String::from(if parts.negative { "-" } else { "" });
    for (index, digit) in parts.integer.chars().enumerate() {
        if index > 0 && (parts.integer.len() - index) % GROUP_DIGITS == 0 {
            text.push(format.group_separator());
        }
        text.push(digit);
    }
    if !parts.fraction.is_empty() {
        text.push(format.decimal_separator());
        text.push_str(parts.fraction);
    }
    Ok(text)
}

/// Exactly `DD/MM/YYYY`, in both formats.
pub fn parse_date(_format: RegionalFormat, text: &str) -> Result<CivilDate, ValueError> {
    let date = || {
        require_shape(text, DATE_SHAPE)?;
        CivilDate::new(
            number(&text[6..])?,
            number(&text[3..5])?,
            number(&text[..2])?,
        )
    };
    date().map_err(|_| ValueError::Malformed)
}

pub fn format_date(_format: RegionalFormat, date: CivilDate) -> String {
    format!("{:02}/{:02}/{:04}", date.day(), date.month(), date.year())
}

/// A date, one space and `HH:MM` on the 24-hour clock.
pub fn parse_date_time(format: RegionalFormat, text: &str) -> Result<CivilDateTime, ValueError> {
    let (date, time) = text.split_once(' ').ok_or(ValueError::Malformed)?;
    let date = parse_date(format, date)?;
    let at = || {
        require_shape(time, TIME_SHAPE)?;
        CivilDateTime::new(date, number(&time[..2])?, number(&time[3..])?)
    };
    at().map_err(|_| ValueError::Malformed)
}

pub fn format_date_time(format: RegionalFormat, at: CivilDateTime) -> String {
    format!(
        "{} {:02}:{:02}",
        format_date(format, at.date()),
        at.hour(),
        at.minute()
    )
}
