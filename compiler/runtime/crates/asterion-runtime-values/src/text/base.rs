//! Text objects: their count, shape, length in bytes, and then the bytes in UTF-8.

use std::fmt::Write;
use std::str;

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

/// The most bytes that a text can have, so that it fits every target (TYP-62).
pub(crate) const LIMIT: u64 = 1 << 28;

/// New text with these bytes.
#[must_use]
pub fn new(text: &str) -> u64 {
    from_bytes(text.as_bytes())
}

/// New text with these bytes, which are UTF-8.
pub(crate) fn from_bytes(bytes: &[u8]) -> u64 {
    from_parts(&[bytes])
}

/// New text with the bytes of these parts after each other, which together are UTF-8: one object,
/// and each byte copied once.
pub(crate) fn from_parts(parts: &[&[u8]]) -> u64 {
    let total: usize = parts.iter().map(|part| part.len()).sum();
    let length = u64::try_from(total).unwrap_or(u64::MAX);
    let object = objects::allocate(length.saturating_add(24));
    let shape = Shape {
        kind: Kind::Text,
        tag: 0,
        fields: 0,
    };
    memory::write(object, COUNT, 1);
    memory::write(object, SHAPE, shape.word());
    memory::write(object, LENGTH, length);
    let mut offset = FIELDS;
    for part in parts {
        memory::copy(object, offset, part);
        offset = offset.saturating_add(i32::try_from(part.len()).unwrap_or(i32::MAX));
    }
    object
}

/// Another reference to the same text, which never changes.
pub(crate) fn shared(text: u64) -> u64 {
    objects::retain(text);
    text
}

/// The bytes of text, which the caller borrows.
#[must_use]
pub fn bytes<'text>(text: u64) -> &'text [u8] {
    let length = usize::try_from(memory::read(text, LENGTH)).unwrap_or(0);
    memory::bytes(text, FIELDS, length)
}

/// The text as a borrowed Rust string.
pub(crate) fn as_str<'text>(text: u64) -> &'text str {
    // SAFETY: every text object is made from valid UTF-8: `new` takes a `str`, and the other
    // constructors copy slices of such text or validate the bytes in `from_bytes_array`.
    unsafe { str::from_utf8_unchecked(bytes(text)) }
}

/// The text as a Rust string.
#[must_use]
pub fn string(text: u64) -> String {
    as_str(text).to_owned()
}

/// The message of a panic for text that would be too long (TYP-62).
pub const TOO_LONG: &str = "the text is too long";

/// Whether text with this many bytes is not too long (TYP-62).
pub(crate) fn fits(bytes: u64) -> bool {
    bytes <= LIMIT
}

/// The character with this Unicode scalar value, or the replacement character.
pub(crate) fn character(code: u64) -> char {
    u32::try_from(code)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Two texts after each other.
#[must_use]
pub fn join(left: u64, right: u64) -> u64 {
    from_parts(&[bytes(left), bytes(right)])
}

/// Three texts after each other, as new text.
#[must_use]
pub fn join_three(first: u64, second: u64, third: u64) -> u64 {
    from_parts(&[bytes(first), bytes(second), bytes(third)])
}

/// Where `part` first appears in `text`. An empty part appears at the start.
#[must_use]
pub fn find(text: &[u8], part: &[u8]) -> Option<usize> {
    if part.is_empty() {
        return Some(0);
    }
    let first = *part.first()?;
    if part.len() == 1 {
        return text.iter().position(|byte| *byte == first);
    }
    let mut start = 0;
    while let Some(rest) = text.get(start..) {
        let offset = rest.iter().position(|byte| *byte == first)?;
        let at = start.saturating_add(offset);
        if text.get(at..)?.starts_with(part) {
            return Some(at);
        }
        start = at.saturating_add(1);
    }
    None
}

/// The text with every part, which is not empty, changed to `by`, from the left.
#[must_use]
pub fn replace(text: u64, part: u64, by: u64) -> u64 {
    let (mut rest, part, by) = (bytes(text), bytes(part), bytes(by));
    if part.is_empty() {
        return shared(text);
    }
    let mut replaced = Vec::with_capacity(rest.len());
    while let Some(at) = find(rest, part) {
        replaced.extend_from_slice(rest.get(..at).unwrap_or_default());
        replaced.extend_from_slice(by);
        rest = rest.get(at + part.len()..).unwrap_or_default();
    }
    replaced.extend_from_slice(rest);
    from_bytes(&replaced)
}

/// Text as it is written in code: in quotes, with `\n`, `\r`, `\t`, `\"`, `\\`, and `\${`
/// escaped, and every other control character as `\u{..}`.
#[must_use]
pub fn quote(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

/// A character as it is written in code, in single quotes.
#[must_use]
pub fn quote_character(character: char) -> String {
    match character {
        '"' => "'\"'".to_owned(),
        '\'' => "'\\''".to_owned(),
        other => format!("'{}'", escaped(&other.to_string())),
    }
}

fn escaped(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '$' if characters.peek() == Some(&'{') => quoted.push_str("\\$"),
            control if control.is_control() => {
                write!(quoted, "\\u{{{:x}}}", u32::from(control)).ok();
            }
            other => quoted.push(other),
        }
    }
    quoted
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{as_str, bytes, character, find, quote, quote_character, replace, string};

    #[test]
    fn text_is_quoted_as_it_is_written_in_code() {
        assert_eq!(
            quote("a\"b\\c\n${x}$y\u{1}"),
            "\"a\\\"b\\\\c\\n\\${x}$y\\u{1}\""
        );
        assert_eq!(quote_character('\''), "'\\''");
        assert_eq!(quote_character('"'), "'\"'");
        assert_eq!(quote_character('\t'), "'\\t'");
    }

    #[test]
    fn parts_are_found_and_replaced_from_the_left() {
        assert_eq!(find(b"banana", b"an"), Some(1));
        assert_eq!(find(b"banana", b""), Some(0));
        assert_eq!(find(b"banana", b"x"), None);
        let (text, part, by) = (super::new("aaa"), super::new("aa"), super::new("o"));
        let replaced = replace(text, part, by);
        assert_eq!(string(replaced), "oa");
        assert_eq!(bytes(replaced).len(), 2);
        for object in [text, part, by, replaced] {
            objects::release(object);
        }
    }

    // [TYP-49]
    #[test]
    fn text_is_read_as_its_utf8_bytes() {
        let text = super::new("é😀");
        assert_eq!(bytes(text), "é😀".as_bytes());
        assert_eq!(as_str(text), "é😀");
        assert_eq!(string(text), "é😀");
        assert_eq!(character(0x1f600), '😀');
        assert_eq!(character(0x0011_0000), char::REPLACEMENT_CHARACTER);
        objects::release(text);
    }
}
