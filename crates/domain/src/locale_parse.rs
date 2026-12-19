//! Locale-aware parsing of decimals and dates for structured import and the TO3000
//! migration. Input is accepted only when it matches the chosen `NumberLocale` or
//! `DateOrder` exactly; everything else is `Ambiguous`. No floating point is used, and
//! `SourceValue` keeps a missing value, an empty value and an unknown marker distinct so
//! none of them can become zero or today.

use serde::{Deserialize, Serialize};

use crate::decimal::is_digits;
use crate::{CivilDate, DomainError, ExactDecimal};

/// Text that does not match the chosen locale or order exactly. Carries no cell value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ambiguous;

const DECIMAL_CHARS: [char; 2] = ['.', ','];
const GROUP_CHARS: [char; 5] = ['.', ',', ' ', '\u{a0}', '\u{202f}'];
const DATE_SEPARATORS: [char; 3] = ['/', '-', '.'];
const UNKNOWN_MARKER: &str = "?";
const YEAR_DIGITS: usize = 4;
const GROUP_SIZE: usize = 3;

/// How a number is written: the decimal mark and an optional thousands separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawNumberLocale")]
pub struct NumberLocale {
    decimal: char,
    group: Option<char>,
}

#[derive(Deserialize)]
struct RawNumberLocale {
    decimal: char,
    group: Option<char>,
}

impl TryFrom<RawNumberLocale> for NumberLocale {
    type Error = DomainError;

    fn try_from(raw: RawNumberLocale) -> Result<Self, DomainError> {
        Self::new(raw.decimal, raw.group)
    }
}

impl NumberLocale {
    /// The decimal mark is `.` or `,`; the group is none, `.`, `,`, a space, a no-break
    /// space or a narrow no-break space, and never equals the decimal mark.
    pub fn new(decimal: char, group: Option<char>) -> Result<Self, DomainError> {
        let group_valid = group.is_none_or(|mark| GROUP_CHARS.contains(&mark) && mark != decimal);
        if DECIMAL_CHARS.contains(&decimal) && group_valid {
            Ok(Self { decimal, group })
        } else {
            Err(DomainError::InvalidValue)
        }
    }

    pub fn decimal(self) -> char {
        self.decimal
    }

    pub fn group(self) -> Option<char> {
        self.group
    }
}

/// Order of the day, month and year fields. The year always has four digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateOrder {
    Dmy,
    Mdy,
    Ymd,
}

/// A source cell as read: missing, present but empty, or text. Never collapsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceValue {
    Null,
    Empty,
    Text(String),
}

/// Why a source cell carries no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownReason {
    Null,
    Empty,
    Marker,
}

/// Outcome of parsing a source cell: a value, no value (with the reason), or text that
/// does not match the chosen locale exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceParse<T> {
    Value(T),
    Unknown(UnknownReason),
    Ambiguous,
}

/// Parses `-?digits(group-separated thousands)?(decimal mark digits)?` exactly. Grouping,
/// when present, must be 1 to 3 digits then groups of 3; the fraction is never grouped.
pub fn parse_decimal(text: &str, locale: NumberLocale) -> Result<ExactDecimal, Ambiguous> {
    let (sign, unsigned) = text
        .strip_prefix('-')
        .map_or(("", text), |rest| ("-", rest));
    let (integer, fraction) = match unsigned.split_once(locale.decimal) {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (unsigned, None),
    };
    let digits = ungroup(integer, locale.group)?;
    let leading_zero = digits.len() > 1 && digits.starts_with('0');
    let fraction_valid = fraction.is_none_or(is_digits);
    if leading_zero || !fraction_valid {
        return Err(Ambiguous);
    }
    let canonical = format!("{sign}{digits}.{}", fraction.unwrap_or("0"));
    let normalized = ExactDecimal::normalize(&canonical).map_err(|_| Ambiguous)?;
    ExactDecimal::parse(&normalized).map_err(|_| Ambiguous)
}

fn ungroup(integer: &str, group: Option<char>) -> Result<String, Ambiguous> {
    let Some(mark) = group.filter(|mark| integer.contains(*mark)) else {
        return if is_digits(integer) {
            Ok(integer.to_owned())
        } else {
            Err(Ambiguous)
        };
    };
    let mut parts = integer.split(mark);
    let first = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let first_valid = is_digits(first) && first.len() <= GROUP_SIZE;
    let rest_valid = rest
        .iter()
        .all(|part| is_digits(part) && part.len() == GROUP_SIZE);
    if first_valid && rest_valid {
        Ok([first].into_iter().chain(rest).collect())
    } else {
        Err(Ambiguous)
    }
}

/// Parses a date written in `order` with one of `/`, `-` or `.` used consistently,
/// one or two digit day and month, and a four-digit year. Impossible dates are rejected.
pub fn parse_date(text: &str, order: DateOrder) -> Result<CivilDate, Ambiguous> {
    let separator = text
        .chars()
        .find(|c| DATE_SEPARATORS.contains(c))
        .ok_or(Ambiguous)?;
    let fields: Vec<&str> = text.split(separator).collect();
    let [first, second, third] = fields[..] else {
        return Err(Ambiguous);
    };
    let (year, month, day) = match order {
        DateOrder::Dmy => (third, second, first),
        DateOrder::Mdy => (third, first, second),
        DateOrder::Ymd => (first, second, third),
    };
    if year.len() != YEAR_DIGITS || !is_digits(year) {
        return Err(Ambiguous);
    }
    CivilDate::new(
        year.parse().map_err(|_| Ambiguous)?,
        short_number(month)?,
        short_number(day)?,
    )
    .map_err(|_| Ambiguous)
}

fn short_number(field: &str) -> Result<u8, Ambiguous> {
    if field.len() > 2 || !is_digits(field) {
        return Err(Ambiguous);
    }
    field.parse().map_err(|_| Ambiguous)
}

/// Decimal from a source cell; Null, Empty and `?` stay unknown and never become zero.
pub fn parse_decimal_source(
    source: &SourceValue,
    locale: NumberLocale,
) -> SourceParse<ExactDecimal> {
    from_source(source, |text| parse_decimal(text, locale))
}

/// Date from a source cell; Null, Empty and `?` stay unknown and never become today.
pub fn parse_date_source(source: &SourceValue, order: DateOrder) -> SourceParse<CivilDate> {
    from_source(source, |text| parse_date(text, order))
}

fn from_source<T>(
    source: &SourceValue,
    parse: impl FnOnce(&str) -> Result<T, Ambiguous>,
) -> SourceParse<T> {
    match source {
        SourceValue::Null => SourceParse::Unknown(UnknownReason::Null),
        SourceValue::Empty => SourceParse::Unknown(UnknownReason::Empty),
        SourceValue::Text(text) if text == UNKNOWN_MARKER => {
            SourceParse::Unknown(UnknownReason::Marker)
        }
        SourceValue::Text(text) => parse(text).map_or(SourceParse::Ambiguous, SourceParse::Value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const COMMA_DOT: (char, Option<char>) = (',', Some('.'));
    const DOT_COMMA: (char, Option<char>) = ('.', Some(','));

    fn locale((decimal, group): (char, Option<char>)) -> NumberLocale {
        NumberLocale::new(decimal, group).expect("valid locale")
    }

    fn decimal(text: &str, spec: (char, Option<char>)) -> Result<String, Ambiguous> {
        parse_decimal(text, locale(spec)).map(|value| value.to_canonical_string())
    }

    fn date(text: &str, order: DateOrder) -> Result<String, Ambiguous> {
        parse_date(text, order).map(|value| value.to_string())
    }

    #[test]
    fn fr_other_04_decimal_locale() {
        assert_eq!(decimal("1.234,56", COMMA_DOT).as_deref(), Ok("1234.56"));
        assert_eq!(decimal("1.234,56", DOT_COMMA), Err(Ambiguous));
        assert_eq!(
            decimal("1\u{a0}234,5", (',', Some('\u{a0}'))).as_deref(),
            Ok("1234.5")
        );
        assert_eq!(decimal("1\u{a0}234,5", (',', None)), Err(Ambiguous));
        assert_eq!(decimal("1 234,5", (',', Some('\u{a0}'))), Err(Ambiguous));
        assert_eq!(decimal("-0,50", (',', None)).as_deref(), Ok("-0.5"));
        assert_eq!(decimal("-0,00", (',', None)).as_deref(), Ok("0"));
    }

    #[test]
    fn decimal_rejects_everything_that_is_not_exact() {
        for text in [
            "",
            "-",
            ",5",
            "5,",
            "1,2,3",
            "1.23.4567,8",
            "12.34,5",
            "1..234",
            ".234",
            "1.2345",
            "007",
            "+1",
            "1e3",
            "1,5 ",
            " 1,5",
            "1,5x",
            "\u{661}",
            "1.234.56",
        ] {
            assert_eq!(decimal(text, COMMA_DOT), Err(Ambiguous), "{text:?}");
        }
        assert_eq!(decimal("1234,5", COMMA_DOT).as_deref(), Ok("1234.5"));
        assert_eq!(decimal("0,5", COMMA_DOT).as_deref(), Ok("0.5"));
        assert_eq!(decimal("1,50", COMMA_DOT).as_deref(), Ok("1.5"));
        let too_long = "1".repeat(29);
        assert_eq!(decimal(&too_long, COMMA_DOT), Err(Ambiguous));
    }

    #[test]
    fn number_locale_validates_its_characters() {
        assert!(NumberLocale::new(';', None).is_err());
        assert!(NumberLocale::new(',', Some(',')).is_err());
        assert!(NumberLocale::new('.', Some('x')).is_err());
        assert!(NumberLocale::new('.', Some(' ')).is_ok());
    }

    #[test]
    fn fr_other_04_date_order() {
        assert_eq!(
            date("03/04/2026", DateOrder::Dmy).as_deref(),
            Ok("2026-04-03")
        );
        assert_eq!(
            date("03/04/2026", DateOrder::Mdy).as_deref(),
            Ok("2026-03-04")
        );
        assert_eq!(
            date("2026/03/04", DateOrder::Ymd).as_deref(),
            Ok("2026-03-04")
        );
        assert_eq!(
            date("2026-03-04", DateOrder::Ymd).as_deref(),
            Ok("2026-03-04")
        );
        assert_eq!(
            date("3.4.2026", DateOrder::Dmy).as_deref(),
            Ok("2026-04-03")
        );
        for (text, order) in [
            ("03/04/26", DateOrder::Dmy),
            ("31/02/2026", DateOrder::Dmy),
            ("13/13/2026", DateOrder::Mdy),
            ("2026-03-04", DateOrder::Dmy),
            ("03/04/2026", DateOrder::Ymd),
            ("03/04-2026", DateOrder::Dmy),
            ("03/04/2026 ", DateOrder::Dmy),
            ("003/04/2026", DateOrder::Dmy),
            ("03/04/02026", DateOrder::Dmy),
            ("03/04", DateOrder::Dmy),
            ("", DateOrder::Dmy),
        ] {
            assert_eq!(date(text, order), Err(Ambiguous), "{text:?}");
        }
    }

    #[test]
    fn fr_mig_01_source_value() {
        let numbers = locale(COMMA_DOT);
        for (source, reason) in [
            (SourceValue::Null, UnknownReason::Null),
            (SourceValue::Empty, UnknownReason::Empty),
            (SourceValue::Text("?".into()), UnknownReason::Marker),
        ] {
            assert_eq!(
                parse_decimal_source(&source, numbers),
                SourceParse::Unknown(reason)
            );
            assert_eq!(
                parse_date_source(&source, DateOrder::Dmy),
                SourceParse::Unknown(reason)
            );
        }
        assert_eq!(
            parse_decimal_source(&SourceValue::Text("0".into()), numbers),
            SourceParse::Value(ExactDecimal::parse("0").expect("zero"))
        );
        assert_eq!(
            parse_decimal_source(&SourceValue::Text("abc".into()), numbers),
            SourceParse::Ambiguous
        );
        assert_eq!(
            parse_date_source(&SourceValue::Text("1/2/26".into()), DateOrder::Dmy),
            SourceParse::Ambiguous
        );
    }

    fn format_decimal(canonical: &str, locale: NumberLocale) -> String {
        let (sign, unsigned) = canonical
            .strip_prefix('-')
            .map_or(("", canonical), |rest| ("-", rest));
        let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let mut grouped = String::new();
        for (index, digit) in integer.chars().enumerate() {
            let boundary = index > 0 && (integer.len() - index) % 3 == 0;
            if let Some(group) = locale.group().filter(|_| boundary) {
                grouped.push(group);
            }
            grouped.push(digit);
        }
        let point = if fraction.is_empty() {
            String::new()
        } else {
            locale.decimal().to_string()
        };
        format!("{sign}{grouped}{point}{fraction}")
    }

    fn locales() -> impl Strategy<Value = NumberLocale> {
        prop_oneof![
            Just(locale(COMMA_DOT)),
            Just(locale(DOT_COMMA)),
            Just(locale((',', None))),
            Just(locale(('.', None))),
            Just(locale((',', Some(' ')))),
            Just(locale(('.', Some('\u{a0}')))),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn parse_inverts_format_for_decimals_up_to_28_digits(
            negative in any::<bool>(),
            integer in "[1-9][0-9]{0,27}|0",
            fraction in "[0-9]{0,27}",
            numbers in locales(),
        ) {
            let point = if fraction.is_empty() { "" } else { "." };
            let text = format!("{}{integer}{point}{fraction}", if negative { "-" } else { "" });
            let normalized = ExactDecimal::normalize(&text).expect("normalizes");
            prop_assume!(ExactDecimal::parse(&normalized).is_ok());
            let expected = ExactDecimal::parse(&normalized).expect("checked by assume");
            let shown = format_decimal(&expected.to_canonical_string(), numbers);
            prop_assert_eq!(parse_decimal(&shown, numbers), Ok(expected));
        }
    }
}
