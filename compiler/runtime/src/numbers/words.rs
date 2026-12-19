//! Words for `f32`, kept in the lower half of a word.

use asterion_abi::NumberType;

/// Whether a type code is `f32`.
pub(super) fn is_single(number: u64) -> bool {
    NumberType::from_code(number) == Some(NumberType::F32)
}

/// An `f32` from the bits in the lower half of a word.
pub(super) fn single(word: u64) -> f32 {
    f32::from_bits(u32::try_from(word & 0xffff_ffff).unwrap_or(0))
}

/// The bits of an `f32`, in the lower half of a word.
pub(super) fn single_word(value: f32) -> u64 {
    u64::from(value.to_bits())
}

/// The `f32` nearest to an `f64`, as `Math.fround` gives it.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "rounding to the nearest `f32` is what this function is for"
)]
pub(super) fn nearest_single(value: f64) -> f32 {
    value as f32
}
