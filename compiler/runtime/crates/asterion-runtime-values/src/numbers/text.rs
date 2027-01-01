//! The text of whole numbers (TYP-50), the same as the JavaScript target writes it.

use std::str;

use asterion_abi::NumberType;

use super::words;

/// The digits of a whole number, with its sign, written on the stack, so that making its text
/// needs no other memory than the text.
pub struct Digits {
    /// The digits at the end, after `start`: a sign and up to 20 digits in base 10, or up to 64 in base 2.
    bytes: [u8; MOST],
    start: usize,
}

const MOST: usize = 64;

impl Digits {
    fn new() -> Self {
        Self {
            bytes: [0; MOST],
            start: MOST,
        }
    }

    /// The digits as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        let written = self.bytes.get(self.start..).unwrap_or_default();
        str::from_utf8(written).unwrap_or_default()
    }

    /// Writes bytes before the others.
    fn put<const COUNT: usize>(&mut self, bytes: [u8; COUNT]) {
        self.start = self.start.saturating_sub(COUNT);
        if let Some((place, _)) = self
            .bytes
            .get_mut(self.start..)
            .and_then(<[u8]>::split_first_chunk_mut)
        {
            *place = bytes;
        }
    }
}

/// The digits of a number in a base from 2 to 36, with small letters after `9`.
#[must_use]
pub fn digits_in_base(number: u64, base: u64) -> Digits {
    let mut digits = Digits::new();
    let mut left = number;
    let base = base.clamp(2, 36);
    // A division takes much longer than a shift.
    let shift = base.is_power_of_two().then(|| base.trailing_zeros());
    loop {
        let (more, value) = match shift {
            Some(shift) => (left >> shift, left & (base - 1)),
            None => (left / base, left % base),
        };
        let value = u8::try_from(value).unwrap_or_default();
        digits.put([if value < 10 {
            b'0' + value
        } else {
            b'a' + value - 10
        }]);
        left = more;
        if left == 0 {
            return digits;
        }
    }
}

/// The two digits of a number below 100.
fn two_digits(number: u64) -> [u8; 2] {
    let digit = |number: u64| b'0' + u8::try_from(number % 10).unwrap_or_default();
    [digit(number / 10), digit(number)]
}

/// The digits of a whole number of the type with this code.
#[must_use]
pub fn integer_text(value: u64, number: u64) -> Digits {
    let signed = match NumberType::from_code(number) {
        Some(
            NumberType::U8
            | NumberType::U16
            | NumberType::U32
            | NumberType::U64
            | NumberType::Usize,
        ) => false,
        Some(
            NumberType::I8
            | NumberType::I16
            | NumberType::I32
            | NumberType::I64
            | NumberType::F32
            | NumberType::F64,
        )
        | None => true,
    };
    let negative = signed && value.cast_signed() < 0;
    let mut left = if negative {
        value.cast_signed().unsigned_abs()
    } else {
        value
    };
    let mut digits = Digits::new();
    // Two digits at a time, because a division takes most of the time.
    while left >= 100 {
        digits.put(two_digits(left % 100));
        left /= 100;
    }
    let [ten, one] = two_digits(left);
    if left >= 10 {
        digits.put([ten, one]);
    } else {
        digits.put([one]);
    }
    if negative {
        digits.put([b'-']);
    }
    digits
}

/// The remainder of two floating-point numbers, given by their bits, as bits (TYP-47).
#[must_use]
pub fn float_remainder(left: u64, right: u64, number: u64) -> u64 {
    if words::is_single(number) {
        return words::single_word(words::single(left) % words::single(right));
    }
    (f64::from_bits(left) % f64::from_bits(right)).to_bits()
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::{digits_in_base, integer_text};

    // [TYP-62]
    #[test]
    fn a_number_has_digits_in_every_base() {
        for (number, base, digits) in [
            (0, 2, "0"),
            (255, 16, "ff"),
            (255, 2, "11111111"),
            (35, 36, "z"),
            (36, 36, "10"),
            (u64::MAX, 10, "18446744073709551615"),
            (u64::MAX, 8, "1777777777777777777777"),
        ] {
            assert_eq!(digits_in_base(number, base).as_str(), digits);
        }
        let ones = digits_in_base(u64::MAX, 2);
        assert_eq!(ones.as_str(), "1".repeat(64));
        for number in [1, 7, 99, 12_345_678_901, u64::MAX - 1] {
            for base in 2..=36u32 {
                let digits = digits_in_base(number, u64::from(base));
                assert_eq!(u64::from_str_radix(digits.as_str(), base), Ok(number));
            }
        }
    }

    // [TYP-50]
    #[test]
    fn whole_numbers_are_their_digits_with_a_sign_if_negative() {
        let signed = |value: i64| integer_text(value.cast_unsigned(), NumberType::I64.code());
        let unsigned = |value: u64| integer_text(value, NumberType::U64.code());
        for value in [0, 7, -7, 42, -10, 1_000_000, i64::MAX, i64::MIN] {
            assert_eq!(signed(value).as_str(), value.to_string());
        }
        for value in [0, 9, 10, 99, 100, u64::MAX] {
            assert_eq!(unsigned(value).as_str(), value.to_string());
        }
        let small = integer_text(u64::MAX, NumberType::I32.code());
        assert_eq!(small.as_str(), "-1");
    }
}
