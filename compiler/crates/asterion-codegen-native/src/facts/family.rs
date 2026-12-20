//! How a type of numbers is kept in a 64-bit word, and which overflow checks it needs.

use asterion_abi::NumberType;

/// How a type of numbers is kept in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    /// Whole numbers with a sign, sign-extended to 64 bits, from `min` to `max`.
    Signed(i64, i64),
    /// Whole numbers without a sign, from 0 to `max`.
    Unsigned(u64),
    /// `f32`, by its bits in the lower half.
    F32,
    /// `f64`, by its bits.
    F64,
}

pub(crate) fn family(number: NumberType) -> Family {
    match number {
        NumberType::I8 => Family::Signed(i8::MIN.into(), i8::MAX.into()),
        NumberType::I16 => Family::Signed(i16::MIN.into(), i16::MAX.into()),
        NumberType::I32 => Family::Signed(i32::MIN.into(), i32::MAX.into()),
        NumberType::I64 => Family::Signed(i64::MIN, i64::MAX),
        NumberType::U8 => Family::Unsigned(u8::MAX.into()),
        NumberType::U16 => Family::Unsigned(u16::MAX.into()),
        NumberType::U32 => Family::Unsigned(u32::MAX.into()),
        NumberType::U64 => Family::Unsigned(u64::MAX),
        NumberType::Usize => Family::Unsigned((1 << 53) - 1),
        NumberType::F32 => Family::F32,
        NumberType::F64 => Family::F64,
    }
}

/// Whether the numbers of the type use all 64 bits, so that only the flag of overflow tells that a
/// result does not fit.
pub(crate) fn fills_word(family: Family) -> bool {
    matches!(
        family,
        Family::Signed(i64::MIN, i64::MAX) | Family::Unsigned(u64::MAX)
    )
}

/// The largest product of two values of a type without a sign that can go past 64 bits: `usize`
/// alone, whose values reach 53 bits.
pub(crate) fn wide_unsigned_product(family: Family) -> Option<u64> {
    match family {
        Family::Unsigned(max) if max != u64::MAX && max > u64::from(u32::MAX) => Some(max),
        Family::Signed(..) | Family::Unsigned(_) | Family::F32 | Family::F64 => None,
    }
}
