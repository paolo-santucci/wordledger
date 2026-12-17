//! Locale text for decimals, rates and dates. Integer arithmetic only.

/// The two spellings of the source files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    /// `dd/mm/yyyy` and `1.234,56`.
    It,
    /// `yyyy-mm-dd` and `1234.56`.
    Iso,
}

impl Locale {
    pub fn label(self) -> &'static str {
        match self {
            Self::It => "it",
            Self::Iso => "iso",
        }
    }
}

/// An amount in minor units at `scale` decimals (a scale of 0 prints no
/// separator).
pub fn decimal(minor: i64, scale: u32, locale: Locale) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let magnitude = minor.unsigned_abs();
    let unit = 10_u64.pow(scale);
    let whole = digits(magnitude / unit, locale);
    if scale == 0 {
        return format!("{sign}{whole}");
    }
    let mark = if locale == Locale::It { ',' } else { '.' };
    let fraction = magnitude % unit;
    format!(
        "{sign}{whole}{mark}{fraction:0width$}",
        width = scale as usize
    )
}

fn digits(whole: u64, locale: Locale) -> String {
    let plain = whole.to_string();
    if locale == Locale::Iso {
        return plain;
    }
    let mut out = String::new();
    for (position, digit) in plain.chars().enumerate() {
        if position > 0 && (plain.len() - position).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    out
}

/// A rate in ten-thousandths, always four decimals.
pub fn rate(ten_thousandths: i64, locale: Locale) -> String {
    decimal(ten_thousandths, 4, locale)
}

/// A calendar date.
pub fn date(year: u32, month: u32, day: u32, locale: Locale) -> String {
    match locale {
        Locale::It => format!("{day:02}/{month:02}/{year}"),
        Locale::Iso => format!("{year}-{month:02}-{day:02}"),
    }
}

fn stamp(counter: usize) -> (u32, u32, u32) {
    let year = 2019 + (counter % 7) as u32;
    let month = 1 + (counter * 5 % 12) as u32;
    let day = 1 + (counter * 7 % 28) as u32;
    (year, month, day)
}

/// A valid date derived from a counter; days stop at 28 so every month holds.
pub fn dated(counter: usize, locale: Locale) -> String {
    let (year, month, day) = stamp(counter);
    date(year, month, day, locale)
}

/// The same day one month later: a due date after the date of `counter`.
pub fn month_after(counter: usize, locale: Locale) -> String {
    let (year, month, day) = stamp(counter);
    if month == 12 {
        date(year + 1, 1, day, locale)
    } else {
        date(year, month + 1, day, locale)
    }
}
