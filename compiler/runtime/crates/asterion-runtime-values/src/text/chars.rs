//! Counting characters, cutting text, and going to and from characters and bytes.

use std::str;

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

use crate::text::{base, make};
use crate::{arrays, bytes};

/// How many Unicode scalar values the text has.
#[must_use]
pub fn char_count(text: u64) -> u64 {
    let bytes = base::bytes(text);
    if bytes.is_ascii() {
        return u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    }
    let count = bytes.iter().filter(|byte| (**byte & 0xc0) != 0x80).count();
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The first `count` Unicode scalar values of the text.
#[must_use]
pub fn take(text: u64, count: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count >= bytes.len() {
        return base::shared(text);
    }
    let end = if bytes.get(..count).is_some_and(<[u8]>::is_ascii) {
        count
    } else {
        after_characters(base::as_str(text), count)
    };
    if end == bytes.len() {
        return base::shared(text);
    }
    base::from_bytes(bytes.get(..end).unwrap_or_default())
}

/// The text without its first `count` Unicode scalar values.
#[must_use]
pub fn skip(text: u64, count: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count == 0 {
        return base::shared(text);
    }
    let at = if count >= bytes.len() {
        bytes.len()
    } else if bytes.get(..count).is_some_and(<[u8]>::is_ascii) {
        count
    } else {
        after_characters(base::as_str(text), count)
    };
    base::from_bytes(bytes.get(at..).unwrap_or_default())
}

/// Where the text is after `count` characters, or its end if it has fewer.
fn after_characters(text: &str, count: usize) -> usize {
    text.char_indices()
        .nth(count)
        .map_or(text.len(), |(at, _)| at)
}

/// The characters of the text, as an array of their Unicode scalar values.
#[must_use]
pub fn chars(text: u64) -> u64 {
    let bytes = base::bytes(text);
    if bytes.is_ascii() {
        return bytes::array(bytes);
    }
    let count = char_count(text);
    let mut array = Own::new(count, Kind::Numbers);
    for (word, character) in array.words().iter_mut().zip(base::as_str(text).chars()) {
        *word = u64::from(u32::from(character));
    }
    array.done()
}

/// A text with the characters whose Unicode scalar values the array holds, in order.
#[must_use]
pub fn from_chars(characters: u64) -> u64 {
    let codes = arrays::words(characters);
    let mut length = 0usize;
    for &code in codes {
        length = length.saturating_add(base::character(code).len_utf8());
    }
    base::with_bytes(length, |out| {
        let mut at = 0usize;
        let mut buffer = [0u8; 4];
        for &code in codes {
            let encoded = base::character(code).encode_utf8(&mut buffer);
            let bytes = encoded.as_bytes();
            let end = at.saturating_add(bytes.len());
            if let Some(place) = out.get_mut(at..end) {
                place.copy_from_slice(bytes);
                at = end;
            }
        }
    })
}

/// The bytes of the text in UTF-8, as an array.
#[must_use]
pub fn text_bytes(text: u64) -> u64 {
    bytes::array(base::bytes(text))
}

/// The text that the bytes are in UTF-8, or `None` if they are not UTF-8.
#[must_use]
pub fn from_bytes_array(array: u64) -> u64 {
    let words = arrays::words(array);
    let text = base::with_bytes(words.len(), |out| {
        for (place, word) in out.iter_mut().zip(words) {
            *place = u8::try_from(*word).unwrap_or(0);
        }
    });
    if str::from_utf8(base::bytes(text)).is_err() {
        objects::release(text);
        return make::none();
    }
    make::some_object(text)
}

/// The text that the bytes from `from` up to `to` are in UTF-8, or `None` if they are not
/// UTF-8. Positions after the end count as the end.
#[must_use]
pub fn from_bytes_part(array: u64, from: u64, to: u64) -> u64 {
    let words = arrays::words(array);
    let length = u64::try_from(words.len()).unwrap_or(u64::MAX);
    let start = from.min(length);
    let end = to.min(length).max(start);
    let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(end)) else {
        return make::none();
    };
    let some = words.get(start..end).unwrap_or_default();
    let text = base::with_bytes(some.len(), |out| {
        for (place, word) in out.iter_mut().zip(some) {
            *place = u8::try_from(*word).unwrap_or(0);
        }
    });
    if str::from_utf8(base::bytes(text)).is_err() {
        objects::release(text);
        return make::none();
    }
    make::some_object(text)
}

/// The bytes of `U+FFFD` in UTF-8.
const REPLACEMENT: &[u8] = "\u{fffd}".as_bytes();

/// A new text with these bytes, with `U+FFFD` for each part that is no UTF-8, as
/// `String::from_utf8_lossy` does.
#[must_use]
pub fn from_bytes_lossy(bytes: &[u8]) -> u64 {
    if let Ok(text) = str::from_utf8(bytes) {
        return base::from_bytes(text.as_bytes());
    }
    let length = length_of(bytes);
    base::with_bytes(length, |out| {
        let mut at = 0;
        let mut place = 0;
        while let Some(rest) = bytes.get(at..) {
            if rest.is_empty() {
                return;
            }
            match str::from_utf8(rest) {
                Ok(valid) => {
                    copy(out, &mut place, valid.as_bytes());
                    return;
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    copy(out, &mut place, rest.get(..valid).unwrap_or_default());
                    copy(out, &mut place, REPLACEMENT);
                    let invalid = error.error_len().unwrap_or(rest.len() - valid);
                    at = at.saturating_add(valid).saturating_add(invalid);
                }
            }
        }
    })
}

/// How many bytes [`from_bytes_lossy`] makes of these bytes.
fn length_of(bytes: &[u8]) -> usize {
    let mut at = 0;
    let mut length = 0usize;
    while let Some(rest) = bytes.get(at..) {
        if rest.is_empty() {
            break;
        }
        match str::from_utf8(rest) {
            Ok(valid) => {
                length = length.saturating_add(valid.len());
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                length = length
                    .saturating_add(valid)
                    .saturating_add(REPLACEMENT.len());
                let invalid = error.error_len().unwrap_or(rest.len() - valid);
                at = at.saturating_add(valid).saturating_add(invalid);
            }
        }
    }
    length
}

/// Writes `bytes` into `out` at `place`, and moves `place` past them.
fn copy(out: &mut [u8], place: &mut usize, bytes: &[u8]) {
    let end = place.saturating_add(bytes.len());
    if let Some(part) = out.get_mut(*place..end) {
        part.copy_from_slice(bytes);
    }
    *place = end;
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, LENGTH};
    use asterion_runtime_objects::{memory, objects};

    use super::{
        char_count, chars, from_bytes_array, from_bytes_lossy, from_bytes_part, from_chars, skip,
        take, text_bytes,
    };
    use crate::arrays;
    use crate::text::base;

    fn tag(object: u64) -> u16 {
        objects::tag_of(object)
    }

    // [TYP-49]
    #[test]
    fn counting_and_cutting_text_stays_at_character_boundaries() {
        let text = base::new("a😀é");
        assert_eq!(char_count(text), 3);
        let cases = [
            (0, "", "a😀é"),
            (2, "a😀", "é"),
            (3, "a😀é", ""),
            (9, "a😀é", ""),
        ];
        for (count, taken, skipped) in cases {
            let prefix = take(text, count);
            let rest = skip(text, count);
            assert_eq!(base::string(prefix), taken);
            assert_eq!(base::string(rest), skipped);
            for object in [prefix, rest] {
                objects::release(object);
            }
        }
        objects::release(text);
    }

    // [TYP-49]
    #[test]
    fn a_part_of_bytes_becomes_text_without_a_slice() {
        let valid = arrays::new(&[97, 98, 99], Kind::Numbers);
        let whole = from_bytes_part(valid, 1, 3);
        let some = make_some(whole);
        assert_eq!(base::string(some), "bc");
        let invalid = arrays::new(&[97, 255, 98], Kind::Numbers);
        let none = from_bytes_part(invalid, 0, 3);
        assert_eq!(objects::tag_of(none), 1);
        let after = from_bytes_part(valid, 3, 10);
        let empty = make_some(after);
        assert_eq!(base::string(empty), "");
        for object in [whole, invalid, none, after, valid] {
            objects::release(object);
        }
    }

    fn make_some(some: u64) -> u64 {
        objects::field(some, 0)
    }

    // [TYP-49]
    #[test]
    fn text_goes_to_characters_and_back() {
        let text = base::new("añ😀");
        let array = chars(text);
        assert_eq!(memory::read(array, LENGTH), 3);
        assert_eq!(arrays::element(array, 0), 97);
        assert_eq!(arrays::element(array, 1), 0xf1);
        assert_eq!(arrays::element(array, 2), 0x1f600);
        let back = from_chars(array);
        assert_eq!(base::string(back), "añ😀");
        for object in [text, array, back] {
            objects::release(object);
        }
    }

    // [TYP-49]
    #[test]
    fn characters_that_are_no_scalar_value_are_replaced() {
        let characters = arrays::new(&[0x61, 0x110000, 0xd800], Kind::Numbers);
        let text = from_chars(characters);
        assert_eq!(base::string(text), "a\u{fffd}\u{fffd}");
        objects::release(text);
        objects::release(characters);
    }

    // [TYP-49]
    #[test]
    fn text_goes_to_utf8_bytes_and_back_when_they_are_utf8() {
        let text = base::new("é😀");
        let array = text_bytes(text);
        assert_eq!(memory::read(array, LENGTH), 6);
        assert_eq!(arrays::element(array, 0), 195);
        assert_eq!(arrays::element(array, 5), 128);
        let back = from_bytes_array(array);
        assert_eq!(tag(back), 0);
        let field = memory::read(back, objects::field_offset(0));
        assert_eq!(base::string(field), "é😀");
        for object in [text, array, back] {
            objects::release(object);
        }
        let invalid = arrays::new(&[255], Kind::Numbers);
        let none = from_bytes_array(invalid);
        assert_eq!(tag(none), 1);
        for object in [invalid, none] {
            objects::release(object);
        }
        let words = arrays::new(&[65, 300], Kind::Numbers);
        let made = from_bytes_array(words);
        assert_eq!(tag(made), 0);
        let field = memory::read(made, objects::field_offset(0));
        assert_eq!(base::bytes(field), b"A\0");
        for object in [words, made] {
            objects::release(object);
        }
    }

    // [PRG-16]
    #[test]
    fn lossy_text_matches_the_one_from_the_standard_ways() {
        let cases: [&[u8]; 14] = [
            b"",
            b"plain",
            "é😀".as_bytes(),
            &[0xff],
            &[0xc3],
            &[0xc3, 0xa9, 0xff, b'a'],
            &[0xf0, 0x9f, 0x98, 0x80, 0xf0],
            &[0xc0, 0xc0, 0xc1],
            &[0xed, 0xa0, 0x80],
            &[0x80, 0x80],
            &[0xf4, 0x90, 0x80, 0x80],
            b"te\xffa",
            b"\xf0\x9f\x98\x80\xe2\x82",
            &[0xe2, 0x82, 0xac, 0xf0, 0x9f],
        ];
        for bytes in cases {
            let made = from_bytes_lossy(bytes);
            let expected = base::new(&String::from_utf8_lossy(bytes));
            assert_eq!(base::bytes(made), base::bytes(expected), "{bytes:?}");
            objects::release(made);
            objects::release(expected);
        }
    }
}
