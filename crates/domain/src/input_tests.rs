use proptest::prelude::*;

use super::input::*;
use super::*;

const BOTH: [RegionalFormat; 2] = [RegionalFormat::It, RegionalFormat::En];

#[test]
fn grouped_decimals_become_canonical_text() {
    for (format, text, expected) in [
        (RegionalFormat::It, "1.234,5", "1234.5"),
        (RegionalFormat::En, "1,234.5", "1234.5"),
        (RegionalFormat::It, "1234,50", "1234.5"),
        (RegionalFormat::It, "0,0855", "0.0855"),
        (RegionalFormat::En, "-1,000,000.00", "-1000000"),
        (RegionalFormat::It, "-0,0", "0"),
    ] {
        assert_eq!(
            parse_decimal(format, text).as_deref(),
            Ok(expected),
            "{text}"
        );
    }
}

#[test]
fn other_decimal_shapes_are_malformed() {
    for text in [
        "1.5", "1,234.5", "12.34,5", "1234.567", "0.123", "007", "1.234.56", ".5", ",5", "5,", "",
        "-", " 1", "1e3", "+1", "\u{0661}",
    ] {
        assert_eq!(
            parse_decimal(RegionalFormat::It, text),
            Err(ValueError::Malformed),
            "{text:?}"
        );
    }
    assert_eq!(
        parse_decimal(RegionalFormat::En, "1.234,5"),
        Err(ValueError::Malformed)
    );
    assert_eq!(
        parse_decimal(RegionalFormat::It, &"9".repeat(60)),
        Err(ValueError::Malformed)
    );
}

#[test]
fn decimals_are_grouped_and_keep_their_fraction() {
    for (format, canonical, expected) in [
        (RegionalFormat::It, "1234.56", "1.234,56"),
        (RegionalFormat::En, "1234567.50", "1,234,567.50"),
        (RegionalFormat::It, "-100", "-100"),
        (RegionalFormat::En, "0.0855", "0.0855"),
    ] {
        assert_eq!(format_decimal(format, canonical).as_deref(), Ok(expected));
    }
    assert_eq!(
        format_decimal(RegionalFormat::It, "1,5"),
        Err(ValueError::Malformed)
    );
}

#[test]
fn dates_and_times_use_day_month_year() {
    for format in BOTH {
        let date = parse_date(format, "28/02/2026").expect("date");
        assert_eq!(date.to_string(), "2026-02-28");
        assert_eq!(format_date(format, date), "28/02/2026");
        let at = parse_date_time(format, "01/12/2026 23:59").expect("date-time");
        assert_eq!(at.to_string(), "2026-12-01T23:59");
        assert_eq!(format_date_time(format, at), "01/12/2026 23:59");
        for text in [
            "31/02/2026",
            "1/2/2026",
            "01/02/26",
            "2026-02-01",
            "01/02/2026 ",
            "",
        ] {
            assert_eq!(
                parse_date(format, text),
                Err(ValueError::Malformed),
                "{text:?}"
            );
        }
        for text in [
            "01/02/2026 24:00",
            "01/02/2026 12:60",
            "01/02/2026",
            "01/02/2026T12:00",
            "01/02/2026 9:00",
            "31/02/2026 12:00",
        ] {
            assert_eq!(
                parse_date_time(format, text),
                Err(ValueError::Malformed),
                "{text:?}"
            );
        }
    }
}

#[test]
fn civil_date_time_has_one_canonical_form() {
    let text = "2026-12-12T09:05";
    let at = CivilDateTime::parse(text).expect("date-time");
    assert_eq!(at.to_string(), text);
    assert_eq!((at.date().day(), at.hour(), at.minute()), (12, 9, 5));
    assert!(at < CivilDateTime::parse("2026-12-12T10:00").expect("later"));
    let json = serde_json::to_string(&at).expect("serializes");
    assert_eq!(json, format!("\"{text}\""));
    assert_eq!(serde_json::from_str::<CivilDateTime>(&json).ok(), Some(at));
    for bad in [
        "2026-12-12T24:00",
        "2026-12-12 09:05",
        "2026-12-12T09:05:00",
        "2026-02-30T09:05",
        "2026-12-12T9:05",
    ] {
        assert_eq!(
            CivilDateTime::parse(bad),
            Err(DomainError::InvalidValue),
            "{bad}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn parse_after_format_is_identity(
        format in prop::sample::select(BOTH.to_vec()),
        canonical in "(0|-?[1-9][0-9]{0,18}(\\.[0-9]{0,8}[1-9])?|-?0\\.[0-9]{0,8}[1-9])",
        date in (0..=9999_i32, 1..=12_u8, 1..=28_u8),
        time in (0..=23_u8, 0..=59_u8),
    ) {
        let text = format_decimal(format, &canonical).expect("formats");
        prop_assert_eq!(parse_decimal(format, &text), Ok(canonical));
        let date = CivilDate::new(date.0, date.1, date.2).expect("date");
        prop_assert_eq!(parse_date(format, &format_date(format, date)), Ok(date));
        let at = CivilDateTime::new(date, time.0, time.1).expect("date-time");
        prop_assert_eq!(parse_date_time(format, &format_date_time(format, at)), Ok(at));
    }

    #[test]
    fn arbitrary_input_never_panics(format in prop::sample::select(BOTH.to_vec()), text in ".{0,40}") {
        let _ = parse_decimal(format, &text);
        let _ = format_decimal(format, &text);
        let _ = parse_date(format, &text);
        let _ = parse_date_time(format, &text);
        let _ = CivilDateTime::parse(&text);
    }
}
