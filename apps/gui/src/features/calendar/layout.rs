//! Where an entry of the calendar goes: the span each mode asks for, how the
//! period is stepped and which day an entry falls on. Pure functions of dates,
//! so that the four views place the same entries the same way.

use wl_backend_api::{CalendarEntry, CivilDate};

/// The days the timeline reaches, its first day included.
pub const TIMELINE_DAYS: i64 = 90;
const DAYS_PER_WEEK: i64 = 7;
const LAST_DAY_OF_MONTH: [u8; 4] = [31, 30, 29, 28];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    Day,
    #[default]
    Week,
    Month,
    Timeline,
}

/// The weekday of a date, Monday being 0 (Sakamoto's method).
pub fn weekday(date: CivilDate) -> u8 {
    const OFFSET: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let month = i32::from(date.month());
    let year = date.year() - i32::from(month < 3);
    let leap_days = year / 4 - year / 100 + year / 400;
    let from_sunday = (year + leap_days + OFFSET[(month - 1) as usize] + i32::from(date.day())) % 7;
    ((from_sunday + 6) % 7) as u8
}

fn plus(date: CivilDate, days: i64) -> CivilDate {
    date.checked_add_days(days).unwrap_or(date)
}

fn first_of_month(date: CivilDate) -> CivilDate {
    plus(date, 1 - i64::from(date.day()))
}

fn last_of_month(date: CivilDate) -> CivilDate {
    let found = LAST_DAY_OF_MONTH
        .iter()
        .find_map(|day| CivilDate::new(date.year(), date.month(), *day).ok());
    found.unwrap_or(date)
}

fn monday_of(date: CivilDate) -> CivilDate {
    plus(date, -i64::from(weekday(date)))
}

/// The first and last day, both counted, that the mode shows around the anchor.
pub fn span(mode: Mode, anchor: CivilDate) -> (CivilDate, CivilDate) {
    match mode {
        Mode::Day => (anchor, anchor),
        Mode::Week => {
            let monday = monday_of(anchor);
            (monday, plus(monday, DAYS_PER_WEEK - 1))
        }
        Mode::Month => (first_of_month(anchor), last_of_month(anchor)),
        Mode::Timeline => (anchor, plus(anchor, TIMELINE_DAYS - 1)),
    }
}

/// The anchor of the period before (-1) or after (1) the one of the anchor.
pub fn step(mode: Mode, anchor: CivilDate, direction: i64) -> CivilDate {
    match mode {
        Mode::Day => plus(anchor, direction),
        Mode::Week => plus(anchor, direction * DAYS_PER_WEEK),
        Mode::Timeline => plus(anchor, direction * TIMELINE_DAYS),
        Mode::Month => {
            let first = first_of_month(anchor);
            if direction < 0 {
                first_of_month(plus(first, -1))
            } else {
                plus(last_of_month(first), 1)
            }
        }
    }
}

/// The days of the weeks that hold the month, Monday first: the cells of the
/// month grid, 7 to a row.
pub fn month_cells(anchor: CivilDate) -> Vec<CivilDate> {
    let (first, last) = span(Mode::Month, anchor);
    let end = plus(monday_of(last), DAYS_PER_WEEK - 1);
    let mut cells = Vec::new();
    let mut day = monday_of(first);
    while day <= end {
        cells.push(day);
        let next = plus(day, 1);
        if next == day {
            break;
        }
        day = next;
    }
    cells
}

/// The indexes of the entries that fall in the span, per day, in date order. An
/// entry outside the span is not placed, whatever the backend sent.
pub fn place(
    mode: Mode,
    anchor: CivilDate,
    entries: &[CalendarEntry],
) -> Vec<(CivilDate, Vec<usize>)> {
    let (from, to) = span(mode, anchor);
    let mut inside: Vec<usize> = (0..entries.len())
        .filter(|&index| (from..=to).contains(&entries[index].on))
        .collect();
    inside.sort_by_key(|&index| (entries[index].on, entries[index].at));
    let mut days: Vec<(CivilDate, Vec<usize>)> = Vec::new();
    for index in inside {
        match days.last_mut() {
            Some((on, group)) if *on == entries[index].on => group.push(index),
            _ => days.push((entries[index].on, vec![index])),
        }
    }
    days
}
