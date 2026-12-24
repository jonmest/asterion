//! Counting the bits of whole numbers (TYP-48).

use asterion_abi::NumberType;

/// The bits of a whole number without those that its word has because of its sign, and how many bits
/// its type has.
fn bits_of(word: u64, number: u64) -> (u64, u32) {
    let width = match NumberType::from_code(number) {
        Some(NumberType::I8 | NumberType::U8) => 8,
        Some(NumberType::I16 | NumberType::U16) => 16,
        Some(NumberType::I32 | NumberType::U32) => 32,
        Some(NumberType::Usize) => 53,
        _ => 64,
    };
    (word & (u64::MAX >> (64 - width)), width)
}

/// How many bits are 1.
#[must_use]
pub fn count_ones(word: u64, number: u64) -> u64 {
    let (bits, _) = bits_of(word, number);
    u64::from(bits.count_ones())
}

/// How many bits are 0 before the first 1.
#[must_use]
pub fn leading_zeros(word: u64, number: u64) -> u64 {
    let (bits, width) = bits_of(word, number);
    u64::from(bits.leading_zeros() - (64 - width))
}

/// How many bits are 0 after the last 1.
#[must_use]
pub fn trailing_zeros(word: u64, number: u64) -> u64 {
    let (bits, width) = bits_of(word, number);
    u64::from(bits.trailing_zeros().min(width))
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::{count_ones, leading_zeros, trailing_zeros};

    // [TYP-48]
    #[test]
    fn bits_are_counted_in_the_width_of_the_type() {
        let minus_one = (-1_i64).cast_unsigned();
        let i8 = NumberType::I8.code();
        assert_eq!(count_ones(minus_one, i8), 8);
        assert_eq!(leading_zeros(minus_one, i8), 0);
        assert_eq!((leading_zeros(0, i8), trailing_zeros(0, i8)), (8, 8));
        let usize = NumberType::Usize.code();
        assert_eq!(
            (leading_zeros(1, usize), trailing_zeros(0, usize)),
            (52, 53)
        );
        let u64 = NumberType::U64.code();
        assert_eq!((leading_zeros(8, u64), trailing_zeros(8, u64)), (60, 3));
        assert_eq!(
            (count_ones(u64::MAX, u64), trailing_zeros(0, u64)),
            (64, 64)
        );
    }
}
