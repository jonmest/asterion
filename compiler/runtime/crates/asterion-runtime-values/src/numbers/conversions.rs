//! The ends of the types for whole numbers (TYP-45).

use asterion_abi::NumberType;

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
