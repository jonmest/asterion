//! Splitting text, its lines, and joining an array of texts.

use asterion_runtime_objects::objects::Own;

use crate::arrays;
use crate::text::{base, make};

/// The pieces of the text between the separators, from the left.
#[must_use]
pub fn split(text: u64, separator: u64) -> u64 {
    let separator_bytes = base::bytes(separator);
    if separator_bytes.is_empty() {
        return split_characters(text);
    }
    if let [byte] = separator_bytes {
        return split_byte(base::bytes(text), *byte);
    }
    let pieces: Vec<&str> = base::as_str(text).split(base::as_str(separator)).collect();
    array_of(&pieces)
}

/// An array of new texts.
fn array_of(pieces: &[&str]) -> u64 {
    let mut array = make::object_array_length(u64::try_from(pieces.len()).unwrap_or(0));
    for (position, piece) in (0..).zip(pieces) {
        put_piece(&mut array, position, base::new(piece));
    }
    array.done()
}

/// The pieces of text between the copies of one byte.
fn split_byte(text: &[u8], separator: u8) -> u64 {
    let mut count = 0u64;
    for byte in text {
        if *byte == separator {
            count = count.saturating_add(1);
        }
    }
    let mut array = make::object_array_length(count.saturating_add(1));
    let mut start = 0usize;
    let mut position = 0u32;
    for (at, byte) in text.iter().enumerate() {
        if *byte == separator {
            let piece = text.get(start..at).unwrap_or_default();
            put_piece(&mut array, position, base::from_bytes(piece));
            position = position.saturating_add(1);
            start = at.saturating_add(1);
        }
    }
    let piece = text.get(start..).unwrap_or_default();
    put_piece(&mut array, position, base::from_bytes(piece));
    array.done()
}

/// The pieces of text, one for each Unicode scalar value.
fn split_characters(text: u64) -> u64 {
    let characters = base::as_str(text);
    let count = characters.chars().count();
    let mut array = make::object_array_length(u64::try_from(count).unwrap_or(0));
    for (position, character) in characters.chars().enumerate() {
        if let Ok(position) = u32::try_from(position) {
            put_piece(&mut array, position, base::new(&character.to_string()));
        }
    }
    array.done()
}

/// Puts a new reference into a new array at a position.
fn put_piece(array: &mut Own, position: u32, piece: u64) {
    array.set(u64::from(position), piece);
}

/// The two pieces around the first separator, or only the text if there is none.
#[must_use]
pub fn split_first(text: u64, separator: u64) -> u64 {
    let (source, part) = (base::as_str(text), base::as_str(separator));
    around(text, base::find(source, part), part.len())
}

/// The two pieces around the last separator, or only the text if there is none.
#[must_use]
pub fn split_last(text: u64, separator: u64) -> u64 {
    let (source, part) = (base::as_str(text), base::as_str(separator));
    around(text, source.rfind(part), part.len())
}

/// The two pieces around a separator at a place, or only the text if there is none.
fn around(text: u64, found: Option<usize>, length: usize) -> u64 {
    let source = base::as_str(text);
    let pieces = found.and_then(|at| {
        let after = source.get(at.checked_add(length)?..)?;
        Some([source.get(..at)?, after])
    });
    if let Some(pieces) = pieces {
        return array_of(&pieces);
    }
    let mut array = make::object_array_length(1);
    put_piece(&mut array, 0, base::shared(text));
    array.done()
}

/// The lines of the text, each ending with `\n` or `\r\n`.
#[must_use]
pub fn lines(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = line_count(bytes);
    let mut array = make::object_array_length(count);
    let mut start = 0usize;
    let mut position = 0u32;
    while let Some(offset) = bytes
        .get(start..)
        .and_then(|rest| rest.iter().position(|b| *b == b'\n'))
    {
        let at = start.saturating_add(offset);
        let piece = bytes.get(start..at).unwrap_or_default();
        let piece = piece.strip_suffix(b"\r").unwrap_or(piece);
        put_piece(&mut array, position, base::from_bytes(piece));
        position = position.saturating_add(1);
        start = at.saturating_add(1);
    }
    if start < bytes.len() {
        let piece = bytes.get(start..).unwrap_or_default();
        put_piece(&mut array, position, base::from_bytes(piece));
    }
    array.done()
}

/// The pieces of the text between spaces, tabs, and line ends, without empty ones.
#[must_use]
pub fn words(text: u64) -> u64 {
    let pieces: Vec<&str> = base::as_str(text).split_whitespace().collect();
    array_of(&pieces)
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
    let count = arrays::length(parts);
    if count == 1 {
        return Some(base::shared(arrays::element(parts, 0)));
    }
    if separator.is_empty() {
        let mut only = 0u64;
        let mut found = 0u64;
        let mut total = 0u64;
        for position in 0..count {
            let part = arrays::element(parts, position);
            let length = u64::try_from(base::bytes(part).len()).unwrap_or(0);
            if length > 0 {
                only = part;
                found = found.saturating_add(1);
                total = total.saturating_add(length);
            }
        }
        if found == 0 {
            if count > 0 {
                return Some(base::shared(arrays::element(parts, 0)));
            }
            return base::try_text(0);
        }
        if found == 1 {
            return Some(base::shared(only));
        }
        let object = base::try_text(total)?;
        let mut at = 0usize;
        for position in 0..count {
            let part = arrays::element(parts, position);
            let bytes = base::bytes(part);
            if !bytes.is_empty() {
                base::put(object, at, bytes);
                at = at.saturating_add(bytes.len());
            }
        }
        return Some(object);
    }
    let total = join_length(separator.len(), parts, count);
    let object = base::try_text(total)?;
    let mut at = 0usize;
    for position in 0..count {
        if position > 0 {
            base::put(object, at, separator);
            at = at.saturating_add(separator.len());
        }
        let part = arrays::element(parts, position);
        let bytes = base::bytes(part);
        base::put(object, at, bytes);
        at = at.saturating_add(bytes.len());
    }
    Some(object)
}

/// How many bytes joining these parts with this separator gives.
fn join_length(separator: usize, parts: u64, count: u64) -> u64 {
    let separator = u64::try_from(separator).unwrap_or(0);
    let gaps = count.saturating_sub(1);
    let mut total = separator.saturating_mul(gaps);
    for position in 0..count {
        let part = arrays::element(parts, position);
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
    use crate::arrays;
    use crate::text::{base, make};

    /// The texts of an array of objects, as Rust strings.
    fn strings(array: u64) -> Vec<String> {
        let length = memory::read(array, LENGTH);
        let count = u32::try_from(length).unwrap_or(0);
        let mut found = Vec::new();
        for position in 0..count {
            let part = arrays::element(array, u64::from(position));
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
        let (sep, one) = (base::new(", "), base::new("one"));
        let array = make::object_array(&[one]);
        assert_eq!(join_parts(sep, array), Some(one));
        for object in [sep, array, one] {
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
