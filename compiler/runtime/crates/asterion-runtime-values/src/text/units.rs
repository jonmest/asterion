//! Text by the positions of its units, which are bytes of UTF-8 on this target, for the readers of the
//! formats in `std/encoding` (PRG-140). They cut text only beside characters below 128, whose byte is no
//! part of another character.

use crate::text::base;

/// What `unit` gives from the end on. No unit is that large.
const END: u64 = 0xffff_ffff;

/// The byte at `at`, or [`END`].
#[must_use]
pub fn unit(text: u64, at: u64) -> u64 {
    base::bytes(text)
        .get(position(at))
        .map_or(END, |byte| u64::from(*byte))
}

/// The text between two positions, of which the second one may be behind the end. Empty if they are
/// in the wrong order. JavaScript does the same.
#[must_use]
pub fn part(text: u64, from: u64, to: u64) -> u64 {
    let bytes = base::bytes(text);
    let range = position(from)..position(to).min(bytes.len());
    if range == (0..bytes.len()) {
        return base::shared(text);
    }
    base::from_bytes(bytes.get(range).unwrap_or_default())
}

/// The first position from `at` on whose byte is one of `marks` or below the space, or the end.
#[must_use]
pub fn until(text: u64, at: u64, marks: u64) -> u64 {
    let bytes = base::bytes(text);
    let from = position(at).min(bytes.len());
    let rest = bytes.get(from..).unwrap_or_default();
    // The usual numbers of marks have a loop of their own, which the processor does faster.
    let found = match base::bytes(marks) {
        [] => rest.iter().position(|byte| *byte < b' '),
        [first] => rest.iter().position(|byte| *byte < b' ' || *byte == *first),
        [first, second] => rest
            .iter()
            .position(|byte| *byte < b' ' || *byte == *first || *byte == *second),
        [first, second, third] => rest.iter().position(|byte| {
            *byte < b' ' || *byte == *first || *byte == *second || *byte == *third
        }),
        marks => {
            let mut low = 0u64;
            let mut high = 0u64;
            for &byte in marks {
                match byte {
                    0..=63 => low |= 1u64 << byte,
                    64..=127 => high |= 1u64 << (byte - 64),
                    _ => {}
                }
            }
            rest.iter().position(|byte| {
                *byte < b' '
                    || match *byte {
                        0..=63 => low >> byte & 1 != 0,
                        64..=127 => high >> (byte - 64) & 1 != 0,
                        _ => false,
                    }
            })
        }
    };
    let end = from.saturating_add(found.unwrap_or(rest.len()));
    u64::try_from(end).unwrap_or(u64::MAX)
}

/// Whether `other` stands at `at`.
#[must_use]
pub fn stands_at(text: u64, at: u64, other: u64) -> bool {
    let rest = base::bytes(text).get(position(at)..);
    rest.is_some_and(|rest| rest.starts_with(base::bytes(other)))
}

fn position(at: u64) -> usize {
    usize::try_from(at).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{END, part, stands_at, unit, until};
    use crate::text::{new, string};

    // [PRG-140]
    #[test]
    fn text_is_read_by_its_positions() {
        let text = new("a\u{e9}: \"b\"");
        let marks = new("\"\\");
        assert_eq!(unit(text, 0), 97);
        assert_eq!(unit(text, 99), END);
        assert_eq!(until(text, 0, marks), 5);
        assert_eq!(until(text, 9, marks), 8);
        let name = part(text, 0, 3);
        assert_eq!(string(name), "a\u{e9}");
        let wrong = part(text, 3, 1);
        assert_eq!(string(wrong), "");
        let rest = part(text, 5, 99);
        assert_eq!(string(rest), "\"b\"");
        assert!(stands_at(text, 0, name));
        assert!(!stands_at(text, 8, name));
        for made in [text, marks, name, wrong, rest] {
            objects::release(made);
        }
    }

    // [PRG-140]
    #[test]
    fn a_character_below_the_space_is_a_mark_as_well() {
        let text = new("ab\ncd");
        let marks = new(",;:");
        assert_eq!(until(text, 0, marks), 2);
        assert_eq!(until(text, 3, marks), 5);
        for made in [text, marks] {
            objects::release(made);
        }
    }
}
