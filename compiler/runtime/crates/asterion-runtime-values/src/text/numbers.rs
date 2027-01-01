//! The letters of Unicode, the predicates of number text, and adding numbers to a text.

use asterion_abi::NumberType;

use crate::numbers;
use crate::text::base;

/// Adds the decimal text of an `i64`, given by its bits, to `text`, which it takes over.
#[must_use]
pub fn append_i64(text: u64, value: u64) -> u64 {
    let digits = numbers::integer_text(value, NumberType::I64.code());
    append_str(text, digits.as_str())
}

/// Adds the decimal text of a `u64` to `text`, which it takes over.
#[must_use]
pub fn append_u64(text: u64, value: u64) -> u64 {
    let digits = numbers::integer_text(value, NumberType::U64.code());
    append_str(text, digits.as_str())
}

/// Adds the decimal text of an `f64`, given by its bits, to `text`, which it takes over.
#[must_use]
pub fn append_f64(text: u64, bits: u64) -> u64 {
    let digits = numbers::float_text(bits, NumberType::F64.code());
    append_str(text, digits.as_str())
}

/// Adds `part`, which is UTF-8, to `text`, which it takes over.
fn append_str(text: u64, part: &str) -> u64 {
    let mut out = base::Appending::new(text, part.len(), true);
    out.add(part.as_bytes());
    out.done()
}

/// Whether a character is a letter in Unicode, as a number for a `Bool`.
#[must_use]
pub fn char_is_letter(code: u64) -> u64 {
    let character = u32::try_from(code).ok().and_then(char::from_u32);
    u64::from(character.is_some_and(char::is_alphabetic))
}

/// Whether text is an optional `-` and at least one of the digits `0` to `9`.
pub fn is_whole_number(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let digits = bytes.strip_prefix(b"-").unwrap_or(bytes);
    let digits = !digits.is_empty() && digits.iter().all(u8::is_ascii_digit);
    u64::from(digits)
}

/// Whether text is a number with an optional fraction and exponent, as TYP-53 says.
#[must_use]
pub fn is_decimal_number(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let bytes = bytes.strip_prefix(b"-").unwrap_or(bytes);
    let Some(rest) = take_digits(bytes) else {
        return 0;
    };
    let rest = match rest.strip_prefix(b".") {
        Some(after) => match take_digits(after) {
            Some(rest) => rest,
            None => return 0,
        },
        None => rest,
    };
    let rest = match rest.first().copied() {
        Some(b'e' | b'E') => {
            let after = rest.get(1..).unwrap_or_default();
            let after = after
                .strip_prefix(b"+")
                .or_else(|| after.strip_prefix(b"-"))
                .unwrap_or(after);
            match take_digits(after) {
                Some(rest) => rest,
                None => return 0,
            }
        }
        _ => rest,
    };
    u64::from(rest.is_empty())
}

/// The bytes after the first digits, if there is at least one of them.
fn take_digits(bytes: &[u8]) -> Option<&[u8]> {
    let mut rest = bytes;
    let mut taken = false;
    while let Some((first, after)) = rest.split_first() {
        if !first.is_ascii_digit() {
            break;
        }
        taken = true;
        rest = after;
    }
    taken.then_some(rest)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{
        append_f64, append_i64, append_u64, char_is_letter, is_decimal_number, is_whole_number,
    };
    use crate::text::base;

    // [TYP-50]
    #[test]
    fn appended_numbers_are_the_same_as_their_text() {
        let text = base::new("n=");
        let text = append_i64(text, (-123_i64).cast_unsigned());
        let text = append_f64(text, 1.5_f64.to_bits());
        let text = append_u64(text, u64::MAX);
        assert_eq!(base::as_str(text), "n=-1231.518446744073709551615");
        objects::release(text);
    }

    // [TYP-62]
    #[test]
    fn letters_are_those_of_every_script() {
        for letter in ['a', 'Z', 'é', 'ß', 'я', '日', 'ª'] {
            assert_eq!(char_is_letter(u64::from(letter)), 1, "{letter}");
        }
        for other in ['1', ' ', '_', '-', '\n', '€', '😀'] {
            assert_eq!(char_is_letter(u64::from(other)), 0, "{other}");
        }
    }

    // [TYP-53]
    #[test]
    fn whole_number_text_has_only_an_optional_sign_and_digits() {
        for (text, whole) in [
            ("12", true),
            ("-12", true),
            ("007", true),
            ("-0", true),
            ("", false),
            ("-", false),
            ("+1", false),
            ("1\n", false),
            (" 1", false),
            ("1.5", false),
            ("--1", false),
            ("١", false),
        ] {
            let object = base::new(text);
            assert_eq!(is_whole_number(object), u64::from(whole), "{text:?}");
            objects::release(object);
        }
    }

    // [TYP-53]
    #[test]
    fn decimal_number_text_has_an_optional_fraction_and_exponent() {
        for (text, decimal) in [
            ("12", true),
            ("-1.5", true),
            ("2.5e-3", true),
            ("1E3", true),
            ("1e+3", true),
            ("-0.0", true),
            (".5", false),
            ("5.", false),
            ("1e", false),
            ("1e+", false),
            ("e5", false),
            ("1.5.2", false),
            ("1,5", false),
            (" 1.5", false),
            ("1e2.5", false),
        ] {
            let object = base::new(text);
            assert_eq!(is_decimal_number(object), u64::from(decimal), "{text:?}");
            objects::release(object);
        }
    }
}
