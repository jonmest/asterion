//! Removing white space, and removing parts at the ends.

use crate::text::base;

/// The text without white space at the start, which is what Unicode calls so.
#[must_use]
pub fn trim_start(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut start = 0usize;
    while let Some(byte) = bytes.get(start) {
        if byte.is_ascii_whitespace() {
            start = start.saturating_add(1);
        } else {
            break;
        }
    }
    if bytes.get(start).is_some_and(|byte| !byte.is_ascii()) {
        let rest = base::as_str(text).get(start..).unwrap_or_default();
        return trimmed(text, rest.trim_start());
    }
    part_of(text, bytes, start, bytes.len())
}

/// The text without white space at the end.
#[must_use]
pub fn trim_end(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut end = bytes.len();
    while end > 0
        && bytes
            .get(end - 1)
            .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        end = end.saturating_sub(1);
    }
    if end > 0 && bytes.get(end - 1).is_some_and(|byte| !byte.is_ascii()) {
        let start = base::as_str(text).get(..end).unwrap_or_default();
        return trimmed(text, start.trim_end());
    }
    part_of(text, bytes, 0, end)
}

/// The text without white space at both ends.
#[must_use]
pub fn trim(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut start = 0usize;
    while let Some(byte) = bytes.get(start) {
        if byte.is_ascii_whitespace() {
            start = start.saturating_add(1);
        } else {
            break;
        }
    }
    let mut end = bytes.len();
    while end > 0
        && bytes
            .get(end - 1)
            .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        end = end.saturating_sub(1);
    }
    let start = start.min(end);
    if bytes.get(start).is_some_and(|byte| !byte.is_ascii())
        || end > start && bytes.get(end - 1).is_some_and(|byte| !byte.is_ascii())
    {
        let part = base::as_str(text).get(start..end).unwrap_or_default();
        return trimmed(text, part.trim());
    }
    part_of(text, bytes, start, end)
}

/// A part of a text as a new one, or the text itself if the part is all of it.
fn trimmed(text: u64, part: &str) -> u64 {
    if part.len() == base::bytes(text).len() {
        base::shared(text)
    } else {
        base::from_bytes(part.as_bytes())
    }
}

/// The units from `start` to `end` of a text, or the text itself if they are all of it.
fn part_of(text: u64, bytes: &[u8], start: usize, end: usize) -> u64 {
    if start == 0 && end == bytes.len() {
        return base::shared(text);
    }
    let part = bytes.get(start..end).unwrap_or_default();
    base::from_bytes(part)
}

/// The text without its first units, as many as `start` has.
#[must_use]
pub fn without_start(text: u64, start: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = base::bytes(start).len();
    if count == 0 || bytes.is_empty() {
        return base::shared(text);
    }
    let rest = bytes.get(count..).unwrap_or_default();
    base::from_bytes(rest)
}

/// The text without its last units, as many as `end` has.
#[must_use]
pub fn without_end(text: u64, end: u64) -> u64 {
    let bytes = base::bytes(text);
    let count = base::bytes(end).len();
    let keep = bytes.len().saturating_sub(count);
    if keep == bytes.len() {
        return base::shared(text);
    }
    let rest = bytes.get(..keep).unwrap_or_default();
    base::from_bytes(rest)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{trim, trim_end, trim_start, without_end, without_start};
    use crate::text::base;

    // [TYP-92]
    #[test]
    fn trimming_removes_all_white_space_of_unicode() {
        for (input, both, start, end) in [
            (" \t\r\n a \n\r\t ", "a", "a \n\r\t ", " \t\r\n a"),
            ("\u{a0}a\u{2003}\u{85}", "a", "a\u{2003}\u{85}", "\u{a0}a"),
            (
                "\u{feff}a\u{200b}",
                "\u{feff}a\u{200b}",
                "\u{feff}a\u{200b}",
                "\u{feff}a\u{200b}",
            ),
            ("   ", "", "", ""),
        ] {
            let text = base::new(input);
            let all = trim(text);
            let started = trim_start(text);
            let ended = trim_end(text);
            assert_eq!(base::string(all), both);
            assert_eq!(base::string(started), start);
            assert_eq!(base::string(ended), end);
            for object in [text, all, started, ended] {
                objects::release(object);
            }
        }
    }

    // [TYP-62]
    #[test]
    fn parts_at_the_ends_are_removed_by_their_units() {
        let (text, start, end) = (base::new("a😀b"), base::new("a😀"), base::new("😀b"));
        let without = without_start(text, start);
        assert_eq!(base::string(without), "b");
        let without = without_end(text, end);
        assert_eq!(base::string(without), "a");
        for object in [text, start, end, without] {
            objects::release(object);
        }
    }
}
