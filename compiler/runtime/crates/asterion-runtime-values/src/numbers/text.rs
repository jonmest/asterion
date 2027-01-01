//! The text of whole numbers (TYP-50), the same as the JavaScript target writes it.

use std::str;

use asterion_abi::NumberType;

use super::words;
use crate::text;

/// The digits of a whole number, with its sign, written on the stack, so that making its text
/// needs no other memory than the text.
pub struct Digits {
    /// The digits at the end, after `start`: a sign and up to 20 digits in base 10, or up to 64 in base 2.
    bytes: [u8; MOST],
    start: usize,
}

const MOST: usize = 66;

impl Digits {
    fn new() -> Self {
        Self {
            bytes: [0; MOST],
            start: MOST,
        }
    }

    /// The digits as bytes, which are ASCII.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.get(self.start..).unwrap_or_default()
    }

    /// The digits as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        str::from_utf8(self.as_bytes()).unwrap_or_default()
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
    let base = base.clamp(2, 36);
    if base == 10 {
        return decimal_digits(number);
    }
    let mut left = number;
    // A division takes much longer than a shift.
    let shift = base.is_power_of_two().then(|| base.trailing_zeros());
    loop {
        let (more, value) = match shift {
            Some(shift) => (left >> shift, left & (base - 1)),
            None => {
                let more = left / base;
                (more, left - more * base)
            }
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

/// The digits of a number in a base from 2 to 36, with a `-` before them if `negative`.
#[must_use]
pub fn digits_in_base_signed(number: u64, base: u64, negative: bool) -> Digits {
    let mut digits = digits_in_base(number, base);
    if negative {
        digits.put([b'-']);
    }
    digits
}

/// The two digits of a number below 100.
fn two_digits(number: u64) -> [u8; 2] {
    let ten = number / 10;
    let one = number - ten * 10;
    [
        b'0' + u8::try_from(ten).unwrap_or_default(),
        b'0' + u8::try_from(one).unwrap_or_default(),
    ]
}

/// The decimal digits of a whole number without its sign.
pub(super) fn decimal_digits(mut left: u64) -> Digits {
    let mut digits = Digits::new();
    // Two digits at a time, because a division takes most of the time.
    while left >= 100 {
        let next = left / 100;
        let pair = left - next * 100;
        digits.put(two_digits(pair));
        left = next;
    }
    let [ten, one] = two_digits(left);
    if left >= 10 {
        digits.put([ten, one]);
    } else {
        digits.put([one]);
    }
    digits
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
    let left = if negative {
        value.cast_signed().unsigned_abs()
    } else {
        value
    };
    let mut digits = decimal_digits(left);
    if negative {
        digits.put([b'-']);
    }
    digits
}

/// The digits of a whole number with a point before the last `places` of them (TYP-50).
///
/// The usual call has at most 18 places, so the bytes fit the stack buffer; a longer point
/// falls back to a text of its own.
#[must_use]
pub fn point_text(digits: i64, places: u64) -> u64 {
    let negative = digits < 0;
    let magnitude = digits.unsigned_abs();
    let count = if magnitude == 0 {
        1
    } else {
        usize::try_from(magnitude.ilog10())
            .unwrap_or(0)
            .saturating_add(1)
    };
    if let Ok(places) = usize::try_from(places)
        && places <= 36
        && let Some(digits) = point_bytes(magnitude, count, places, negative)
    {
        return text::from_ascii(digits.as_bytes());
    }
    point_text_slow(magnitude, places, negative)
}

/// The bytes of `magnitude` with a point before its last `places` digits.
fn point_bytes(magnitude: u64, count: usize, places: usize, negative: bool) -> Option<Digits> {
    let point = places > 0;
    let total = if point {
        count.max(places.saturating_add(1))
    } else {
        count
    };
    let sign = usize::from(negative);
    let length = sign.checked_add(total)?.checked_add(usize::from(point))?;
    if length > MOST {
        return None;
    }
    let mut bytes = [0u8; MOST];
    let start = MOST - length;
    let point_index = sign + total - places;
    let mut position = length;
    let mut left = magnitude;
    for _ in 0..total {
        position -= 1;
        if point && position == point_index {
            position -= 1;
        }
        let digit = u8::try_from(left % 10).unwrap_or(0);
        left /= 10;
        *bytes.get_mut(start + position)? = b'0' + digit;
    }
    if point {
        *bytes.get_mut(start + point_index)? = b'.';
    }
    if negative {
        *bytes.get_mut(start)? = b'-';
    }
    Some(Digits { bytes, start })
}

/// A number with more places than the stack buffer keeps, which the library does not ask for.
fn point_text_slow(magnitude: u64, places: u64, negative: bool) -> u64 {
    let mut written = String::new();
    if negative {
        written.push('-');
    }
    let digits = magnitude.to_string();
    if let Ok(places) = usize::try_from(places)
        && places > 0
    {
        if digits.len() <= places {
            written.push_str("0.");
            for _ in 0..places - digits.len() {
                written.push('0');
            }
            written.push_str(&digits);
        } else {
            let point = digits.len() - places;
            written.push_str(digits.get(..point).unwrap_or_default());
            written.push('.');
            written.push_str(digits.get(point..).unwrap_or_default());
        }
    } else {
        written.push_str(&digits);
    }
    text::new(&written)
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
    fn whole_numbers_take_a_point_before_their_last_places() {
        let show = |value: i64, places: u64| {
            let text = super::point_text(value, places);
            let shown = crate::text::string(text);
            asterion_runtime_objects::objects::release(text);
            shown
        };
        for (value, places, expected) in [
            (5, 2, "0.05"),
            (123, 2, "1.23"),
            (123, 5, "0.00123"),
            (-5, 2, "-0.05"),
            (0, 2, "0.00"),
            (0, 0, "0"),
            (i64::MIN, 0, "-9223372036854775808"),
            (i64::MAX, 18, "9.223372036854775807"),
            (7, 40, "0.0000000000000000000000000000000000000007"),
        ] {
            assert_eq!(
                show(value, places),
                expected,
                "{value} with {places} places"
            );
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
