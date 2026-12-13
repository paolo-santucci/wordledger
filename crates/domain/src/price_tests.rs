use proptest::prelude::*;

use super::*;

fn currency(code: &str) -> Currency {
    CurrencyTable::builtin().get(code).expect("built-in")
}

fn price(code: &str, text: &str) -> UnitPrice {
    UnitPrice::parse(currency(code), text).expect("valid price")
}

fn quantity(text: &str) -> Quantity {
    Quantity::parse(text).expect("valid quantity")
}

fn total(code: &str, unit_price: &str, count: &str) -> Result<String, ValueError> {
    price_item(price(code, unit_price), quantity(count)).map(Money::to_canonical_string)
}

#[test]
fn unit_price_round_trips_canonical_text() {
    for text in ["0", "0.0855", "0.000001", "123456.654321"] {
        let parsed = price("EUR", text);
        assert_eq!(parsed.to_canonical_string(), text);
        assert_eq!(parsed.currency(), currency("EUR"));
    }
}

#[test]
fn unit_price_rejects_and_never_rounds() {
    for (text, expected) in [
        ("0.0000001", ValueError::ExcessScale),
        ("-1", ValueError::OutOfRange),
        ("-0", ValueError::Malformed),
        ("1e3", ValueError::Malformed),
        ("0.10", ValueError::Malformed),
        ("", ValueError::Malformed),
    ] {
        assert_eq!(
            UnitPrice::parse(currency("EUR"), text),
            Err(expected),
            "{text:?}"
        );
    }
}

#[test]
fn price_item_rounds_once_on_the_total_with_ties_away_from_zero() {
    for (code, unit_price, count, expected) in [
        ("EUR", "0.0855", "1000", "85.50"),
        ("EUR", "0.085", "1000", "85.00"),
        ("EUR", "0.005", "1", "0.01"),
        ("EUR", "0.004999", "1", "0.00"),
        ("EUR", "0.085", "0", "0.00"),
        ("JPY", "0.5", "3", "2"),
        ("KWD", "0.0005", "1", "0.001"),
        ("EUR", "0.000001", "0.000001", "0.00"),
    ] {
        assert_eq!(
            total(code, unit_price, count).as_deref(),
            Ok(expected),
            "{count} x {unit_price} {code}"
        );
    }
}

#[test]
fn price_item_rejects_a_negative_quantity() {
    assert_eq!(total("EUR", "1", "-1"), Err(ValueError::OutOfRange));
}

#[test]
fn price_item_reports_overflow() {
    let huge = "9999999999999999999999999999";
    assert_eq!(total("EUR", huge, "1"), Err(ValueError::Overflow));
    assert_eq!(total("EUR", huge, huge), Err(ValueError::Overflow));
}

#[test]
fn flat_total_must_fit_the_currency_scale() {
    let exact = price_flat(price("EUR", "10.5")).map(Money::to_canonical_string);
    assert_eq!(exact.as_deref(), Ok("10.50"));
    assert_eq!(
        price_flat(price("EUR", "10.005")),
        Err(ValueError::ExcessScale)
    );
    assert_eq!(
        price_flat(price("JPY", "0.5")),
        Err(ValueError::ExcessScale)
    );
    assert_eq!(
        price_flat(price("EUR", "9999999999999999999999999999")),
        Err(ValueError::Overflow)
    );
}

fn canonical(mantissa: u64, scale: u32) -> String {
    let unit = 10_u64.pow(scale);
    let text = if scale == 0 {
        mantissa.to_string()
    } else {
        format!(
            "{}.{:0width$}",
            mantissa / unit,
            mantissa % unit,
            width = scale as usize
        )
    };
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn total_is_one_rounding_of_the_exact_product_and_monotonic(
        currency in prop::sample::select(CurrencyTable::builtin().currencies().to_vec()),
        rate in (0..=10_000_000_000_u64, 0..=6_u32),
        counts in (0..=10_000_000_000_u64, 0..=10_000_000_000_u64, 0..=6_u32),
    ) {
        let (first, second, scale) = counts;
        let unit_price = UnitPrice::parse(currency, &canonical(rate.0, rate.1)).expect("price");
        let run = |count: u64| {
            price_item(unit_price, quantity(&canonical(count, scale))).map(Money::minor)
        };
        let product = u128::from(rate.0) * u128::from(first);
        let shift = i64::from(rate.1) + i64::from(scale) - i64::from(currency.scale());
        let rounded = if shift > 0 {
            let divisor = 10_u128.pow(shift as u32);
            (product + divisor / 2) / divisor
        } else {
            product * 10_u128.pow(shift.unsigned_abs() as u32)
        };
        prop_assert_eq!(run(first), i64::try_from(rounded).map_err(|_| ValueError::Overflow));
        if let (Ok(low), Ok(high)) = (run(first.min(second)), run(first.max(second))) {
            prop_assert!(low <= high);
        }
    }

    #[test]
    fn pricing_never_panics(unit_price in ".{0,40}", count in ".{0,40}") {
        if let (Ok(unit_price), Ok(count)) = (
            UnitPrice::parse(currency("EUR"), &unit_price),
            Quantity::parse(&count),
        ) {
            let _ = price_item(unit_price, count);
            let _ = price_flat(unit_price);
        }
    }

    #[test]
    fn pricing_never_panics_on_wide_decimals(
        unit_price in "[0-9]{1,28}(\\.[0-9]{1,6})?",
        count in "-?[0-9]{1,28}(\\.[0-9]{1,6})?",
    ) {
        if let (Ok(unit_price), Ok(count)) = (
            UnitPrice::parse(currency("EUR"), &unit_price),
            Quantity::parse(&count),
        ) {
            let _ = price_item(unit_price, count);
        }
    }
}
