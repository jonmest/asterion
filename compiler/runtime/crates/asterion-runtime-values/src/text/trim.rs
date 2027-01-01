//! Removing white space, and removing parts at the ends.

use crate::text::base;

/// The text without white space at the start, which is what Unicode calls so.
#[must_use]
pub fn trim_start(text: u64) -> u64 {
    trimmed(text, base::as_str(text).trim_start())
}

/// The text without white space at the end.
#[must_use]
pub fn trim_end(text: u64) -> u64 {
    trimmed(text, base::as_str(text).trim_end())
}

/// The text without white space at both ends.
#[must_use]
pub fn trim(text: u64) -> u64 {
    trimmed(text, base::as_str(text).trim())
}

/// A part of a text as a new one, or the text itself if the part is all of it.
fn trimmed(text: u64, part: &str) -> u64 {
    if part.len() == base::bytes(text).len() {
        base::shared(text)
    } else {
        base::new(part)
    }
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
