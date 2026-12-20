//! Converting numbers between types, and characters from their numbers (TYP-46, TYP-57).

use asterion_abi::{COUNT, FIELDS, Kind, MASK, NumberType, SHAPE, Shape};

use asterion_runtime_objects::{memory, objects};

use super::words;

/// Whether a whole number is below zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    /// Below zero.
    Negative,
    /// Zero or above.
    Positive,
}

/// The values of a type of whole numbers.
pub(super) struct Limits {
    /// Whether it is signed.
    signed: bool,
    /// How large the magnitude of its smallest value is.
    min_magnitude: u64,
    /// Its largest value.
    max: u64,
}

impl Limits {
    /// The limits of a signed type.
    const fn signed(min_magnitude: u64, max: u64) -> Self {
        Limits {
            signed: true,
            min_magnitude,
            max,
        }
    }

    /// The limits of an unsigned type.
    const fn unsigned(max: u64) -> Self {
        Limits {
            signed: false,
            min_magnitude: 0,
            max,
        }
    }

    /// Whether a value with this sign and magnitude fits.
    pub(super) fn contains(&self, sign: Sign, magnitude: u64) -> bool {
        if sign == Sign::Negative && magnitude != 0 {
            self.signed && magnitude <= self.min_magnitude
        } else {
            magnitude <= self.max
        }
    }
}

/// The limits of a type of whole numbers, or `None` for a floating-point type.
pub(super) fn limits(number: NumberType) -> Option<Limits> {
    match number {
        NumberType::I8 => Some(Limits::signed(1 << 7, 127)),
        NumberType::I16 => Some(Limits::signed(1 << 15, 32_767)),
        NumberType::I32 => Some(Limits::signed(1 << 31, 2_147_483_647)),
        NumberType::I64 => Some(Limits::signed(1 << 63, 9_223_372_036_854_775_807)),
        NumberType::U8 => Some(Limits::unsigned(255)),
        NumberType::U16 => Some(Limits::unsigned(65_535)),
        NumberType::U32 => Some(Limits::unsigned(4_294_967_295)),
        NumberType::U64 => Some(Limits::unsigned(u64::MAX)),
        NumberType::Usize => Some(Limits::unsigned(9_007_199_254_740_991)),
        NumberType::F32 | NumberType::F64 => None,
    }
}

/// A whole number of a type, as a word.
pub(super) fn encode_integer(limits: &Limits, sign: Sign, magnitude: u64) -> u64 {
    if limits.signed && sign == Sign::Negative && magnitude != 0 {
        0u64.wrapping_sub(magnitude)
    } else {
        magnitude
    }
}

fn some(value: u64) -> u64 {
    let object = objects::allocate(32);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Fields,
        tag: 0,
        fields: 1,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, FIELDS, value);
    object
}

/// The `None` of the prelude (TYP-46).
fn none() -> u64 {
    let object = objects::allocate(24);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Fields,
        tag: 1,
        fields: 0,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    object
}

/// Converts a number to another type, giving `Some` if it fits or `None` (TYP-46).
#[must_use]
pub fn try_convert(value: u64, from: u64, to: u64) -> u64 {
    let (Some(from), Some(to)) = (NumberType::from_code(from), NumberType::from_code(to)) else {
        return none();
    };
    if let (Some(from), Some(to)) = (limits(from), limits(to)) {
        let sign = if from.signed && value.cast_signed() < 0 {
            Sign::Negative
        } else {
            Sign::Positive
        };
        let magnitude = if sign == Sign::Negative {
            0u64.wrapping_sub(value)
        } else {
            value
        };
        if to.contains(sign, magnitude) {
            return some(encode_integer(&to, sign, magnitude));
        }
        return none();
    }
    if from == NumberType::F32 || from == NumberType::F64 {
        return convert_float_to_integer(value, from, to);
    }
    none()
}

/// Converts a floating-point number to a whole number, dropping its fraction.
fn convert_float_to_integer(value: u64, from: NumberType, to: NumberType) -> u64 {
    let Some(limits) = limits(to) else {
        return none();
    };
    let Some((lower, upper)) = float_limits(to) else {
        return none();
    };
    let number = if from == NumberType::F32 {
        f64::from(words::single(value))
    } else {
        f64::from_bits(value)
    };
    let truncated = number.trunc();
    if !truncated.is_finite() || truncated < lower || truncated >= upper {
        return none();
    }
    let converted = if limits.signed {
        truncated_signed(truncated).cast_unsigned()
    } else {
        truncated_unsigned(truncated)
    };
    some(converted)
}

/// The bounds of a whole-number type as floating-point numbers: the lowest value, and one past
/// the largest.
fn float_limits(number: NumberType) -> Option<(f64, f64)> {
    match number {
        NumberType::I8 => Some((-128.0, 128.0)),
        NumberType::I16 => Some((-32_768.0, 32_768.0)),
        NumberType::I32 => Some((-2_147_483_648.0, 2_147_483_648.0)),
        NumberType::I64 => Some((-9_223_372_036_854_775_808.0, 9_223_372_036_854_775_808.0)),
        NumberType::U8 => Some((0.0, 256.0)),
        NumberType::U16 => Some((0.0, 65_536.0)),
        NumberType::U32 => Some((0.0, 4_294_967_296.0)),
        NumberType::U64 => Some((0.0, 18_446_744_073_709_551_616.0)),
        NumberType::Usize => Some((0.0, 9_007_199_254_740_992.0)),
        NumberType::F32 | NumberType::F64 => None,
    }
}

/// A finite floating-point number that fits a signed whole number, as that number.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the caller checked that the truncated number fits `i64`"
)]
fn truncated_signed(value: f64) -> i64 {
    value as i64
}

/// A finite floating-point number that fits an unsigned whole number, as that number.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the caller checked that the truncated number fits `u64`"
)]
fn truncated_unsigned(value: f64) -> u64 {
    value as u64
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::try_convert;
    use asterion_runtime_objects::objects;

    // [TYP-46]
    #[test]
    fn conversions_give_the_value_or_none() {
        let negative_one = (-1_i64).cast_unsigned();
        let none = try_convert(negative_one, NumberType::I32.code(), NumberType::U32.code());
        assert_eq!(objects::field_count(none), 0);
        objects::release(none);
        let negative = (-128_i64).cast_unsigned();
        let some = try_convert(negative, NumberType::I32.code(), NumberType::I8.code());
        assert_eq!(objects::field_count(some), 1);
        assert_eq!(objects::field(some, 0).cast_signed(), -128);
        objects::release(some);
        let none = try_convert(
            9_223_372_036_854_775_808.0_f64.to_bits(),
            NumberType::F64.code(),
            NumberType::I64.code(),
        );
        assert_eq!(objects::field_count(none), 0);
        objects::release(none);
        let some = try_convert(
            (-0.5_f64).to_bits(),
            NumberType::F64.code(),
            NumberType::U8.code(),
        );
        assert_eq!(objects::field_count(some), 1);
        assert_eq!(objects::field(some, 0), 0);
        objects::release(some);
    }
}
