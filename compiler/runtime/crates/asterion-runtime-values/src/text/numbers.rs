//! The numbers of characters, and the two predicates of number text.

use crate::text::{base, make};

/// The Unicode scalar value of a character.
#[must_use]
pub fn char_code(code: u64) -> u64 {
    code
}

/// The character with this Unicode scalar value, if it is one.
#[must_use]
pub fn char_from_code(code: u64) -> u64 {
    let valid = code <= 0x10_ffff && !(0xd800..=0xdfff).contains(&code);
    if valid {
        make::some_number(code)
    } else {
        make::none()
    }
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
    use asterion_abi::{SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use super::{char_code, char_from_code, char_is_letter, is_decimal_number, is_whole_number};
    use crate::text::base;

    fn tag(object: u64) -> u16 {
        Shape::from_word(memory::read(object, SHAPE)).map_or(0xffff, |shape| shape.tag)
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

    // [TYP-57]
    #[test]
    fn characters_and_their_numbers_go_both_ways() {
        assert_eq!(char_code(97), 97);
        assert_eq!(char_code(0x1f600), 0x1f600);
        for (code, valid) in [
            (0, true),
            (97, true),
            (0x1f600, true),
            (0x0010_ffff, true),
            (0xd7ff, true),
            (0xd800, false),
            (0xdfff, false),
            (0xe000, true),
            (0x0011_0000, false),
        ] {
            let option = char_from_code(code);
            assert_eq!(tag(option), u16::from(!valid), "code {code:#x}");
            if valid {
                assert_eq!(memory::read(option, objects::field_offset(0)), code);
            }
            objects::release(option);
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
