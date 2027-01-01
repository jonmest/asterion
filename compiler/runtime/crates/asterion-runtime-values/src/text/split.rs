//! Splitting text, its lines, and joining an array of texts.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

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
        return split_byte(text, base::bytes(text), *byte);
    }
    split_text(text, base::as_str(separator))
}

/// An array of only the text itself.
fn one_piece(text: u64, bytes: &[u8]) -> u64 {
    let piece = if bytes.is_empty() {
        base::from_bytes(bytes)
    } else {
        base::shared(text)
    };
    let mut array = make::object_array_length(1);
    put_piece(&mut array, 0, piece);
    array.done()
}

/// The pieces of text between the copies of a part of more than one byte.
fn split_text(text: u64, separator: &str) -> u64 {
    let source = base::as_str(text);
    if source.len() > base::SHORT_FIND {
        let mut parts = source.split(separator);
        let first = parts.next().unwrap_or_default();
        let Some(second) = parts.next() else {
            return one_piece(text, source.as_bytes());
        };
        let mut array = Own::with_room(16, 0, Kind::Objects);
        array = add_piece(array, 0, base::from_bytes(first.as_bytes()));
        array = add_piece(array, 1, base::from_bytes(second.as_bytes()));
        let mut count = 2u64;
        for piece in parts {
            array = add_piece(array, count, base::from_bytes(piece.as_bytes()));
            count = count.saturating_add(1);
        }
        array.set_length(count);
        return array.done();
    }
    let mut count = 0u64;
    let mut from = 0usize;
    while let Some(found) = base::find(source.get(from..).unwrap_or_default(), separator) {
        count = count.saturating_add(1);
        from = from.saturating_add(found).saturating_add(separator.len());
    }
    if count == 0 {
        return one_piece(text, source.as_bytes());
    }
    let mut array = make::object_array_length(count.saturating_add(1));
    let mut start = 0usize;
    let mut position = 0u32;
    while let Some(found) = base::find(source.get(start..).unwrap_or_default(), separator) {
        let at = start.saturating_add(found);
        put_piece(
            &mut array,
            position,
            base::from_bytes(source.get(start..at).unwrap_or_default().as_bytes()),
        );
        position = position.saturating_add(1);
        start = at.saturating_add(separator.len());
    }
    put_piece(
        &mut array,
        position,
        base::from_bytes(source.get(start..).unwrap_or_default().as_bytes()),
    );
    array.done()
}

/// The pieces of text between the copies of one byte.
fn split_byte(whole: u64, text: &[u8], separator: u8) -> u64 {
    if text.len() <= base::SHORT_FIND {
        let Some(first) = base::find_byte(text, separator) else {
            return one_piece(whole, text);
        };
        let room = u64::try_from(text.len().min(16)).unwrap_or(16);
        let mut array = Own::with_room(room, 0, Kind::Objects);
        let mut count = 0u64;
        let mut start = 0usize;
        let mut offset = Some(first);
        while let Some(found) = offset {
            let at = start.saturating_add(found);
            let piece = base::from_bytes(text.get(start..at).unwrap_or_default());
            array = add_piece(array, count, piece);
            count = count.saturating_add(1);
            start = at.saturating_add(1);
            offset = base::find_byte(text.get(start..).unwrap_or_default(), separator);
        }
        let piece = base::from_bytes(text.get(start..).unwrap_or_default());
        array = add_piece(array, count, piece);
        count = count.saturating_add(1);
        array.set_length(count);
        return array.done();
    }
    let count = base::count_byte(text, separator);
    if count == 0 {
        return one_piece(whole, text);
    }
    let mut array = make::object_array_length(count.saturating_add(1));
    let mut start = 0usize;
    let mut position = 0u32;
    while let Some(offset) = base::find_byte(text.get(start..).unwrap_or_default(), separator) {
        let at = start.saturating_add(offset);
        let piece = text.get(start..at).unwrap_or_default();
        put_piece(&mut array, position, base::from_bytes(piece));
        position = position.saturating_add(1);
        start = at.saturating_add(1);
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
    let mut buffer = [0u8; 4];
    for (position, character) in (0..).zip(characters.chars()) {
        let encoded = character.encode_utf8(&mut buffer);
        put_piece(&mut array, position, base::from_bytes(encoded.as_bytes()));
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
    around(text, base::rfind(source, part), part.len())
}

/// The two pieces around a separator at a place, or only the text if there is none.
fn around(text: u64, found: Option<usize>, length: usize) -> u64 {
    let source = base::as_str(text);
    if let Some(at) = found
        && let Some(after_at) = at.checked_add(length)
        && let Some(before) = source.get(..at)
        && let Some(after) = source.get(after_at..)
    {
        let mut array = make::object_array_length(2);
        put_piece(&mut array, 0, base::from_bytes(before.as_bytes()));
        put_piece(&mut array, 1, base::from_bytes(after.as_bytes()));
        return array.done();
    }
    let mut array = make::object_array_length(1);
    put_piece(&mut array, 0, base::shared(text));
    array.done()
}

/// The lines of the text, each ending with `\n` or `\r\n`.
#[must_use]
pub fn lines(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let Some(first) = base::find_byte(bytes, b'\n') else {
        if bytes.is_empty() {
            return make::object_array_length(0).done();
        }
        return one_piece(text, bytes);
    };
    let rest = bytes.get(first.saturating_add(1)..).unwrap_or_default();
    let mut count = 1u64.saturating_add(base::count_byte(rest, b'\n'));
    if bytes.last() != Some(&b'\n') {
        count = count.saturating_add(1);
    }
    let mut array = make::object_array_length(count);
    let mut start = 0usize;
    let mut position = 0u32;
    while let Some(offset) = base::find_byte(bytes.get(start..).unwrap_or_default(), b'\n') {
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
    let bytes = base::bytes(text);
    if !bytes.is_ascii() {
        let room = u64::try_from(bytes.len().min(16)).unwrap_or(16);
        let mut array = Own::with_room(room, 0, Kind::Objects);
        let mut count = 0u64;
        for piece in base::as_str(text).split_whitespace() {
            array = add_piece(array, count, base::new(piece));
            count = count.saturating_add(1);
        }
        array.set_length(count);
        return array.done();
    }
    let room = u64::try_from(bytes.len().min(16)).unwrap_or(16);
    let mut array = Own::with_room(room, 0, Kind::Objects);
    let mut count = 0u64;
    let mut start = None;
    for (at, &byte) in bytes.iter().enumerate() {
        if word_space(byte) {
            if let Some(begin) = start.take() {
                let piece = base::from_bytes(bytes.get(begin..at).unwrap_or_default());
                array = add_piece(array, count, piece);
                count = count.saturating_add(1);
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(begin) = start {
        let piece = base::from_bytes(bytes.get(begin..).unwrap_or_default());
        array = add_piece(array, count, piece);
        count = count.saturating_add(1);
    }
    array.set_length(count);
    array.done()
}

/// Adds a piece to an array that has room for `length` pieces, and grows the array if it has none.
fn add_piece(array: Own, length: u64, piece: u64) -> Own {
    let mut array = if length < array.room() {
        array
    } else {
        let room = array
            .room()
            .saturating_mul(2)
            .max(4)
            .min(objects::MOST_ELEMENTS);
        let mut grown = Own::with_room(room, 0, Kind::Objects);
        grown.copy_from(0, array.array(), 0, length);
        objects::release(array.done());
        grown
    };
    array.set(length, piece);
    array
}

/// Whether an ASCII byte is white space, as Unicode calls it.
fn word_space(byte: u8) -> bool {
    byte == b' ' || (b'\t'..=b'\r').contains(&byte)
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
        for separator in [",", "::"] {
            let text = base::new("abc");
            let sep = base::new(separator);
            let pieces = split(text, sep);
            assert_eq!(strings(pieces), ["abc"]);
            assert_eq!(arrays::element(pieces, 0), text);
            for object in [text, sep, pieces] {
                objects::release(object);
            }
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
        let text = base::new("one line");
        let array = lines(text);
        assert_eq!(arrays::element(array, 0), text);
        for object in [text, array] {
            objects::release(object);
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
