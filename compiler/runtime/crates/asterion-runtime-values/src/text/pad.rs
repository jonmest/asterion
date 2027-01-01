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

/// The text repeated `count` times, or `None` if the text cannot be that long.
#[must_use]
pub fn repeat(text: u64, count: u64) -> Option<u64> {
    let bytes = base::bytes(text);
    let length = u64::try_from(bytes.len()).ok()?;
    let total = length.checked_mul(count)?;
    if bytes.is_empty() || count == 0 {
        return base::try_text(0);
    }
    if count == 1 {
        return Some(base::shared(text));
    }
    let object = base::try_text(total)?;
    let total = usize::try_from(total).ok()?;
    base::repeat_into(object, 0, bytes, total);
    Some(object)
}

/// The text with `fill` added at the start until it has `count` characters, or `None` if the text
/// cannot be that long.
#[must_use]
pub fn pad_start(text: u64, count: u64, fill: u64) -> Option<u64> {
    pad(text, count, fill, Side::Start)
}

/// The text with `fill` added at the end until it has `count` characters, or `None` if the text
/// cannot be that long.
#[must_use]
pub fn pad_end(text: u64, count: u64, fill: u64) -> Option<u64> {
    pad(text, count, fill, Side::End)
}

fn pad(text: u64, count: u64, fill: u64, side: Side) -> Option<u64> {
    let bytes = base::bytes(text);
    let length = if bytes.is_ascii() {
        u64::try_from(bytes.len()).ok()?
    } else {
        let count = bytes.iter().filter(|byte| (**byte & 0xc0) != 0x80).count();
        u64::try_from(count).ok()?
    };
    if length >= count {
        return Some(base::shared(text));
    }
    let missing = count.checked_sub(length)?;
    let mut buffer = [0u8; 4];
    let fill = base::character(fill).encode_utf8(&mut buffer);
    let fill = fill.as_bytes();
    let per = u64::try_from(fill.len()).ok()?;
    let extra = per.checked_mul(missing)?;
    let original = u64::try_from(bytes.len()).ok()?;
    let total = original.checked_add(extra)?;
    let original = usize::try_from(original).ok()?;
    let extra = usize::try_from(extra).ok()?;
    let object = base::try_text(total)?;
    match side {
        Side::Start => {
            base::repeat_into(object, 0, fill, extra);
            base::put(object, extra, bytes);
        }
        Side::End => {
            base::put(object, 0, bytes);
            base::repeat_into(object, original, fill, extra);
        }
    }
    Some(object)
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
        assert_eq!(repeat(text, 1 << 50), None);
        assert_eq!(pad_start(text, 1 << 50, 48), None);
        assert_eq!(pad_end(text, 1 << 50, 48), None);
        objects::release(text);
    }
}
