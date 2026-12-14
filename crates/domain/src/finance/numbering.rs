//! The text of a legal number and the period that owns its counter.

use crate::CivilDate;

use super::FinanceError;
use super::codes::{DocumentKind, ResetPeriod};

const MAX_MIN_DIGITS: u8 = 12;
const LITERAL_PUNCTUATION: &str = " -/._";
const DEFAULT_MIN_DIGITS: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Year,
    ShortYear,
    Month,
    Literal(char),
}

const TOKENS: [(&str, Part); 3] = [
    ("{YYYY}", Part::Year),
    ("{YY}", Part::ShortYear),
    ("{MM}", Part::Month),
];

/// A validated prefix, suffix, minimum digit width and reset rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberFormat {
    prefix: Vec<Part>,
    suffix: Vec<Part>,
    min_digits: u8,
    reset: ResetPeriod,
}

impl NumberFormat {
    /// Prefix and suffix are ASCII letters and digits, space, `- / . _` and the
    /// tokens `{YYYY}`, `{YY}` and `{MM}`. A format that resets must show the
    /// period it resets on.
    pub fn new(
        prefix: &str,
        suffix: &str,
        min_digits: u8,
        reset: ResetPeriod,
    ) -> Result<Self, FinanceError> {
        let format = Self {
            prefix: parts(prefix)?,
            suffix: parts(suffix)?,
            min_digits,
            reset,
        };
        let has_year = format.shows(Part::Year) || format.shows(Part::ShortYear);
        let shows_period = match reset {
            ResetPeriod::Never => true,
            ResetPeriod::Yearly => has_year,
            ResetPeriod::Monthly => has_year && format.shows(Part::Month),
        };
        if !(1..=MAX_MIN_DIGITS).contains(&min_digits) || !shows_period {
            return Err(FinanceError::SequenceFormat);
        }
        Ok(format)
    }

    /// The built-in yearly format: `2027-0001`, or `NC-2027-0001` for credit
    /// notes.
    pub fn default_for(kind: DocumentKind) -> Self {
        let lead = match kind {
            DocumentKind::Invoice => "",
            DocumentKind::CreditNote => "NC-",
        };
        let year = [Part::Year, Part::Literal('-')];
        Self {
            prefix: lead.chars().map(Part::Literal).chain(year).collect(),
            suffix: Vec::new(),
            min_digits: DEFAULT_MIN_DIGITS,
            reset: ResetPeriod::Yearly,
        }
    }

    /// A value wider than the minimum is written in full.
    pub fn render(&self, date: CivilDate, value: u64) -> String {
        let width = usize::from(self.min_digits);
        format!(
            "{}{value:0width$}{}",
            expand(&self.prefix, date),
            expand(&self.suffix, date)
        )
    }

    /// The counter a document of this date draws from: `-`, `YYYY` or
    /// `YYYY-MM`.
    pub fn period_key(&self, date: CivilDate) -> String {
        match self.reset {
            ResetPeriod::Never => "-".to_owned(),
            ResetPeriod::Yearly => format!("{:04}", date.year()),
            ResetPeriod::Monthly => format!("{:04}-{:02}", date.year(), date.month()),
        }
    }

    fn shows(&self, part: Part) -> bool {
        self.prefix.contains(&part) || self.suffix.contains(&part)
    }
}

fn parts(text: &str) -> Result<Vec<Part>, FinanceError> {
    let mut parsed = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let token = TOKENS.iter().find(|(token, _)| rest.starts_with(token));
        let (part, length) = match token {
            Some(&(token, part)) => (part, token.len()),
            None if is_literal(first) => (Part::Literal(first), first.len_utf8()),
            None => return Err(FinanceError::SequenceFormat),
        };
        parsed.push(part);
        rest = &rest[length..];
    }
    Ok(parsed)
}

fn is_literal(character: char) -> bool {
    character.is_ascii_alphanumeric() || LITERAL_PUNCTUATION.contains(character)
}

fn expand(parts: &[Part], date: CivilDate) -> String {
    parts
        .iter()
        .map(|part| match part {
            Part::Year => format!("{:04}", date.year()),
            Part::ShortYear => format!("{:02}", date.year() % 100),
            Part::Month => format!("{:02}", date.month()),
            Part::Literal(character) => character.to_string(),
        })
        .collect()
}
