//! FX, rate and residual primitives. There is one rounding mode, half-up with
//! ties away from zero, applied once to an exact `i128` ratio.

use crate::decimal::ExactDecimal;
use crate::{Currency, DomainError, Money, Quantity, Rate};

/// Unit price times quantity, in the price currency.
pub fn extend(unit_price: Money, quantity: Quantity) -> Result<Money, DomainError> {
    multiply(unit_price, quantity.value(), unit_price.currency())
}

/// Base amount times a rate such as a tax rate, in the base currency.
pub fn apply_rate(base: Money, rate: Rate) -> Result<Money, DomainError> {
    multiply(base, rate.value(), base.currency())
}

/// Converts with `rate` given as target units per one source unit.
pub fn convert(amount: Money, rate: Rate, target: Currency) -> Result<Money, DomainError> {
    multiply(amount, rate.value(), target)
}

/// The share of `total` still to assign so that the shares issued so far equal
/// `total x part_cumulative / whole`, rounded. Earlier shares never change.
pub fn cumulative_share(
    total: Money,
    part_cumulative: i64,
    whole: i64,
    assigned_so_far: Money,
) -> Result<Money, DomainError> {
    total.require_same_currency(assigned_so_far)?;
    let same_sign = part_cumulative == 0 || part_cumulative.signum() == whole.signum();
    if whole == 0 || !same_sign || part_cumulative.unsigned_abs() > whole.unsigned_abs() {
        return Err(DomainError::InvalidShare);
    }
    let cumulative = divide_rounded(
        i128::from(total.minor()) * i128::from(part_cumulative),
        i128::from(whole),
    );
    Money::from_wide(
        total.currency(),
        cumulative - i128::from(assigned_so_far.minor()),
    )
}

/// `amount x factor` expressed in minor units of `target`.
///
/// An `i128` overflow here always means the result cannot fit `i64`: the
/// divisor is at most 10^16 (factor scale 12 plus currency scale 4).
fn multiply(amount: Money, factor: ExactDecimal, target: Currency) -> Result<Money, DomainError> {
    let product = i128::from(amount.minor())
        .checked_mul(factor.mantissa())
        .ok_or(DomainError::Overflow)?;
    let source_scale = u32::from(amount.currency().scale()) + factor.scale();
    rescale(product, source_scale, target)
}

/// `value x 10^-source_scale` in minor units of `target`, rounded once.
/// `source_scale` may exceed the target scale by at most 38 digits.
pub(crate) fn rescale(
    value: i128,
    source_scale: u32,
    target: Currency,
) -> Result<Money, DomainError> {
    let target_scale = u32::from(target.scale());
    let minor = if target_scale >= source_scale {
        value
            .checked_mul(10_i128.pow(target_scale - source_scale))
            .ok_or(DomainError::Overflow)?
    } else {
        divide_rounded(value, 10_i128.pow(source_scale - target_scale))
    };
    Money::from_wide(target, minor)
}

/// Half-up with ties away from zero. `divisor` must not be zero, and the pair
/// `i128::MIN / -1` is out of reach for the callers above.
fn divide_rounded(dividend: i128, divisor: i128) -> i128 {
    let quotient = dividend / divisor;
    let remainder = (dividend % divisor).unsigned_abs();
    if remainder >= divisor.unsigned_abs() - remainder {
        quotient + dividend.signum() * divisor.signum()
    } else {
        quotient
    }
}
