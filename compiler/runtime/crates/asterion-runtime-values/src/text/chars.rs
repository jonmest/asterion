//! Counting characters, cutting text, and going to and from characters and bytes.

use std::str;

use asterion_abi::{Kind, LENGTH};
use asterion_runtime_objects::{memory, objects};

use crate::text::{base, make};
use crate::values;

/// How many Unicode scalar values the text has.
#[must_use]
pub fn char_count(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = bytes.iter().filter(|byte| (**byte & 0xc0) != 0x80).count();
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The first `count` Unicode scalar values of the text.
#[must_use]
pub fn take(text: u64, count: u64) -> u64 {
    let source = base::as_str(text);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let end = after_characters(source, count);
    if end == source.len() {
        return base::shared(text);
    }
    let taken = source.get(..end).unwrap_or_default();
    base::new(taken)
}

/// The text without its first `count` Unicode scalar values.
#[must_use]
pub fn skip(text: u64, count: u64) -> u64 {
    let source = base::as_str(text);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let at = after_characters(source, count);
    if at == 0 {
        return base::shared(text);
    }
    let rest = source.get(at..).unwrap_or_default();
    base::new(rest)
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
        let count = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let array = objects::new_array(count, Kind::Numbers);
        let words = values::field_words_mut(array, bytes.len());
        for (word, byte) in words.iter_mut().zip(bytes) {
            *word = u64::from(*byte);
        }
        return array;
    }
    let source = base::as_str(text);
    let count = u64::try_from(source.chars().count()).unwrap_or(u64::MAX);
    let array = objects::new_array(count, Kind::Numbers);
    let words = values::field_words_mut(array, source.chars().count());
    for (word, character) in words.iter_mut().zip(source.chars()) {
        *word = u64::from(u32::from(character));
    }
    array
}

/// A text with the characters whose Unicode scalar values the array holds, in order.
#[must_use]
pub fn from_chars(characters: u64) -> u64 {
    let length = memory::read(characters, LENGTH);
    let count = u32::try_from(length).unwrap_or(0);
    let mut text = String::new();
    for position in 0..count {
        let code = memory::read(characters, objects::field_offset(position));
        text.push(base::character(code));
    }
    base::new(&text)
}

/// The bytes of the text in UTF-8, as an array.
#[must_use]
pub fn text_bytes(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let array = objects::new_array(length, Kind::Numbers);
    let words = values::field_words_mut(array, bytes.len());
    for (word, byte) in words.iter_mut().zip(bytes) {
        *word = u64::from(*byte);
    }
    array
}

/// The text that the bytes are in UTF-8, or `None` if they are not UTF-8.
#[must_use]
pub fn from_bytes_array(array: u64) -> u64 {
    let length = memory::read(array, LENGTH);
    let count = usize::try_from(length).unwrap_or(0);
    let mut bytes = Vec::with_capacity(count);
    for &word in values::field_words(array, count) {
        bytes.push(u8::try_from(word).unwrap_or(0));
    }
    match str::from_utf8(&bytes) {
        Ok(text) => make::some_object(base::new(text)),
        Err(_) => make::none(),
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, LENGTH, SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};

    use super::{char_count, chars, from_bytes_array, from_chars, skip, take, text_bytes};
    use crate::text::base;

    fn tag(object: u64) -> u16 {
        Shape::from_word(memory::read(object, SHAPE)).map_or(0xffff, |shape| shape.tag)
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
    fn text_goes_to_characters_and_back() {
        let text = base::new("añ😀");
        let array = chars(text);
        assert_eq!(memory::read(array, LENGTH), 3);
        assert_eq!(memory::read(array, objects::field_offset(0)), 97);
        assert_eq!(memory::read(array, objects::field_offset(1)), 0xf1);
        assert_eq!(memory::read(array, objects::field_offset(2)), 0x1f600);
        let back = from_chars(array);
        assert_eq!(base::string(back), "añ😀");
        for object in [text, array, back] {
            objects::release(object);
        }
    }

    // [TYP-49]
    #[test]
    fn text_goes_to_utf8_bytes_and_back_when_they_are_utf8() {
        let text = base::new("é😀");
        let array = text_bytes(text);
        assert_eq!(memory::read(array, LENGTH), 6);
        assert_eq!(memory::read(array, objects::field_offset(0)), 195);
        assert_eq!(memory::read(array, objects::field_offset(5)), 128);
        let back = from_bytes_array(array);
        assert_eq!(tag(back), 0);
        let field = memory::read(back, objects::field_offset(0));
        assert_eq!(base::string(field), "é😀");
        for object in [text, array, back] {
            objects::release(object);
        }
        let invalid = objects::new_array(1, Kind::Numbers);
        memory::write(invalid, objects::field_offset(0), 255);
        let none = from_bytes_array(invalid);
        assert_eq!(tag(none), 1);
        for object in [invalid, none] {
            objects::release(object);
        }
    }
}
