use super::*;

#[test]
fn canonical_strings_round_trip_unchanged() {
    for text in [
        "0",
        "1",
        "-1",
        "0.92",
        "-0.000001",
        "100",
        "1234567890.123456789012345678",
    ] {
        let value = ExactDecimal::parse(text).expect("canonical");
        assert_eq!(value.to_canonical_string(), text);
    }
}

#[test]
fn non_canonical_text_is_rejected() {
    for text in [
        "", "-", "+1", "1e3", "1E3", " 1", "1 ", "1,5", "1_000", "NaN", "inf", "-0", "-0.0", "01",
        "1.", ".5", "1.50", "0.0", "1.2.3", "--1", "\u{661}",
    ] {
        assert_eq!(
            ExactDecimal::parse(text),
            Err(DomainError::InvalidDecimal),
            "{text:?}"
        );
        assert!(Rate::parse(text).is_err(), "{text:?}");
        assert!(Quantity::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn too_many_digits_are_rejected_not_rounded() {
    let twenty_eight = "9".repeat(28);
    assert!(ExactDecimal::parse(&twenty_eight).is_ok());
    let smallest = format!("0.{}1", "0".repeat(27));
    assert_eq!(
        ExactDecimal::parse(&smallest).map(|value| value.to_canonical_string()),
        Ok(smallest.clone())
    );
    for text in [
        "9".repeat(29),
        format!("1.{}1", "0".repeat(27)),
        format!("0.{}1", "0".repeat(28)),
        "79228162514264337593543950336".to_owned(),
        "9".repeat(100),
    ] {
        assert_eq!(
            ExactDecimal::parse(&text),
            Err(DomainError::InvalidDecimal),
            "{text}"
        );
    }
}

#[test]
fn rate_is_positive_with_at_most_twelve_fraction_digits() {
    for text in ["0", "-1", "-0.5"] {
        assert_eq!(
            Rate::parse(text),
            Err(DomainError::NonPositiveRate),
            "{text}"
        );
    }
    let twelve = "0.000000000001";
    assert_eq!(
        Rate::parse(twelve).map(|r| r.to_canonical_string()),
        Ok(twelve.to_owned())
    );
    assert_eq!(
        Rate::parse("0.0000000000001"),
        Err(DomainError::ExcessScale)
    );
}

#[test]
fn quantity_takes_any_sign_with_at_most_six_fraction_digits() {
    for text in ["0", "-2", "-0.000001", "3.123456"] {
        assert_eq!(
            Quantity::parse(text).map(|q| q.to_canonical_string()),
            Ok(text.to_owned())
        );
    }
    assert_eq!(Quantity::parse("0.0000001"), Err(DomainError::ExcessScale));
}

#[test]
fn serde_uses_strings_and_rejects_numbers() {
    let rate = Rate::parse("0.92").expect("rate");
    let quantity = Quantity::parse("-1.5").expect("quantity");
    let decimal = ExactDecimal::parse("10").expect("decimal");
    assert_eq!(serde_json::to_string(&rate).expect("json"), r#""0.92""#);
    assert_eq!(serde_json::to_string(&quantity).expect("json"), r#""-1.5""#);
    assert_eq!(serde_json::to_string(&decimal).expect("json"), r#""10""#);
    assert_eq!(
        serde_json::from_str::<Rate>(r#""0.92""#).expect("rate"),
        rate
    );
    assert_eq!(
        serde_json::from_str::<Quantity>(r#""-1.5""#).expect("quantity"),
        quantity
    );
    assert_eq!(
        serde_json::from_str::<ExactDecimal>(r#""10""#).expect("decimal"),
        decimal
    );
    for json in ["0.92", "1", r#""0""#] {
        assert!(serde_json::from_str::<Rate>(json).is_err(), "{json}");
    }
    assert!(serde_json::from_str::<Quantity>("1").is_err());
    assert!(serde_json::from_str::<ExactDecimal>("1").is_err());
}
