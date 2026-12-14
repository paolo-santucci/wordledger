use super::*;

fn timestamp(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).expect("valid timestamp")
}

fn date(year: i32, month: u8, day: u8) -> CivilDate {
    CivilDate::new(year, month, day).expect("valid date")
}

#[test]
fn rfc3339_milliseconds_round_trip() {
    for (text, millis) in [
        ("1970-01-01T00:00:00.000Z", 0),
        ("1969-12-31T23:59:59.999Z", -1),
        ("2000-02-29T12:34:56.789Z", 951_827_696_789),
        ("0000-01-01T00:00:00.000Z", -62_167_219_200_000),
        ("9999-12-31T23:59:59.999Z", 253_402_300_799_999),
    ] {
        assert_eq!(timestamp(text).unix_millis(), millis, "{text}");
        assert_eq!(timestamp(text).to_rfc3339(), text);
        assert_eq!(
            UtcTimestamp::from_unix_millis(millis),
            Some(timestamp(text))
        );
    }
}

#[test]
fn every_day_of_two_gregorian_cycles_round_trips_in_order() {
    let day = 86_400_000;
    let mut current = timestamp("1600-01-01T00:00:00.000Z");
    let mut previous = current.date();
    for _ in 0..(2 * 146_097) {
        current = current.checked_add_millis(day).expect("in range");
        assert!(current.date() > previous);
        assert_eq!(timestamp(&current.to_rfc3339()), current);
        previous = current.date();
    }
    assert_eq!(previous, date(2400, 1, 1));
}

#[test]
fn only_the_canonical_utc_form_is_accepted() {
    for text in [
        "2025-01-01T00:00:00.000+01:00",
        "2025-01-01T00:00:00.000+00:00",
        "2025-01-01T00:00:00.000",
        "2025-01-01T00:00:00Z",
        "2025-01-01T00:00:00.00Z",
        "2025-01-01 00:00:00.000Z",
        "2025-01-01t00:00:00.000z",
        "2025-01-01",
        "2025-13-01T00:00:00.000Z",
        "2025-00-01T00:00:00.000Z",
        "2025-02-29T00:00:00.000Z",
        "2100-02-29T00:00:00.000Z",
        "2025-04-31T00:00:00.000Z",
        "2025-01-01T24:00:00.000Z",
        "2025-01-01T00:60:00.000Z",
        "2025-01-01T00:00:60.000Z",
        "+025-01-01T00:00:00.000Z",
        "２025-01-01T00:00:00.000Z",
        " 2025-01-01T00:00:00.000Z",
        "",
    ] {
        assert_eq!(
            UtcTimestamp::parse_rfc3339(text),
            Err(DomainError::InvalidValue),
            "{text:?}"
        );
    }
}

#[test]
fn arithmetic_leaving_the_representable_years_returns_none() {
    let last = timestamp("9999-12-31T23:59:59.999Z");
    assert_eq!(last.checked_add_millis(1), None);
    assert_eq!(last.checked_add_millis(i64::MAX), None);
    let first = timestamp("0000-01-01T00:00:00.000Z");
    assert_eq!(first.checked_add_millis(-1), None);
    assert_eq!(first.checked_add_millis(i64::MIN), None);
    assert_eq!(UtcTimestamp::from_unix_millis(i64::MAX), None);
}

#[test]
fn civil_date_text_round_trips_and_rejects_impossible_days() {
    let leap = CivilDate::parse("2024-02-29").expect("leap day");
    assert_eq!((leap.year(), leap.month(), leap.day()), (2024, 2, 29));
    assert_eq!(leap.to_string(), "2024-02-29");
    for text in ["2025-02-29", "2025-1-01", "2025-01-01Z", "25-01-01", ""] {
        assert_eq!(
            CivilDate::parse(text),
            Err(DomainError::InvalidValue),
            "{text:?}"
        );
    }
    assert_eq!(CivilDate::new(10_000, 1, 1), Err(DomainError::InvalidValue));
    assert_eq!(CivilDate::new(-1, 1, 1), Err(DomainError::InvalidValue));
}

#[test]
fn iso_weeks_and_month_keys_cross_year_ends() {
    for (day, iso_week) in [
        (date(2024, 12, 29), (2024, 52)),
        (date(2024, 12, 30), (2025, 1)),
        (date(2025, 1, 5), (2025, 1)),
        (date(2025, 1, 6), (2025, 2)),
        (date(2020, 12, 31), (2020, 53)),
        (date(2021, 1, 3), (2020, 53)),
        (date(2021, 1, 4), (2021, 1)),
        (date(2024, 2, 29), (2024, 9)),
    ] {
        assert_eq!(day.iso_week(), iso_week, "{day}");
    }
    assert_eq!(date(2024, 12, 30).month_key(), (2024, 12));
    assert_eq!(date(2024, 2, 29).month_key(), (2024, 2));
}

#[test]
fn fixed_clock_moves_only_when_told_including_backwards() {
    let start = timestamp("2025-01-01T00:00:00.000Z");
    let clock = FixedClock::new(start);
    let shared: &dyn Clock = &clock;
    assert_eq!(shared.now(), start);
    assert_eq!(clock.advance(1_500), start.checked_add_millis(1_500));
    assert_eq!(shared.now().to_rfc3339(), "2025-01-01T00:00:01.500Z");
    let earlier = timestamp("2024-06-01T00:00:00.000Z");
    clock.set(earlier);
    assert_eq!(shared.now(), earlier);
    assert_eq!(clock.advance(i64::MAX), None);
    assert_eq!(shared.now(), earlier);
}

#[test]
fn timestamps_serialize_as_rfc3339_strings() {
    let value = timestamp("2025-01-01T00:00:00.000Z");
    let json = serde_json::to_string(&value).expect("serializes");
    assert_eq!(json, "\"2025-01-01T00:00:00.000Z\"");
    assert_eq!(
        serde_json::from_str::<UtcTimestamp>(&json).ok(),
        Some(value)
    );
    assert!(serde_json::from_str::<UtcTimestamp>("\"2025-01-01\"").is_err());
}

#[test]
fn checked_add_days_crosses_months_and_stays_in_four_digit_years() {
    assert_eq!(
        date(2027, 1, 10).checked_add_days(60),
        Some(date(2027, 3, 11))
    );
    assert_eq!(
        date(2028, 3, 1).checked_add_days(-1),
        Some(date(2028, 2, 29))
    );
    assert_eq!(
        date(9999, 12, 30).checked_add_days(1),
        Some(date(9999, 12, 31))
    );
    assert_eq!(date(9999, 12, 31).checked_add_days(1), None);
    assert_eq!(date(0, 1, 1).checked_add_days(-1), None);
    for days in [i64::MAX, i64::MIN] {
        assert_eq!(date(2027, 1, 10).checked_add_days(days), None);
    }
}
