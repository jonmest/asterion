//! Reading numbers from text and checking that they fit (TYP-53).

use std::str;

use asterion_abi::NumberType;

use super::conversions::{self, Sign};
use super::words;
use crate::text;

/// The bytes of text, which are in UTF-8.
fn bytes_of<'text>(object: u64) -> &'text [u8] {
    text::bytes(object)
}

/// The sign and the size of a whole number in the bytes, if it is one and fits 64 bits.
fn whole_value(text: &[u8]) -> Option<(Sign, u64)> {
    let (sign, digits) = match text.strip_prefix(b"-") {
        Some(rest) => (Sign::Negative, rest),
        None => (Sign::Positive, text),
    };
    if digits.is_empty() {
        return None;
    }
    if digits.len() <= 18 {
        let mut magnitude = 0u64;
        for &byte in digits {
            if !byte.is_ascii_digit() {
                return None;
            }
            magnitude = magnitude * 10 + u64::from(byte - b'0');
        }
        return Some((sign, magnitude));
    }
    let mut magnitude = 0u64;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            return None;
        }
        let digit = u64::from(byte - b'0');
        magnitude = magnitude.checked_mul(10)?.checked_add(digit)?;
    }
    Some((sign, magnitude))
}

/// One if the whole number in the text fits the type `number` (TYP-53).
pub fn fits(object: u64, number: u64) -> u64 {
    let Some(number) = NumberType::from_code(number).and_then(conversions::limits) else {
        return 0;
    };
    let Some((sign, magnitude)) = whole_value(bytes_of(object)) else {
        return 0;
    };
    u64::from(number.contains(sign, magnitude))
}

/// The whole number in the text, of the type `number` (TYP-53).
#[must_use]
pub fn read_integer(object: u64, number: u64) -> u64 {
    let Some(number) = NumberType::from_code(number) else {
        return 0;
    };
    let Some(limits) = conversions::limits(number) else {
        return 0;
    };
    let Some((sign, magnitude)) = whole_value(bytes_of(object)) else {
        return 0;
    };
    if limits.contains(sign, magnitude) {
        conversions::encode_integer(&limits, sign, magnitude)
    } else {
        0
    }
}

/// The nearest floating-point number to the text (TYP-53).
#[must_use]
pub fn read_float(object: u64, number: u64) -> u64 {
    let text = str::from_utf8(text::bytes(object)).unwrap_or("");
    if words::is_single(number) {
        let value = text.parse::<f32>().unwrap_or(f32::NAN);
        words::single_word(value)
    } else {
        let value = text.parse::<f64>().unwrap_or(f64::NAN);
        value.to_bits()
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;
    use asterion_runtime_objects::objects;

    use super::{fits, read_float, read_integer};
    use crate::text;

    // [TYP-53]
    #[test]
    fn whole_numbers_fit_and_are_read() {
        let check = |number: NumberType, input: &str, fits_it: bool, value: u64| {
            let object = text::new(input);
            assert_eq!(fits(object, number.code()), u64::from(fits_it));
            if fits_it {
                assert_eq!(read_integer(object, number.code()), value);
            }
            objects::release(object);
        };
        check(NumberType::I32, "2147483647", true, 2_147_483_647);
        check(NumberType::I32, "2147483648", false, 0);
        check(
            NumberType::I32,
            "-2147483648",
            true,
            (-2_147_483_648_i64).cast_unsigned(),
        );
        check(NumberType::I32, "-2147483649", false, 0);
        check(NumberType::U64, "18446744073709551615", true, u64::MAX);
        check(NumberType::U64, "18446744073709551616", false, 0);
        check(NumberType::U64, "-0", true, 0);
        check(NumberType::U64, "-1", false, 0);
        check(
            NumberType::Usize,
            "9007199254740991",
            true,
            9_007_199_254_740_991,
        );
        check(NumberType::Usize, "9007199254740992", false, 0);
        let object = text::new("1844674407370955161500000000000");
        assert_eq!(fits(object, NumberType::U64.code()), 0);
        objects::release(object);
    }

    // [TYP-53]
    #[test]
    fn floating_point_text_rounds_directly_to_the_type() {
        let read = |number: NumberType, input: &str| {
            let object = text::new(input);
            let value = read_float(object, number.code());
            objects::release(object);
            value
        };
        assert_eq!(read(NumberType::F64, "2.5e-3"), 0.0025_f64.to_bits());
        assert_eq!(read(NumberType::F64, "1e-400"), 0.0_f64.to_bits());
        assert!(f64::from_bits(read(NumberType::F64, "1e400")).is_infinite());
        assert_eq!(read(NumberType::F32, "0.5"), u64::from(0.5_f32.to_bits()));
        let cases = [
            ("18014399583223809", 18_014_400_656_965_632.0_f32),
            ("18014399583223808", 18_014_398_509_481_984.0_f32),
            ("18014399583223807", 18_014_398_509_481_984.0_f32),
            ("-18014399583223809", -18_014_400_656_965_632.0_f32),
            ("16777217.0000001", 16_777_218.0_f32),
            ("1.8014399583223809e16", 18_014_400_656_965_632.0_f32),
        ];
        for (input, expected) in cases {
            assert_eq!(
                read(NumberType::F32, input),
                u64::from(expected.to_bits()),
                "{input}"
            );
        }
    }
}
