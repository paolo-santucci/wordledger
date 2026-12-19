//! Work timer arithmetic in integer seconds. Pure functions: the caller injects the
//! clock reading, and no floating point is used anywhere.

use std::fmt;

use crate::{ExactDecimal, Quantity, UnitKind, UtcTimestamp};

const MILLIS_PER_SECOND: i64 = 1000;
const SECONDS_PER_HOUR: u128 = 3600;
const SECONDS_PER_MINUTE: u128 = 60;
const MAX_QUANTITY_SCALE: u32 = 6;

/// Why a timer computation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerError {
    /// The job's unit is not a time unit (`UNIT_NOT_TIME` at the contract).
    UnitNotTime,
    /// The requested scale exceeds the quantity scale.
    ScaleTooLarge,
    Overflow,
}

impl fmt::Display for TimerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnitNotTime => "unit is not a time unit",
            Self::ScaleTooLarge => "scale too large",
            Self::Overflow => "arithmetic overflow",
        })
    }
}

impl std::error::Error for TimerError {}

/// The unit a duration is converted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeUnit {
    Hours,
    Minutes,
}

impl TimeUnit {
    fn seconds(self) -> u128 {
        match self {
            Self::Hours => SECONDS_PER_HOUR,
            Self::Minutes => SECONDS_PER_MINUTE,
        }
    }
}

/// The time unit of a job unit kind; only `hours` is a time unit.
pub fn time_unit(kind: UnitKind) -> Result<TimeUnit, TimerError> {
    match kind {
        UnitKind::Hours => Ok(TimeUnit::Hours),
        _ => Err(TimerError::UnitNotTime),
    }
}

/// Tracked time and whether the clock stood before the open interval's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elapsed {
    pub seconds: u64,
    pub clock_went_back: bool,
}

fn whole_seconds(from: UtcTimestamp, to: UtcTimestamp) -> u64 {
    let millis = to.unix_millis().saturating_sub(from.unix_millis());
    u64::try_from(millis / MILLIS_PER_SECOND).unwrap_or(0)
}

/// Closed intervals plus `max(0, now - open_start)`. An open start after `now`
/// contributes zero and sets `clock_went_back`.
pub fn elapsed(
    closed: &[(UtcTimestamp, UtcTimestamp)],
    open_start: Option<UtcTimestamp>,
    now: UtcTimestamp,
) -> Result<Elapsed, TimerError> {
    let mut seconds = 0_u64;
    for &(start, end) in closed {
        seconds = seconds
            .checked_add(whole_seconds(start, end))
            .ok_or(TimerError::Overflow)?;
    }
    let mut clock_went_back = false;
    if let Some(start) = open_start {
        clock_went_back = now.unix_millis() < start.unix_millis();
        seconds = seconds
            .checked_add(whole_seconds(start, now))
            .ok_or(TimerError::Overflow)?;
    }
    Ok(Elapsed {
        seconds,
        clock_went_back,
    })
}

/// Seconds credited when an interrupted session is stopped at `requested_stop`:
/// the stop is bounded above by `now` and below by `start`.
pub fn recovered_seconds(
    start: UtcTimestamp,
    requested_stop: UtcTimestamp,
    now: UtcTimestamp,
) -> u64 {
    let stop = if requested_stop.unix_millis() > now.unix_millis() {
        now
    } else {
        requested_stop
    };
    whole_seconds(start, stop)
}

/// `seconds` in `unit` as an integer count of 10^-scale, rounded half up.
fn scaled_units(seconds: u64, unit: TimeUnit, scale: u32) -> Result<u128, TimerError> {
    if scale > MAX_QUANTITY_SCALE {
        return Err(TimerError::ScaleTooLarge);
    }
    let numerator = u128::from(seconds) * 10_u128.pow(scale);
    let divisor = unit.seconds();
    Ok((numerator * 2 + divisor) / (divisor * 2))
}

/// Fixed-scale decimal text of `units` counted in 10^-scale (`150`, 2 -> `1.50`).
fn fixed_text(units: u128, scale: u32) -> String {
    let digits = scale as usize;
    if digits == 0 {
        return units.to_string();
    }
    let padded = format!("{units:0>width$}", width = digits + 1);
    let (whole, fraction) = padded.split_at(padded.len() - digits);
    format!("{whole}.{fraction}")
}

/// `seconds` as hours or minutes at exactly `scale` fractional digits, rounded
/// half up, as display and storage text (`5400` s, hours, 2 -> `1.50`).
pub fn convert_fixed(seconds: u64, unit: TimeUnit, scale: u32) -> Result<String, TimerError> {
    scaled_units(seconds, unit, scale).map(|units| fixed_text(units, scale))
}

/// The same value as [`convert_fixed`] as a [`Quantity`], whose canonical
/// text drops trailing zeros.
pub fn convert(seconds: u64, unit: TimeUnit, scale: u32) -> Result<Quantity, TimerError> {
    let text = convert_fixed(seconds, unit, scale)?;
    let canonical = ExactDecimal::normalize(&text).map_err(|_| TimerError::Overflow)?;
    Quantity::parse(&canonical).map_err(|_| TimerError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn at(hms: (i64, i64, i64)) -> UtcTimestamp {
        let millis = (hms.0 * 3600 + hms.1 * 60 + hms.2) * 1000;
        UtcTimestamp::from_unix_millis(millis).expect("in range")
    }

    #[test]
    fn fr_other_02_elapsed() {
        let closed = [(at((9, 0, 0)), at((9, 30, 0)))];
        let total = elapsed(&closed, Some(at((10, 0, 0))), at((10, 20, 0))).expect("sum");
        assert_eq!(
            total,
            Elapsed {
                seconds: 3000,
                clock_went_back: false
            }
        );

        let back = elapsed(&closed, Some(at((10, 0, 0))), at((9, 59, 0))).expect("sum");
        assert_eq!(
            back,
            Elapsed {
                seconds: 1800,
                clock_went_back: true
            }
        );
    }

    #[test]
    fn recovery_stop_is_bounded_by_start_and_now() {
        let start = at((10, 0, 0));
        let now = at((10, 20, 0));
        assert_eq!(recovered_seconds(start, at((10, 5, 0)), now), 300);
        assert_eq!(recovered_seconds(start, at((11, 0, 0)), now), 1200);
        assert_eq!(recovered_seconds(start, at((9, 0, 0)), now), 0);
    }

    fn hours(seconds: u64, scale: u32) -> String {
        convert_fixed(seconds, TimeUnit::Hours, scale).expect("scale")
    }

    #[test]
    fn fr_other_02_convert() {
        assert_eq!(hours(5400, 2), "1.50");
        assert_eq!(hours(1, 2), "0.00");
        assert_eq!(hours(36, 2), "0.01");
        assert_eq!(hours(18, 2), "0.01");
        assert_eq!(hours(17, 2), "0.00");
        assert_eq!(
            convert_fixed(5400, TimeUnit::Minutes, 2).as_deref(),
            Ok("90.00")
        );
        let quantity = convert(5400, TimeUnit::Hours, 2).expect("scale");
        assert_eq!(quantity, Quantity::parse("1.5").expect("quantity"));
        assert_eq!(
            convert_fixed(1, TimeUnit::Hours, 7),
            Err(TimerError::ScaleTooLarge)
        );
    }

    #[test]
    fn fr_other_02_unit_kind() {
        assert_eq!(time_unit(UnitKind::Hours), Ok(TimeUnit::Hours));
        for kind in [
            UnitKind::Words,
            UnitKind::Pages,
            UnitKind::Flat,
            UnitKind::Custom,
        ] {
            assert_eq!(time_unit(kind), Err(TimerError::UnitNotTime));
        }
    }

    proptest! {
        #[test]
        fn converting_then_summing_stays_within_two_half_units(
            a in 0_u64..10_000_000, b in 0_u64..10_000_000, scale in 0_u32..=6,
        ) {
            for unit in [TimeUnit::Hours, TimeUnit::Minutes] {
                let each = scaled_units(a, unit, scale).unwrap() + scaled_units(b, unit, scale).unwrap();
                let whole = scaled_units(a + b, unit, scale).unwrap();
                prop_assert!(each.abs_diff(whole) <= 1);
            }
        }
    }
}
