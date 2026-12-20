//! Splitting text, its lines, and joining an array of texts.

use asterion_abi::LENGTH;
use asterion_runtime_objects::{memory, objects};

use crate::text::{base, make};

/// The pieces of the text between the separators, from the left.
#[must_use]
pub fn split(text: u64, separator: u64) -> u64 {
    let text = base::as_str(text);
    let separator = base::as_str(separator);
    let mut pieces = Vec::new();
    if separator.is_empty() {
        for character in text.chars() {
            pieces.push(base::new(&character.to_string()));
        }
    } else {
        let mut rest = text;
        while let Some(at) = base::find(rest.as_bytes(), separator.as_bytes()) {
            let before = rest.get(..at).unwrap_or_default();
            pieces.push(base::new(before));
            let after = rest
                .get(at.saturating_add(separator.len())..)
                .unwrap_or_default();
            rest = after;
        }
        pieces.push(base::new(rest));
    }
    make::object_array(&pieces)
}

/// The two pieces around the first separator, or only the text if there is none.
#[must_use]
pub fn split_first(text: u64, separator: u64) -> u64 {
    let text = base::as_str(text);
    let separator = base::as_str(separator);
    let pieces = match base::find(text.as_bytes(), separator.as_bytes()) {
        Some(at) => {
            let before = text.get(..at).unwrap_or_default();
            let after = text
                .get(at.saturating_add(separator.len())..)
                .unwrap_or_default();
            vec![base::new(before), base::new(after)]
        }
        None => vec![base::new(text)],
    };
    make::object_array(&pieces)
}

/// The lines of the text, each ending with `\n` or `\r\n`.
#[must_use]
pub fn lines(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut pieces: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
    let last = pieces.pop().unwrap_or_default();
    let mut lines = Vec::new();
    for piece in pieces {
        let piece = piece.strip_suffix(b"\r").unwrap_or(piece);
        lines.push(base::from_bytes(piece));
    }
    if !last.is_empty() {
        lines.push(base::from_bytes(last));
    }
    make::object_array(&lines)
}

/// The texts of an array with a separator between them.
/// `None` if the result would be too long.
#[must_use]
pub fn join_parts(separator: u64, parts: u64) -> Option<u64> {
    let separator = base::bytes(separator);
    let length = memory::read(parts, LENGTH);
    let count = u32::try_from(length).unwrap_or(0);
    let total = join_length(separator.len(), parts, count);
    if !base::fits(total) {
        return None;
    }
    let mut joined = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    for position in 0..count {
        if position > 0 {
            joined.extend_from_slice(separator);
        }
        let part = memory::read(parts, objects::field_offset(position));
        joined.extend_from_slice(base::bytes(part));
    }
    Some(base::from_bytes(&joined))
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

    use super::{join_parts, lines, split, split_first};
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
