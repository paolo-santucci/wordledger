use std::cell::Cell;

use proptest::prelude::*;
use proptest::test_runner::{TestCaseResult, TestRunner};

use super::*;

const CASES: u32 = 10_000;

/// Runs a property and asserts that the required number of cases really ran.
fn check<S: Strategy>(strategy: S, property: impl Fn(S::Value) -> TestCaseResult) {
    let executed = Cell::new(0_u32);
    let mut runner = TestRunner::new(ProptestConfig {
        cases: CASES,
        failure_persistence: None,
        ..ProptestConfig::default()
    });
    let outcome = runner.run(&strategy, |value| {
        executed.set(executed.get() + 1);
        property(value)
    });
    if let Err(failure) = outcome {
        panic!("{failure}");
    }
    assert!(
        executed.get() >= 10_000,
        "only {} cases ran",
        executed.get()
    );
}

fn any_currency() -> impl Strategy<Value = Currency> {
    prop::sample::select(CurrencyTable::builtin().currencies().to_vec())
}

fn euro(minor: i64) -> Money {
    Money::from_minor(CurrencyTable::builtin().get("EUR").expect("EUR"), minor)
}

#[test]
fn parse_after_format_is_identity() {
    check((any_currency(), any::<i64>()), |(currency, minor)| {
        let amount = Money::from_minor(currency, minor);
        prop_assert_eq!(
            Money::parse(currency, &amount.to_canonical_string()),
            Ok(amount)
        );
        Ok(())
    });
}

#[test]
fn checked_addition_and_subtraction_agree_with_i128() {
    check((any::<i64>(), any::<i64>()), |(left, right)| {
        let expected = |wide: i128| {
            i64::try_from(wide)
                .map(euro)
                .map_err(|_| DomainError::Overflow)
        };
        let (l, r) = (i128::from(left), i128::from(right));
        prop_assert_eq!(euro(left).checked_add(euro(right)), expected(l + r));
        prop_assert_eq!(euro(left).checked_sub(euro(right)), expected(l - r));
        Ok(())
    });
}

#[test]
fn cumulative_shares_sum_exactly_to_the_total() {
    let steps = prop::collection::vec(any::<u64>(), 0..8);
    check(
        (any::<i64>(), 1..=i64::MAX, any::<bool>(), steps),
        |(total, magnitude, negative, steps)| {
            let whole = if negative { -magnitude } else { magnitude };
            let mut parts: Vec<i64> = steps
                .iter()
                .map(|step| (step % (whole.unsigned_abs() + 1)) as i64 * whole.signum())
                .collect();
            parts.sort_by_key(|part| part.unsigned_abs());
            parts.push(whole);
            let mut assigned = euro(0);
            let mut issued = Vec::new();
            for &part in &parts {
                let share = cumulative_share(euro(total), part, whole, assigned);
                prop_assert!(share.is_ok(), "{:?}", share);
                let share = share.unwrap_or(euro(0));
                issued.push((part, assigned, share));
                assigned = euro(assigned.minor() + share.minor());
                prop_assert_eq!(
                    cumulative_share(euro(total), part, whole, euro(0)),
                    Ok(assigned)
                );
            }
            prop_assert_eq!(assigned, euro(total));
            for (part, before, share) in issued {
                prop_assert_eq!(
                    cumulative_share(euro(total), part, whole, before),
                    Ok(share)
                );
            }
            Ok(())
        },
    );
}

#[test]
fn conversion_error_is_at_most_half_a_minor_unit_and_symmetric() {
    let limit = 1_000_000_000_i64;
    check(
        (
            any_currency(),
            any_currency(),
            -limit..=limit,
            1..=limit,
            0_u32..=12,
        ),
        |(source, target, minor, mantissa, scale)| {
            let digits = format!("{mantissa:0>width$}", width = scale as usize + 1);
            let (whole, fraction) = digits.split_at(digits.len() - scale as usize);
            let text = format!("{whole}.{fraction}");
            let text = text.trim_end_matches('0').trim_end_matches('.');
            let rate = Rate::parse(text).expect("canonical rate");
            let amount = Money::from_minor(source, minor);
            let negated = Money::from_minor(source, -minor);
            // exact target minor units = numerator / denominator
            let shift = i64::from(target.scale()) - i64::from(source.scale()) - i64::from(scale);
            let numerator =
                i128::from(minor) * i128::from(mantissa) * 10_i128.pow(shift.max(0) as u32);
            let denominator = 10_i128.pow((-shift).max(0) as u32);
            match convert(amount, rate, target) {
                Ok(result) => {
                    let error = i128::from(result.minor()) * denominator - numerator;
                    prop_assert!(2 * error.abs() <= denominator);
                    prop_assert_eq!(
                        convert(negated, rate, target),
                        Ok(Money::from_minor(target, -result.minor()))
                    );
                }
                Err(error) => {
                    prop_assert_eq!(error, DomainError::Overflow);
                    prop_assert!((numerator / denominator).abs() >= i128::from(i64::MAX));
                    prop_assert_eq!(convert(negated, rate, target), Err(DomainError::Overflow));
                }
            }
            Ok(())
        },
    );
}

#[test]
fn no_input_panics_a_parser() {
    let numeric = prop::sample::select("0123456789-+.,eE _".chars().collect::<Vec<_>>());
    let text = prop_oneof![
        prop::collection::vec(numeric, 0..48),
        prop::collection::vec(any::<char>(), 0..48),
    ]
    .prop_map(|chars| chars.into_iter().collect::<String>());
    check((any_currency(), text), |(currency, text)| {
        if let Ok(amount) = Money::parse(currency, &text) {
            let canonical = amount.to_canonical_string();
            prop_assert_eq!(Money::parse(currency, &canonical), Ok(amount));
        }
        if let Ok(value) = ExactDecimal::parse(&text) {
            prop_assert_eq!(value.to_canonical_string(), text.clone());
        }
        let _ = (
            Rate::parse(&text),
            Quantity::parse(&text),
            CurrencyTable::builtin().get(&text),
        );
        Ok(())
    });
}
