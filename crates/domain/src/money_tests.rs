use super::*;

fn currency(code: &str) -> Currency {
    CurrencyTable::builtin()
        .get(code)
        .expect("built-in currency")
}
fn money(code: &str, text: &str) -> Money {
    Money::parse(currency(code), text).expect("valid amount")
}
fn rate(text: &str) -> Rate {
    Rate::parse(text).expect("valid rate")
}
fn quantity(text: &str) -> Quantity {
    Quantity::parse(text).expect("valid quantity")
}

#[test]
fn builtin_table_returns_listed_scales_sorted_and_unique() {
    let listed = [
        ("AUD", 2),
        ("BHD", 3),
        ("CAD", 2),
        ("CHF", 2),
        ("CZK", 2),
        ("DKK", 2),
        ("EUR", 2),
        ("GBP", 2),
        ("HUF", 2),
        ("JPY", 0),
        ("KWD", 3),
        ("NOK", 2),
        ("PLN", 2),
        ("SEK", 2),
        ("USD", 2),
    ];
    let actual: Vec<_> = CurrencyTable::builtin()
        .currencies()
        .iter()
        .map(|entry| (entry.code().as_str().to_owned(), entry.scale()))
        .collect();
    assert_eq!(actual, listed.map(|(code, scale)| (code.to_owned(), scale)));
    for (code, scale) in listed {
        assert_eq!(currency(code).scale(), scale);
    }
}

#[test]
fn unlisted_codes_are_unknown_currency() {
    for code in ["XXX", "eur", "", "EURO", " EUR"] {
        assert_eq!(
            CurrencyTable::builtin().get(code),
            Err(DomainError::UnknownCurrency),
            "{code:?}"
        );
    }
}

#[test]
fn money_round_trips_at_scales_zero_two_three_including_limits() {
    for code in ["JPY", "EUR", "KWD"] {
        for minor in [i64::MIN, -1_005, -5, 0, 7, 1_005, i64::MAX] {
            let amount = Money::from_minor(currency(code), minor);
            let text = amount.to_canonical_string();
            assert_eq!(
                Money::parse(currency(code), &text),
                Ok(amount),
                "{code} {text}"
            );
        }
    }
    assert_eq!(money("EUR", "-12.3").to_canonical_string(), "-12.30");
    assert_eq!(money("KWD", "-0.005").to_canonical_string(), "-0.005");
    assert_eq!(money("JPY", "12").to_canonical_string(), "12");
    assert_eq!(money("EUR", "-0.00").to_canonical_string(), "0.00");
}

#[test]
fn money_rejects_excess_scale_bad_text_and_overflow() {
    let parse = |code, text| Money::parse(currency(code), text);
    assert_eq!(parse("EUR", "12.345"), Err(DomainError::ExcessScale));
    assert_eq!(parse("JPY", "1.0"), Err(DomainError::ExcessScale));
    for text in [
        "1,00", "1e3", " 1", "1 ", "+1", "", "-", "1.", ".5", "01", "--1", "1.2.3", "NaN",
    ] {
        assert_eq!(
            parse("EUR", text),
            Err(DomainError::InvalidDecimal),
            "{text:?}"
        );
    }
    let huge = "9".repeat(60);
    for text in ["9223372036854775808", "-9223372036854775809", huge.as_str()] {
        assert_eq!(parse("JPY", text), Err(DomainError::Overflow), "{text}");
    }
    assert_eq!(
        parse("EUR", "92233720368547758.08"),
        Err(DomainError::Overflow)
    );
}

#[test]
fn addition_and_subtraction_check_currency_and_range() {
    let one = money("EUR", "1.00");
    assert_eq!(one.checked_add(one), Ok(money("EUR", "2.00")));
    assert_eq!(one.checked_sub(one), Ok(money("EUR", "0.00")));
    assert_eq!(
        one.checked_add(money("USD", "1.00")),
        Err(DomainError::CurrencyMismatch)
    );
    assert_eq!(
        one.checked_sub(money("USD", "1.00")),
        Err(DomainError::CurrencyMismatch)
    );
    let max = Money::from_minor(currency("EUR"), i64::MAX);
    let min = Money::from_minor(currency("EUR"), i64::MIN);
    assert_eq!(max.checked_add(one), Err(DomainError::Overflow));
    assert_eq!(min.checked_sub(one), Err(DomainError::Overflow));
}

#[test]
fn halves_round_away_from_zero() {
    let unit = money("EUR", "1.00");
    assert_eq!(extend(unit, quantity("1.005")), Ok(money("EUR", "1.01")));
    assert_eq!(extend(unit, quantity("-1.005")), Ok(money("EUR", "-1.01")));
    assert_eq!(extend(unit, quantity("1.004999")), Ok(money("EUR", "1.00")));
    assert_eq!(
        apply_rate(money("EUR", "-1.00"), rate("1.005")),
        Ok(money("EUR", "-1.01"))
    );
}

#[test]
fn results_round_to_the_target_scale() {
    let amount = money("EUR", "10.50");
    assert_eq!(
        convert(amount, rate("1"), currency("JPY")),
        Ok(money("JPY", "11"))
    );
    assert_eq!(
        convert(amount, rate("0.33335"), currency("KWD")),
        Ok(money("KWD", "3.500"))
    );
    assert_eq!(
        convert(money("JPY", "3"), rate("2"), currency("KWD")),
        Ok(money("KWD", "6.000"))
    );
    assert_eq!(
        apply_rate(money("EUR", "10.02"), rate("0.22")),
        Ok(money("EUR", "2.20"))
    );
}

#[test]
fn products_outside_i64_are_overflow() {
    let max = Money::from_minor(currency("EUR"), i64::MAX);
    let min = Money::from_minor(currency("EUR"), i64::MIN);
    let large = "9999999999999999999999999999";
    for amount in [max, min] {
        assert_eq!(apply_rate(amount, rate("2")), Err(DomainError::Overflow));
        assert_eq!(apply_rate(amount, rate(large)), Err(DomainError::Overflow));
        assert_eq!(extend(amount, quantity(large)), Err(DomainError::Overflow));
        assert_eq!(
            convert(amount, rate(large), currency("KWD")),
            Err(DomainError::Overflow)
        );
    }
}

#[test]
fn intermediate_products_may_exceed_i64_when_the_result_fits() {
    let max = Money::from_minor(currency("EUR"), i64::MAX);
    let one_and_a_bit = rate("1.000000000001");
    assert_eq!(apply_rate(max, rate("1")), Ok(max));
    assert_eq!(apply_rate(max, one_and_a_bit), Err(DomainError::Overflow));
    assert_eq!(
        apply_rate(max, rate("0.999999999999")),
        Ok(Money::from_minor(
            currency("EUR"),
            9_223_372_036_845_552_435
        ))
    );
}

#[test]
fn fx_fixture_converts_exactly() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/financial/fx.json"))
            .expect("fixture is JSON");
    let text = |section: &str, key: &str| {
        fixture[section][key]
            .as_str()
            .unwrap_or_else(|| panic!("missing fixture key {section}.{key}"))
            .to_owned()
    };
    let base = |section: &str| {
        convert(
            money(&text(section, "currency"), &text(section, "amount")),
            rate(&text(section, "base_rate")),
            currency("EUR"),
        )
        .expect("conversion")
    };
    let (invoice, payment) = (base("invoice"), base("payment"));
    assert_eq!(invoice, money("EUR", &text("expected", "invoice_base")));
    assert_eq!(invoice.to_canonical_string(), "920.00");
    assert_eq!(payment, money("EUR", &text("expected", "payment_base")));
    assert_eq!(payment.to_canonical_string(), "950.00");
    assert_eq!(
        payment.checked_sub(invoice),
        Ok(money("EUR", &text("expected", "realized_fx")))
    );
}

#[test]
fn thirds_sum_exactly_to_the_total() {
    for sign in [1, -1] {
        let total = Money::from_minor(currency("EUR"), 10_000 * sign);
        let mut assigned = Money::from_minor(currency("EUR"), 0);
        let mut shares = Vec::new();
        for part in 1..=3 {
            let share = cumulative_share(total, part, 3, assigned).expect("share");
            assigned = assigned.checked_add(share).expect("sum");
            shares.push(share.minor() * sign);
        }
        assert_eq!(shares, [3_333, 3_334, 3_333]);
        assert_eq!(assigned, total);
    }
}

#[test]
fn share_boundaries() {
    let total = money("EUR", "100.00");
    let none = money("EUR", "0.00");
    for (part, whole) in [
        (1, 0),
        (0, 0),
        (4, 3),
        (-4, -3),
        (-1, 3),
        (1, -3),
        (i64::MIN, i64::MAX),
    ] {
        assert_eq!(
            cumulative_share(total, part, whole, none),
            Err(DomainError::InvalidShare),
            "{part}/{whole}"
        );
    }
    assert_eq!(
        cumulative_share(total, 1, 3, money("USD", "0.00")),
        Err(DomainError::CurrencyMismatch)
    );
    for whole in [3, -3] {
        assert_eq!(cumulative_share(total, 0, whole, none), Ok(none));
        assert_eq!(
            cumulative_share(total, 0, whole, money("EUR", "33.33")),
            Ok(money("EUR", "-33.33"))
        );
    }
    assert_eq!(cumulative_share(total, -3, -3, none), Ok(total));
    let max = Money::from_minor(currency("EUR"), i64::MAX);
    assert_eq!(cumulative_share(max, i64::MAX, i64::MAX, none), Ok(max));
    let min = Money::from_minor(currency("EUR"), i64::MIN);
    assert_eq!(cumulative_share(min, i64::MIN, i64::MIN, none), Ok(min));
    assert_eq!(
        cumulative_share(max, 1, 1, Money::from_minor(currency("EUR"), -1)),
        Err(DomainError::Overflow)
    );
}

#[test]
fn money_serializes_as_strings_only() {
    let amount = money("EUR", "12.30");
    let json = r#"{"currency":"EUR","amount":"12.30"}"#;
    assert_eq!(serde_json::to_string(&amount).expect("serialize"), json);
    assert_eq!(
        serde_json::from_str::<Money>(json).expect("deserialize"),
        amount
    );
    for bad in [
        r#"{"currency":"EUR","amount":12}"#,
        r#"{"currency":"XXX","amount":"12"}"#,
        r#"{"currency":"EUR","amount":"12.345"}"#,
        r#"{"currency":"EUR","amount":"1","extra":"x"}"#,
    ] {
        assert!(serde_json::from_str::<Money>(bad).is_err(), "{bad}");
    }
}

#[test]
fn money_zero_negation_and_sum_are_checked() {
    let zero = Money::zero(currency("EUR"));
    assert_eq!(zero, money("EUR", "0.00"));
    assert_eq!(
        money("EUR", "1.50").checked_neg(),
        Ok(money("EUR", "-1.50"))
    );
    let min = Money::from_minor(currency("EUR"), i64::MIN);
    assert_eq!(min.checked_neg(), Err(DomainError::Overflow));
    let max = Money::from_minor(currency("EUR"), i64::MAX);
    let sum = |values: &[Money]| Money::checked_sum(currency("EUR"), values.iter().copied());
    assert_eq!(sum(&[]), Ok(zero));
    assert_eq!(
        sum(&[money("EUR", "1.00"), money("EUR", "-0.25")]),
        Ok(money("EUR", "0.75"))
    );
    assert_eq!(
        sum(&[max, money("EUR", "0.01")]),
        Err(DomainError::Overflow)
    );
    assert_eq!(
        sum(&[money("USD", "1.00")]),
        Err(DomainError::CurrencyMismatch)
    );
}
