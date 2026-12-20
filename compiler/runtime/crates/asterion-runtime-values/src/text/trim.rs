//! Removing spaces, tabs, and line ends, and removing parts at the ends.

use crate::text::base;

/// Whether this byte is one of the spaces, tabs, and line ends that `trim` removes.
fn is_trimmed(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// The text without spaces, tabs, and line ends at the start.
#[must_use]
pub fn trim_start(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let skip = bytes.iter().take_while(|byte| is_trimmed(**byte)).count();
    if skip == 0 {
        return base::shared(text);
    }
    let trimmed = bytes.get(skip..).unwrap_or_default();
    base::from_bytes(trimmed)
}

/// The text without spaces, tabs, and line ends at the end.
#[must_use]
pub fn trim_end(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let skip = bytes
        .iter()
        .rev()
        .take_while(|byte| is_trimmed(**byte))
        .count();
    if skip == 0 {
        return base::shared(text);
    }
    let end = bytes.len().saturating_sub(skip);
    let trimmed = bytes.get(..end).unwrap_or_default();
    base::from_bytes(trimmed)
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

    use super::{trim_end, trim_start, without_end, without_start};
    use crate::text::base;

    // [TYP-49]
    #[test]
    fn trimming_removes_only_spaces_tabs_and_line_ends() {
        for (input, start, end) in [
            (" \t\r\n a \n\r\t ", "a \n\r\t ", " \t\r\n a"),
            ("\u{a0}a\u{2003}", "\u{a0}a\u{2003}", "\u{a0}a\u{2003}"),
            ("   ", "", ""),
        ] {
            let text = base::new(input);
            let started = trim_start(text);
            let ended = trim_end(text);
            assert_eq!(base::string(started), start);
            assert_eq!(base::string(ended), end);
            for object in [text, started, ended] {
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
