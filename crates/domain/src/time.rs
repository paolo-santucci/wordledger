//! UTC instants, calendar dates and the injected clock. Nothing here reads the
//! system time.

use std::fmt;
use std::sync::atomic::{AtomicI64, Ordering};

use serde::{Deserialize, Serialize};

use crate::DomainError;

const MILLIS_PER_DAY: i64 = 86_400_000;
/// `0000-01-01T00:00:00.000Z`, the first instant with a four-digit year.
const MIN_MILLIS: i64 = -62_167_219_200_000;
/// `9999-12-31T23:59:59.999Z`, the last instant with a four-digit year.
const MAX_MILLIS: i64 = 253_402_300_799_999;
/// `0` stands for any ASCII digit; every other byte stands for itself.
const DATE_SHAPE: &str = "0000-00-00";
const DATE_TIME_SHAPE: &str = "0000-00-00T00:00";
const TIMESTAMP_SHAPE: &str = "0000-00-00T00:00:00.000Z";

/// Unix milliseconds, limited to the years 0000 to 9999 so that the RFC 3339
/// text form always round-trips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct UtcTimestamp(i64);

impl UtcTimestamp {
    pub fn from_unix_millis(millis: i64) -> Option<Self> {
        (MIN_MILLIS..=MAX_MILLIS)
            .contains(&millis)
            .then_some(Self(millis))
    }

    pub fn unix_millis(self) -> i64 {
        self.0
    }

    /// Always `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    pub fn to_rfc3339(self) -> String {
        let of_day = self.0.rem_euclid(MILLIS_PER_DAY);
        let (seconds, millis) = (of_day / 1_000, of_day % 1_000);
        let (hour, minute, second) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
        format!(
            "{}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z",
            self.date()
        )
    }

    /// Accepts only the form written by [`Self::to_rfc3339`]: no other offset,
    /// precision or separator.
    pub fn parse_rfc3339(text: &str) -> Result<Self, DomainError> {
        require_shape(text, TIMESTAMP_SHAPE)?;
        let date = CivilDate::parse(&text[..10])?;
        let hour = number::<i64>(&text[11..13])?;
        let minute = number::<i64>(&text[14..16])?;
        let second = number::<i64>(&text[17..19])?;
        let millis = number::<i64>(&text[20..23])?;
        if hour > 23 || minute > 59 || second > 59 {
            return Err(DomainError::InvalidValue);
        }
        let of_day = ((hour * 60 + minute) * 60 + second) * 1_000 + millis;
        Ok(Self(date.days_since_epoch() * MILLIS_PER_DAY + of_day))
    }

    pub fn date(self) -> CivilDate {
        CivilDate::from_days_since_epoch(self.0.div_euclid(MILLIS_PER_DAY))
    }

    /// `None` when the result would leave the years 0000 to 9999.
    pub fn checked_add_millis(self, millis: i64) -> Option<Self> {
        self.0.checked_add(millis).and_then(Self::from_unix_millis)
    }
}

impl TryFrom<String> for UtcTimestamp {
    type Error = DomainError;

    fn try_from(text: String) -> Result<Self, DomainError> {
        Self::parse_rfc3339(&text)
    }
}

impl From<UtcTimestamp> for String {
    fn from(timestamp: UtcTimestamp) -> Self {
        timestamp.to_rfc3339()
    }
}

/// A day of the proleptic Gregorian calendar in the years 0000 to 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CivilDate {
    year: i32,
    month: u8,
    day: u8,
}

impl CivilDate {
    pub fn new(year: i32, month: u8, day: u8) -> Result<Self, DomainError> {
        let date = Self { year, month, day };
        let plausible =
            (0..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
        // A day past the end of its month normalizes to a different date.
        if plausible && Self::from_days_since_epoch(date.days_since_epoch()) == date {
            Ok(date)
        } else {
            Err(DomainError::InvalidValue)
        }
    }

    /// Exactly `YYYY-MM-DD`.
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        require_shape(text, DATE_SHAPE)?;
        Self::new(
            number(&text[..4])?,
            number(&text[5..7])?,
            number(&text[8..])?,
        )
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// `None` when the result would leave the years 0000 to 9999.
    pub fn checked_add_days(self, days: i64) -> Option<Self> {
        let first = Self {
            year: 0,
            month: 1,
            day: 1,
        };
        let last = Self {
            year: 9999,
            month: 12,
            day: 31,
        };
        self.days_since_epoch()
            .checked_add(days)
            .filter(|day| (first.days_since_epoch()..=last.days_since_epoch()).contains(day))
            .map(Self::from_days_since_epoch)
    }

    /// ISO 8601 week-based year and week number.
    pub fn iso_week(self) -> (i32, u8) {
        let days = self.days_since_epoch();
        // 1970-01-01 was a Thursday; Monday is 0.
        let weekday = (days + 3).rem_euclid(7);
        // A week belongs to the year that holds its Thursday.
        let thursday = Self::from_days_since_epoch(days - weekday + 3);
        let new_year = Self {
            month: 1,
            day: 1,
            ..thursday
        };
        let elapsed = thursday.days_since_epoch() - new_year.days_since_epoch();
        // At most 365 days have elapsed, so the week is at most 53.
        (thursday.year, (elapsed / 7 + 1) as u8)
    }

    /// Calendar year and month.
    pub fn month_key(self) -> (i32, u8) {
        (self.year, self.month)
    }

    // The two conversions below are Howard Hinnant's civil calendar algorithms.
    // They count years from 1 March so that the leap day falls last.
    fn days_since_epoch(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    fn from_days_since_epoch(days: i64) -> Self {
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = (shifted_month + 2) % 12 + 1;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        // Month and day are in 1..=31; timestamps keep the year within four digits.
        Self {
            year: year as i32,
            month: month as u8,
            day: day as u8,
        }
    }
}

impl fmt::Display for CivilDate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

impl TryFrom<String> for CivilDate {
    type Error = DomainError;

    fn try_from(text: String) -> Result<Self, DomainError> {
        Self::parse(&text)
    }
}

impl From<CivilDate> for String {
    fn from(date: CivilDate) -> Self {
        date.to_string()
    }
}

pub(crate) fn require_shape(text: &str, shape: &str) -> Result<(), DomainError> {
    let matches = text.len() == shape.len()
        && text
            .bytes()
            .zip(shape.bytes())
            .all(|(byte, expected)| match expected {
                b'0' => byte.is_ascii_digit(),
                _ => byte == expected,
            });
    if matches {
        Ok(())
    } else {
        Err(DomainError::InvalidValue)
    }
}

pub(crate) fn number<T: std::str::FromStr>(digits: &str) -> Result<T, DomainError> {
    digits.parse().map_err(|_| DomainError::InvalidValue)
}

/// A wall-clock date and time as the user entered it, with no time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CivilDateTime {
    date: CivilDate,
    hour: u8,
    minute: u8,
}

impl CivilDateTime {
    pub fn new(date: CivilDate, hour: u8, minute: u8) -> Result<Self, DomainError> {
        if hour > 23 || minute > 59 {
            return Err(DomainError::InvalidValue);
        }
        Ok(Self { date, hour, minute })
    }

    /// Exactly `YYYY-MM-DDTHH:MM`.
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        require_shape(text, DATE_TIME_SHAPE)?;
        Self::new(
            CivilDate::parse(&text[..10])?,
            number(&text[11..13])?,
            number(&text[14..])?,
        )
    }

    pub fn date(self) -> CivilDate {
        self.date
    }

    pub fn hour(self) -> u8 {
        self.hour
    }

    pub fn minute(self) -> u8 {
        self.minute
    }
}

impl fmt::Display for CivilDateTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}T{:02}:{:02}",
            self.date, self.hour, self.minute
        )
    }
}

impl TryFrom<String> for CivilDateTime {
    type Error = DomainError;

    fn try_from(text: String) -> Result<Self, DomainError> {
        Self::parse(&text)
    }
}

impl From<CivilDateTime> for String {
    fn from(at: CivilDateTime) -> Self {
        at.to_string()
    }
}

/// The only source of current time for business and audit code.
pub trait Clock: Send + Sync {
    fn now(&self) -> UtcTimestamp;
}

/// A clock that moves only when told to, for tests and fixtures.
#[derive(Debug)]
pub struct FixedClock(AtomicI64);

impl FixedClock {
    pub fn new(now: UtcTimestamp) -> Self {
        Self(AtomicI64::new(now.0))
    }

    pub fn set(&self, now: UtcTimestamp) {
        self.0.store(now.0, Ordering::SeqCst);
    }

    /// Returns the new time, or `None` leaving the clock unchanged when it
    /// would leave the representable years.
    pub fn advance(&self, millis: i64) -> Option<UtcTimestamp> {
        let mut now = self.0.load(Ordering::SeqCst);
        loop {
            let next = UtcTimestamp(now).checked_add_millis(millis)?;
            match self
                .0
                .compare_exchange(now, next.0, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return Some(next),
                Err(actual) => now = actual,
            }
        }
    }
}

impl Clock for FixedClock {
    fn now(&self) -> UtcTimestamp {
        UtcTimestamp(self.0.load(Ordering::SeqCst))
    }
}
