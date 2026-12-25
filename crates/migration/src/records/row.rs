//! Reading the fields of one staged row, and the account of what could not be read.

use std::collections::{BTreeMap, BTreeSet};

use wl_backend_api::{ReviewLine, ReviewReason};
use wl_domain::locale_parse::{DateOrder, NumberLocale, parse_date, parse_decimal};
use wl_domain::{CivilDate, CivilDateTime, CodeSet, Currency, CurrencyTable, Money, RecordId};

use crate::decode::SourceValue;
use crate::mapping::{ColumnMapping, TableMapping};
use crate::stage::{StagedPayload, StagedRow, StagedValue};

const YEAR_DIGITS: usize = 4;
const NO_DAY: &str = "1900-01-01";

/// The doubts found so far.
#[derive(Default)]
pub(super) struct Review {
    counts: BTreeMap<(String, ReviewReason), u64>,
    left_out: BTreeSet<RecordId>,
    kept: BTreeMap<(String, String, String), StagedPayload>,
}

impl Review {
    pub(super) fn note(&mut self, row: &Row<'_>, reason: ReviewReason) {
        *self
            .counts
            .entry((row.staged.table.clone(), reason))
            .or_insert(0) += 1;
    }

    /// The row is not loaded.
    pub(super) fn leave_out(&mut self, row: &Row<'_>, reason: ReviewReason) {
        self.note(row, reason);
        self.left_out.insert(row.staged.id);
    }

    pub(super) fn is_left_out(&self, row: &StagedRow) -> bool {
        self.left_out.contains(&row.id)
    }

    /// Notes the value of `target` and keeps it under its source column. An
    /// absent value is not noted: there is nothing to lose.
    pub(super) fn keep(&mut self, row: &Row<'_>, target: &str, reason: ReviewReason) {
        let value = match row.value(target) {
            Some(StagedValue::Text(text)) => text.clone(),
            Some(StagedValue::Money { minor, currency }) => match written(*minor, currency) {
                Some(text) => text,
                None => return,
            },
            Some(StagedValue::Unknown(_)) | None => return,
        };
        self.note(row, reason);
        let column = row.source_of(target).unwrap_or(target).to_owned();
        let (table, key) = (row.staged.table.clone(), row.staged.key.clone());
        self.kept.insert(
            (table.clone(), key.clone(), column.clone()),
            StagedPayload {
                table,
                key,
                column,
                value: SourceValue::Text(value),
            },
        );
    }

    pub(super) fn into_parts(self) -> (Vec<ReviewLine>, Vec<StagedPayload>) {
        let lines = self
            .counts
            .into_iter()
            .map(|((table, reason), count)| ReviewLine {
                table,
                reason,
                count,
            })
            .collect();
        (lines, self.kept.into_values().collect())
    }
}

fn written(minor: i64, currency: &str) -> Option<String> {
    let currency = CurrencyTable::builtin().get(currency).ok()?;
    Some(Money::from_minor(currency, minor).to_canonical_string())
}

/// A coded value of the source as the sheet translates it.
pub(super) struct SourceCode {
    pub(super) code: String,
    /// False when the column has a code list and this code is not in it.
    pub(super) listed: bool,
}

/// One staged row with what is needed to read it.
#[derive(Clone, Copy)]
pub(super) struct Row<'a> {
    pub(super) staged: &'a StagedRow,
    pub(super) table: &'a TableMapping,
    pub(super) locale: NumberLocale,
}

impl<'a> Row<'a> {
    fn column(&self, target: &str) -> Option<&'a ColumnMapping> {
        self.table.columns.iter().find(|c| c.target == target)
    }

    /// The source column mapped to `target`.
    pub(super) fn source_of(&self, target: &str) -> Option<&'a str> {
        self.column(target).map(|column| column.source.as_str())
    }

    fn value(&self, target: &str) -> Option<&'a StagedValue> {
        self.staged
            .fields
            .iter()
            .find(|field| field.target == target)
            .map(|field| &field.value)
    }

    /// The text as written; nothing for a missing, empty or blank value.
    pub(super) fn text(&self, target: &str) -> Option<&'a str> {
        match self.value(target)? {
            StagedValue::Text(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    }

    /// The key of the record the row names. Source ids start at 1: a zero names
    /// nothing.
    pub(super) fn reference(&self, target: &str) -> Option<&'a str> {
        self.text(target).filter(|key| *key != "0")
    }

    pub(super) fn owned(&self, target: &str) -> Option<String> {
        self.text(target).map(str::to_owned)
    }

    pub(super) fn code(&self, target: &str) -> Option<SourceCode> {
        let written = self.text(target)?;
        let codes = &self.column(target)?.codes;
        Some(match codes.get(written) {
            Some(code) => SourceCode {
                code: code.clone(),
                listed: true,
            },
            None => SourceCode {
                code: written.to_owned(),
                listed: codes.is_empty(),
            },
        })
    }

    /// The value of a code set, `None` when absent. A code outside the set is
    /// noted and its text kept; the second value is that text.
    pub(super) fn known<T: CodeSet>(
        &self,
        target: &str,
        review: &mut Review,
    ) -> (Option<T>, Option<String>) {
        let Some(source) = self.code(target) else {
            return (None, None);
        };
        let value = T::parse_code(&source.code);
        if value.is_none() {
            review.keep(self, target, ReviewReason::UnknownCode);
        }
        (value, Some(source.code))
    }

    /// A day with its time, midnight when the source gives none.
    pub(super) fn moment(&self, target: &str, review: &mut Review) -> Option<CivilDateTime> {
        let day = self.date(target, review)?;
        let clock = |part: Option<&str>| part.and_then(|digits| digits.parse::<u8>().ok());
        let time = self.text(target)?.trim().split([' ', 'T']).nth(1);
        let mut parts = time.unwrap_or_default().split(':');
        let (hour, minute) = (clock(parts.next()), clock(parts.next()));
        CivilDateTime::new(day, hour.unwrap_or(0), minute.unwrap_or(0))
            .or_else(|_| CivilDateTime::new(day, 0, 0))
            .ok()
    }

    /// A day in the order of the file; a time after it is ignored. The day SQL
    /// Server stores for a date never entered is no day.
    pub(super) fn date(&self, target: &str, review: &mut Review) -> Option<CivilDate> {
        let written = self.text(target)?.trim();
        let day = written.split([' ', 'T']).next().unwrap_or(written);
        if day == NO_DAY {
            return None;
        }
        let year_first = day.bytes().take_while(u8::is_ascii_digit).count() == YEAR_DIGITS;
        let order = if year_first {
            DateOrder::Ymd
        } else if self.locale.decimal() == ',' {
            DateOrder::Dmy
        } else {
            // Day and month cannot be told apart in a file written this way.
            review.keep(self, target, ReviewReason::UnreadableValue);
            return None;
        };
        let parsed = parse_date(day, order).ok();
        if parsed.is_none() {
            review.keep(self, target, ReviewReason::UnreadableValue);
        }
        parsed
    }

    /// A number in canonical form.
    pub(super) fn decimal(&self, target: &str, review: &mut Review) -> Option<String> {
        let written = self.text(target)?;
        let parsed = parse_decimal(written.trim(), self.locale).ok();
        if parsed.is_none() {
            review.keep(self, target, ReviewReason::UnreadableValue);
        }
        parsed.map(|value| value.to_canonical_string())
    }

    /// An amount: a money column carries its currency, any other column is
    /// read in `currency`.
    pub(super) fn money(
        &self,
        target: &str,
        currency: Option<Currency>,
        review: &mut Review,
    ) -> Option<Money> {
        if let Some(StagedValue::Money { minor, currency }) = self.value(target) {
            let currency = CurrencyTable::builtin().get(currency).ok()?;
            return Some(Money::from_minor(currency, *minor));
        }
        let number = self.decimal(target, review)?;
        let amount = currency.and_then(|currency| Money::parse(currency, &number).ok());
        if amount.is_none() {
            review.keep(self, target, ReviewReason::UnreadableValue);
        }
        amount
    }

    /// The currency column of the row; an unknown code is noted.
    pub(super) fn currency(&self, review: &mut Review) -> Option<Currency> {
        let source = self.code("currency")?;
        let currency = CurrencyTable::builtin().get(&source.code).ok();
        if currency.is_none() {
            review.keep(self, "currency", ReviewReason::UnknownCode);
        }
        currency
    }
}
