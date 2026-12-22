//! Splitting text, its lines, and joining an array of texts.

use asterion_abi::LENGTH;
use asterion_runtime_objects::{memory, objects};

use crate::text::{base, make};

/// The pieces of the text between the separators, from the left.
#[must_use]
pub fn split(text: u64, separator: u64) -> u64 {
    let separator_bytes = base::bytes(separator);
    if separator_bytes.is_empty() {
        return split_characters(text);
    }
    let text_bytes = base::bytes(text);
    if let [byte] = separator_bytes {
        return split_byte(text_bytes, *byte);
    }
    let count = separator_count(text_bytes, separator_bytes);
    let array = make::object_array_length(count.saturating_add(1));
    let mut rest = text_bytes;
    let mut position = 0u32;
    while let Some(at) = base::find(rest, separator_bytes) {
        let before = rest.get(..at).unwrap_or_default();
        put_piece(array, position, base::from_bytes(before));
        position = position.saturating_add(1);
        rest = rest
            .get(at.saturating_add(separator_bytes.len())..)
            .unwrap_or_default();
    }
    put_piece(array, position, base::from_bytes(rest));
    array
}

/// The pieces of text between the copies of one byte.
fn split_byte(text: &[u8], separator: u8) -> u64 {
    let mut count = 0u64;
    for byte in text {
        if *byte == separator {
            count = count.saturating_add(1);
        }
    }
    let array = make::object_array_length(count.saturating_add(1));
    let mut start = 0usize;
    let mut position = 0u32;
    for (at, byte) in text.iter().enumerate() {
        if *byte == separator {
            let piece = text.get(start..at).unwrap_or_default();
            put_piece(array, position, base::from_bytes(piece));
            position = position.saturating_add(1);
            start = at.saturating_add(1);
        }
    }
    let piece = text.get(start..).unwrap_or_default();
    put_piece(array, position, base::from_bytes(piece));
    array
}

/// How many times `separator` appears in `text`, which is not empty.
fn separator_count(text: &[u8], separator: &[u8]) -> u64 {
    let mut rest = text;
    let mut count = 0u64;
    while let Some(at) = base::find(rest, separator) {
        count = count.saturating_add(1);
        rest = rest
            .get(at.saturating_add(separator.len())..)
            .unwrap_or_default();
    }
    count
}

/// The pieces of text, one for each Unicode scalar value.
fn split_characters(text: u64) -> u64 {
    let characters = base::as_str(text);
    let count = characters.chars().count();
    let array = make::object_array_length(u64::try_from(count).unwrap_or(0));
    for (position, character) in characters.chars().enumerate() {
        if let Ok(position) = u32::try_from(position) {
            put_piece(array, position, base::new(&character.to_string()));
        }
    }
    array
}

/// Puts a new reference into a new array at a position.
fn put_piece(array: u64, position: u32, piece: u64) {
    memory::write(array, objects::field_offset(position), piece);
}

/// The two pieces around the first separator, or only the text if there is none.
#[must_use]
pub fn split_first(text: u64, separator: u64) -> u64 {
    let separator_bytes = base::bytes(separator);
    let text_bytes = base::bytes(text);
    if let Some(at) = base::find(text_bytes, separator_bytes) {
        let array = make::object_array_length(2);
        let before = text_bytes.get(..at).unwrap_or_default();
        let rest = text_bytes
            .get(at.saturating_add(separator_bytes.len())..)
            .unwrap_or_default();
        put_piece(array, 0, base::from_bytes(before));
        put_piece(array, 1, base::from_bytes(rest));
        array
    } else {
        let array = make::object_array_length(1);
        put_piece(array, 0, base::shared(text));
        array
    }
}

/// The lines of the text, each ending with `\n` or `\r\n`.
#[must_use]
pub fn lines(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = line_count(bytes);
    let array = make::object_array_length(count);
    let mut start = 0usize;
    let mut position = 0u32;
    while let Some(offset) = bytes
        .get(start..)
        .and_then(|rest| rest.iter().position(|b| *b == b'\n'))
    {
        let at = start.saturating_add(offset);
        let piece = bytes.get(start..at).unwrap_or_default();
        let piece = piece.strip_suffix(b"\r").unwrap_or(piece);
        put_piece(array, position, base::from_bytes(piece));
        position = position.saturating_add(1);
        start = at.saturating_add(1);
    }
    if start < bytes.len() {
        let piece = bytes.get(start..).unwrap_or_default();
        put_piece(array, position, base::from_bytes(piece));
    }
    array
}

/// The pieces of the text between spaces, tabs, and line ends, without empty ones.
#[must_use]
pub fn words(text: u64) -> u64 {
    let found = || {
        let pieces = base::bytes(text).split(|byte| b" \t\n\r".contains(byte));
        pieces.filter(|piece| !piece.is_empty())
    };
    let count = u64::try_from(found().count()).unwrap_or(0);
    let array = make::object_array_length(count);
    for (position, piece) in (0..).zip(found()) {
        put_piece(array, position, base::from_bytes(piece));
    }
    array
}

/// How many lines the text has.
fn line_count(bytes: &[u8]) -> u64 {
    let mut count = 0u64;
    for byte in bytes {
        if *byte == b'\n' {
            count = count.saturating_add(1);
        }
    }
    if !bytes.is_empty() && bytes.last() != Some(&b'\n') {
        count = count.saturating_add(1);
    }
    count
}

/// The texts of an array with a separator between them, or `None` if the text cannot be that long.
#[must_use]
pub fn join_parts(separator: u64, parts: u64) -> Option<u64> {
    let separator = base::bytes(separator);
    let length = memory::read(parts, LENGTH);
    let count = u32::try_from(length).unwrap_or(0);
    let total = join_length(separator.len(), parts, count);
    let object = base::try_text(total)?;
    let mut at = 0usize;
    for position in 0..count {
        if position > 0 {
            base::put(object, at, separator);
            at = at.saturating_add(separator.len());
        }
        let part = memory::read(parts, objects::field_offset(position));
        let bytes = base::bytes(part);
        base::put(object, at, bytes);
        at = at.saturating_add(bytes.len());
    }
    Some(object)
}

/// How many bytes joining these parts with this separator gives.
fn join_length(separator: usize, parts: u64, count: u32) -> u64 {
    let separator = u64::try_from(separator).unwrap_or(0);
    let gaps = u64::from(count.saturating_sub(1));
    let mut total = separator.saturating_mul(gaps);
    for position in 0..count {
        let part = memory::read(parts, objects::field_offset(position));
        let length = u64::try_from(base::bytes(part).len()).unwrap_or(0);
        total = total.saturating_add(length);
    }
    total
}

#[cfg(test)]
mod tests {
    use asterion_abi::LENGTH;
    use asterion_runtime_objects::objects;

    use super::{join_parts, lines, split, split_first, words};
    use crate::text::{base, make};

    /// The texts of an array of objects, as Rust strings.
    fn strings(array: u64) -> Vec<String> {
        let length = memory::read(array, LENGTH);
        let count = u32::try_from(length).unwrap_or(0);
        let mut found = Vec::new();
        for position in 0..count {
            let part = memory::read(array, objects::field_offset(position));
            found.push(base::string(part));
        }
        found
    }

    use asterion_runtime_objects::memory;

    // [TYP-49]
    #[test]
    fn text_splits_on_a_separator_from_the_left() {
        let (text, comma) = (base::new("a,b,,c"), base::new(","));
        let pieces = split(text, comma);
        assert_eq!(strings(pieces), ["a", "b", "", "c"]);
        for object in [text, comma, pieces] {
            objects::release(object);
        }
        let (text, empty) = (base::new("😀a"), base::new(""));
        let pieces = split(text, empty);
        assert_eq!(strings(pieces), ["😀", "a"]);
        for object in [text, empty, pieces] {
            objects::release(object);
        }
    }

    // [TYP-62]
    #[test]
    fn words_are_what_is_between_spaces() {
        for (text, expected) in [
            ("  a  bé\t\r\nc ", &["a", "bé", "c"][..]),
            ("one", &["one"]),
            ("", &[]),
            (" \n", &[]),
        ] {
            let text = base::new(text);
            let pieces = words(text);
            assert_eq!(strings(pieces), expected);
            objects::release(text);
            objects::release(pieces);
        }
    }

    // [TYP-49]
    #[test]
    fn split_first_gives_two_pieces_or_the_whole_text() {
        let (text, sep) = (base::new("key=value=more"), base::new("="));
        let pieces = split_first(text, sep);
        assert_eq!(strings(pieces), ["key", "value=more"]);
        for object in [text, sep, pieces] {
            objects::release(object);
        }
        let (text, sep) = (base::new("key"), base::new("="));
        let pieces = split_first(text, sep);
        assert_eq!(strings(pieces), ["key"]);
        for object in [text, sep, pieces] {
            objects::release(object);
        }
    }

    // [TYP-49]
    #[test]
    fn lines_remove_line_ends_but_keep_other_characters() {
        for (input, expected) in [
            ("a\nb\r\nc\n", vec!["a", "b", "c"]),
            ("", vec![]),
            ("a", vec!["a"]),
            ("a\r", vec!["a\r"]),
            ("\n\n", vec!["", ""]),
        ] {
            let text = base::new(input);
            let array = lines(text);
            assert_eq!(strings(array), expected);
            for object in [text, array] {
                objects::release(object);
            }
        }
    }

    // [TYP-49]
    #[test]
    fn joining_parts_puts_the_separator_between_them() {
        let (sep, first, second) = (base::new(", "), base::new("a"), base::new("b"));
        let array = make::object_array(&[first, second]);
        let joined = join_parts(sep, array).unwrap_or_else(|| base::new("too long"));
        assert_eq!(base::string(joined), "a, b");
        for object in [sep, array, joined] {
            objects::release(object);
        }
        let sep = base::new(", ");
        let array = make::object_array(&[]);
        let joined = join_parts(sep, array).unwrap_or_else(|| base::new("too long"));
        assert_eq!(base::string(joined), "");
        for object in [sep, array, joined] {
            objects::release(object);
        }
    }
}
