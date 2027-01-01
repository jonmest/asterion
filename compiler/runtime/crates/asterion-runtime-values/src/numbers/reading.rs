//! Reading numbers from text and checking that they fit (TYP-53).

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

/// The magnitude of a whole number in a base from 2 to 36, or zero if it is no number, does not
/// fit `u64`, or is zero.
#[must_use]
pub fn parse_base(object: u64, base: u64) -> u64 {
    if !(2..=36).contains(&base) {
        return 0;
    }
    let text = text::as_str(object);
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || digits.starts_with('+') || digits.starts_with('-') {
        return 0;
    }
    let base = u32::try_from(base).unwrap_or(10);
    u64::from_str_radix(digits, base).unwrap_or(0)
}

/// Rust reads five digits of an exponent, or six, and takes no notice of the others. Then the number is 0
/// or infinite, unless the text has so many digits itself that they make up for the exponent.
const LONG: usize = 60_000;

/// More digits than any number that is exactly between two `f64` has.
const MOST_DIGITS: usize = 800;

/// A long text with an exponent, written with few digits and all of the exponent.
fn shortened(text: &str) -> Option<String> {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (digits, exponent) = rest.split_once(['e', 'E'])?;
    let beyond = if exponent.starts_with('-') {
        i64::MIN / 2
    } else {
        i64::MAX / 2
    };
    let mut exponent = exponent.parse().unwrap_or(beyond);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    exponent -= i64::try_from(fraction.len()).ok()?;

    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0');
    let (first, others) = digits.split_at_checked(MOST_DIGITS).unwrap_or((digits, ""));
    exponent += i64::try_from(others.len()).ok()?;
    // A digit after the others says that the number is a little larger than they are.
    let more = if others.bytes().any(|digit| digit != b'0') {
        exponent -= 1;
        "1"
    } else {
        ""
    };

    let end = i64::try_from(LONG).ok()?;
    Some(format!(
        "{sign}0{first}{more}e{}",
        exponent.clamp(-end, end)
    ))
}

/// The nearest floating-point number to the text (TYP-53).
#[must_use]
pub fn read_float(object: u64, number: u64) -> u64 {
    let text = text::as_str(object);
    let shorter = if text.len() > LONG {
        shortened(text)
    } else {
        None
    };
    let text = shorter.as_deref().unwrap_or(text);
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
    fn whole_numbers_in_other_bases_are_read_to_their_magnitude() {
        let read = |input: &str, base: u64| {
            let object = text::new(input);
            let value = super::parse_base(object, base);
            objects::release(object);
            value
        };
        assert_eq!(read("7f", 16), 127);
        assert_eq!(read("7F", 16), 127);
        assert_eq!(read("-ff", 16), 255);
        assert_eq!(read("000000000000000000000000000001", 2), 1);
        assert_eq!(read("z", 36), 35);
        for (input, base) in [
            ("", 16),
            ("-", 16),
            ("--1", 16),
            ("+1", 16),
            ("-+1", 16),
            ("0x10", 16),
            ("2", 2),
            ("1_0", 10),
            ("١", 10),
            ("ffffff", 2),
            ("10000000000000000", 16),
        ] {
            assert_eq!(read(input, base), 0, "{input} in base {base}");
        }
        assert_eq!(read("10", 1), 0);
        assert_eq!(read("10", 37), 0);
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

    // [TYP-53]
    #[test]
    fn an_exponent_counts_whole_beside_as_many_digits() {
        let zeros = "0".repeat(1_000_000);
        let read = |input: &str, number: NumberType| {
            let object = text::new(input);
            let value = read_float(object, number.code());
            objects::release(object);
            value
        };
        let double = |input: &str| f64::from_bits(read(input, NumberType::F64)).to_string();
        assert_eq!(double(&format!("0.{zeros}25e1000001")), "2.5");
        assert_eq!(double(&format!("-0.{zeros}25E+1000000")), "-0.25");
        assert_eq!(double(&format!("15{zeros}e-1000001")), "1.5");
        assert_eq!(double(&format!("1{zeros}e-2000000")), "0");
        assert_eq!(double(&format!("0.{zeros}1e99999999999999999999")), "inf");
        assert_eq!(double(&format!("1{zeros}e-99999999999999999999")), "0");
        assert_eq!(double(&format!("0.{zeros}e1000001")), "0");
        // Exactly between two numbers, and a little above.
        let middle = format!("9007199254740993{zeros}");
        assert_eq!(double(&format!("{middle}e-1000000")), "9007199254740992");
        assert_eq!(double(&format!("{middle}1e-1000001")), "9007199254740994");
        let single = |input: &str| read(input, NumberType::F32);
        assert_eq!(
            single(&format!("16777217{zeros}1e-1000001")),
            u64::from(16_777_218.0_f32.to_bits())
        );
    }
}
