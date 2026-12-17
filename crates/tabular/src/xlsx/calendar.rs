//! Spreadsheet serial dates, in the 1900 system (with its fictitious
//! 1900-02-29) and the 1904 system. Pure integer arithmetic.

use crate::{limits::TabularError, neutralise};

/// Days from 1970-01-01 (proleptic Gregorian).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted = i64::from((month + 9) % 12);
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn parse_iso(iso: &str) -> Option<(i64, u32, u32)> {
    if !neutralise::is_iso_date(iso) {
        return None;
    }
    let year: i64 = iso[0..4].parse().ok()?;
    let month: u32 = iso[5..7].parse().ok()?;
    let day: u32 = iso[8..10].parse().ok()?;
    ((1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day))
        .then_some((year, month, day))
}

/// Days from the 1900 system's day zero (1899-12-30).
fn since_1900_base(year: i64, month: u32, day: u32) -> i64 {
    days_from_civil(year, month, day) - days_from_civil(1899, 12, 30)
}

/// The serial of an ISO date in the 1900 system. `Ok(None)` for a valid date
/// before 1900-01-01, which the system cannot represent.
pub(super) fn to_serial(iso: &str) -> Result<Option<u32>, TabularError> {
    let (year, month, day) = parse_iso(iso).ok_or(TabularError::NotCanonical)?;
    let days = since_1900_base(year, month, day);
    Ok(match days {
        ..2 => None,
        2..=60 => u32::try_from(days - 1).ok(),
        _ => u32::try_from(days).ok(),
    })
}

/// The ISO date of a serial. `None` for serial 0 and the fictitious
/// 1900-02-29 in the 1900 system, and for anything past 9999-12-31.
pub(super) fn from_serial(serial: u64, epoch_1904: bool) -> Option<String> {
    let serial = i64::try_from(serial).ok()?;
    let days = if epoch_1904 {
        days_from_civil(1904, 1, 1) + serial
    } else {
        let days = match serial {
            1..=59 => serial + 1,
            61.. => serial,
            _ => return None,
        };
        days_from_civil(1899, 12, 30) + days
    };
    let (year, month, day) = civil_from_days(days);
    (year <= 9999).then(|| format!("{year:04}-{month:02}-{day:02}"))
}
