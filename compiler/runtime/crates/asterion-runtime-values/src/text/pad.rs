//! Repeating text, and padding it with a character.

use crate::text::base;

/// The side on which padding is added.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// The start.
    Start,
    /// The end.
    End,
}

/// The text repeated `count` times, or `None` if it would be too long.
#[must_use]
pub fn repeat(text: u64, count: u64) -> Option<u64> {
    let bytes = base::bytes(text);
    let length = u64::try_from(bytes.len()).unwrap_or(0);
    let total = length.saturating_mul(count);
    if !base::fits(total) {
        return None;
    }
    if bytes.is_empty() || count == 0 {
        return Some(base::from_bytes(&[]));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let mut repeated = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    for _ in 0..count {
        repeated.extend_from_slice(bytes);
    }
    Some(base::from_bytes(&repeated))
}

/// The text with `fill` added at the start until it has `count` characters, or `None` if it would
/// be too long.
#[must_use]
pub fn pad_start(text: u64, count: u64, fill: u64) -> Option<u64> {
    pad(text, count, fill, Side::Start)
}

/// The text with `fill` added at the end until it has `count` characters, or `None` if it would be
/// too long.
#[must_use]
pub fn pad_end(text: u64, count: u64, fill: u64) -> Option<u64> {
    pad(text, count, fill, Side::End)
}

fn pad(text: u64, count: u64, fill: u64, side: Side) -> Option<u64> {
    let bytes = base::bytes(text);
    let length = u64::try_from(base::as_str(text).chars().count()).unwrap_or(u64::MAX);
    if length >= count {
        return Some(base::from_bytes(bytes));
    }
    let missing = count - length;
    let fill = base::character(fill).to_string();
    let fill = fill.as_bytes();
    let per = u64::try_from(fill.len()).unwrap_or(0);
    let extra = per.saturating_mul(missing);
    let total = u64::try_from(bytes.len())
        .unwrap_or(0)
        .saturating_add(extra);
    if !base::fits(total) {
        return None;
    }
    let missing = usize::try_from(missing).unwrap_or(usize::MAX);
    let mut padded = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    append_padding(&mut padded, bytes, fill, missing, side);
    Some(base::from_bytes(&padded))
}

/// Writes the text and the fill characters into `padded` in their order.
fn append_padding(padded: &mut Vec<u8>, text: &[u8], fill: &[u8], count: usize, side: Side) {
    match side {
        Side::Start => {
            for _ in 0..count {
                padded.extend_from_slice(fill);
            }
            padded.extend_from_slice(text);
        }
        Side::End => {
            padded.extend_from_slice(text);
            for _ in 0..count {
                padded.extend_from_slice(fill);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{pad_end, pad_start, repeat};
    use crate::text::base;

    // [TYP-49]
    #[test]
    fn repeat_puts_the_text_after_itself() {
        for (input, count, expected) in [
            ("ab", 3, "ababab"),
            ("ab", 0, ""),
            ("", 5, ""),
            ("😀", 2, "😀😀"),
        ] {
            let text = base::new(input);
            let repeated = repeat(text, count).unwrap_or_else(|| base::new("too long"));
            assert_eq!(base::string(repeated), expected);
            for object in [text, repeated] {
                objects::release(object);
            }
        }
    }

    // [TYP-62]
    #[test]
    fn padding_counts_characters_and_can_change_nothing() {
        let (text, zero, big) = (base::new("😀a😀"), 48, 0xe9);
        for (fill, count, start, end) in [
            (zero, 4, "0😀a😀", "😀a😀0"),
            (big, 5, "éé😀a😀", "😀a😀éé"),
            (big, 3, "😀a😀", "😀a😀"),
            (big, 2, "😀a😀", "😀a😀"),
        ] {
            let started = pad_start(text, count, fill).unwrap_or_else(|| base::new("too long"));
            let ended = pad_end(text, count, fill).unwrap_or_else(|| base::new("too long"));
            assert_eq!(base::string(started), start);
            assert_eq!(base::string(ended), end);
            for object in [started, ended] {
                objects::release(object);
            }
        }
        objects::release(text);
    }

    // [TYP-62]
    #[test]
    fn text_that_would_be_too_long_is_not_made() {
        let text = base::new("ab");
        assert_eq!(repeat(text, 1 << 30), None);
        assert_eq!(pad_start(text, 1 << 30, 48), None);
        assert_eq!(pad_end(text, 1 << 30, 48), None);
        objects::release(text);
    }
}
