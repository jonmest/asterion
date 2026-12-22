//! Text objects: their count, shape, length in bytes, and then the bytes in UTF-8.

use std::fmt::Write;
use std::str;

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects, upward};

/// New text with these bytes.
#[must_use]
pub fn new(text: &str) -> u64 {
    from_bytes(text.as_bytes())
}

/// New text with these bytes, which are UTF-8.
pub(crate) fn from_bytes(bytes: &[u8]) -> u64 {
    from_parts(&[bytes])
}

/// New text with the bytes of these parts after each other, or `None` if there is no memory.
pub(crate) fn try_from_parts(parts: &[&[u8]]) -> Option<u64> {
    let mut total = 0u64;
    for part in parts {
        total = total.checked_add(u64::try_from(part.len()).ok()?)?;
    }
    let object = try_text(total)?;
    let mut at = 0usize;
    for part in parts {
        put(object, at, part);
        at = at.checked_add(part.len())?;
    }
    Some(object)
}

/// New text with the bytes of these parts after each other, which together are UTF-8: one object,
/// and each byte copied once.
pub(crate) fn from_parts(parts: &[&[u8]]) -> u64 {
    match try_from_parts(parts) {
        Some(text) => text,
        None => upward::panic(TOO_LONG),
    }
}

/// A new text object with room for `length` bytes, or `None` if it cannot be made.
pub(crate) fn try_text(length: u64) -> Option<u64> {
    let header = u64::try_from(FIELDS).ok()?;
    let object = objects::try_allocate(length.checked_add(header)?)?;
    let shape = Shape {
        kind: Kind::Text,
        tag: 0,
        fields: 0,
    };
    memory::write(object, COUNT, 1);
    memory::write(object, SHAPE, shape.word());
    memory::write(object, LENGTH, length);
    Some(object)
}

/// Copies `bytes` into a new text object at a byte position after its start.
pub(crate) fn put(object: u64, at: usize, bytes: &[u8]) {
    let start = usize::try_from(FIELDS)
        .unwrap_or_default()
        .saturating_add(at);
    memory::copy_at(object, start, bytes);
}

/// Writes `pattern` into a new text object at `at`, until `total` bytes are filled.
pub(crate) fn repeat_into(object: u64, at: usize, pattern: &[u8], total: usize) {
    if total == 0 || pattern.is_empty() {
        return;
    }
    let first = pattern.len().min(total);
    let first_bytes = pattern.get(..first).unwrap_or_default();
    put(object, at, first_bytes);
    let start = usize::try_from(FIELDS)
        .unwrap_or_default()
        .saturating_add(at);
    let mut written = first;
    while written < total {
        let take = written.min(total - written);
        memory::copy_within(object, start, start.saturating_add(written), take);
        written = written.saturating_add(take);
    }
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

/// The text with every part, which is not empty, changed to `by`, from the left, or `None` if it
/// cannot be made.
#[must_use]
pub fn try_replace(text: u64, part: u64, by: u64) -> Option<u64> {
    let (text_bytes, part_bytes, by_bytes) = (bytes(text), bytes(part), bytes(by));
    if part_bytes.is_empty() {
        return Some(shared(text));
    }
    let total = replaced_length(text_bytes, part_bytes, by_bytes)?;
    let object = try_text(total)?;
    let mut at = 0usize;
    let mut rest = text_bytes;
    while let Some(found) = find(rest, part_bytes) {
        let before = rest.get(..found)?;
        put(object, at, before);
        at = at.checked_add(before.len())?;
        put(object, at, by_bytes);
        at = at.checked_add(by_bytes.len())?;
        rest = rest.get(found.checked_add(part_bytes.len())?..)?;
    }
    put(object, at, rest);
    Some(object)
}

/// The text with every part, which is not empty, changed to `by`, from the left.
#[must_use]
pub fn replace(text: u64, part: u64, by: u64) -> u64 {
    match try_replace(text, part, by) {
        Some(text) => text,
        None => upward::panic(TOO_LONG),
    }
}

/// How many bytes the text has after every part is changed to `by`.
fn replaced_length(text: &[u8], part: &[u8], by: &[u8]) -> Option<u64> {
    let mut total = 0u64;
    let mut rest = text;
    while let Some(found) = find(rest, part) {
        let before = rest.get(..found)?;
        total = total.checked_add(u64::try_from(before.len()).ok()?)?;
        total = total.checked_add(u64::try_from(by.len()).ok()?)?;
        rest = rest.get(found.checked_add(part.len())?..)?;
    }
    total.checked_add(u64::try_from(rest.len()).ok()?)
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
