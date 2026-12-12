use super::*;

const HEX: &str = "000102030405060708090a0b0c0d0eff";

#[test]
fn record_id_round_trips_as_32_lowercase_hex_digits() {
    let bytes = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 255];
    let id = RecordId::from_bytes(bytes);
    assert_eq!(id.to_string(), HEX);
    assert_eq!(RecordId::parse(HEX), Ok(id));
    let json = serde_json::to_string(&id).expect("serializes");
    assert_eq!(json, format!("\"{HEX}\""));
    assert_eq!(serde_json::from_str::<RecordId>(&json).ok(), Some(id));
}

#[test]
fn record_id_rejects_every_other_form() {
    for text in [
        "",
        "000102030405060708090a0b0c0d0ef",
        "000102030405060708090a0b0c0d0eff0",
        "000102030405060708090A0B0C0D0EFF",
        "00010203-0405-0607-0809-0a0b0c0d0eff",
        "000102030405060708090a0b0c0d0efg",
        "+00102030405060708090a0b0c0d0eff",
        "é0102030405060708090a0b0c0d0eff",
    ] {
        assert_eq!(
            RecordId::parse(text),
            Err(DomainError::InvalidValue),
            "{text:?}"
        );
    }
}

#[test]
fn human_codes_pad_to_six_digits_and_grow_without_truncation() {
    for (number, text) in [
        (1, "JB-000001"),
        (999_999, "JB-999999"),
        (1_000_000, "JB-1000000"),
        (u64::MAX, "JB-18446744073709551615"),
    ] {
        let code = HumanCode::new("JB", number).expect("valid code");
        assert_eq!(code.as_str(), text);
        assert_eq!(code.to_string(), text);
    }
}

#[test]
fn human_codes_require_a_capital_prefix_and_a_positive_number() {
    for (prefix, number) in [("", 1), ("jb", 1), ("J-", 1), ("JB", 0)] {
        assert_eq!(
            HumanCode::new(prefix, number),
            Err(DomainError::InvalidValue),
            "{prefix:?} {number}"
        );
    }
}
