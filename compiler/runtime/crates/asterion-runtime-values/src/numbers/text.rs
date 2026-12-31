//! The text of whole numbers (TYP-50), the same as the JavaScript target writes it.

use std::str;

use asterion_abi::NumberType;

use super::words;

/// The digits of a whole number, with its sign, written on the stack, so that making its text
/// needs no other memory than the text.
pub struct Digits {
    /// The digits at the end, after `start`: a sign and up to 20 digits.
    bytes: [u8; 21],
    start: usize,
}

impl Digits {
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
    let mut digits = Digits {
        bytes: [0; 21],
        start: 21,
    };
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

    use super::integer_text;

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
