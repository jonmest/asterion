//! Patterns of `std/regex` (PRG-51), on the crate `regex`.

use std::cell::RefCell;
use std::collections::VecDeque;

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use regex::Regex;

use crate::{text, values};

/// How many compiled patterns a thread keeps.
const KEPT: usize = 16;

thread_local! {
    /// The patterns that this thread used last, the latest first. Compiling one takes far longer than
    /// most matches.
    static COMPILED: RefCell<VecDeque<(String, Regex)>> = const { RefCell::new(VecDeque::new()) };
}

/// Gives `body` the compiled pattern, which must not use another pattern meanwhile.
fn with_compiled<R>(pattern: &str, body: impl FnOnce(&Regex) -> R) -> Result<R, regex::Error> {
    COMPILED.with_borrow_mut(|kept| {
        let entry = match kept.iter().position(|(text, _)| text == pattern) {
            Some(place) => kept.remove(place),
            None => None,
        };
        let entry = match entry {
            Some(entry) => entry,
            None => (pattern.to_owned(), Regex::new(pattern)?),
        };
        let result = body(&entry.1);
        kept.truncate(KEPT - 1);
        kept.push_front(entry);
        Ok(result)
    })
}

/// The character position of each byte at a character boundary, and the number of characters.
fn character_positions(source: &str) -> Vec<usize> {
    let count = source.chars().count();
    let mut positions = vec![usize::MAX; source.len() + 1];
    for (position, (byte, _)) in source.char_indices().enumerate() {
        if let Some(slot) = positions.get_mut(byte) {
            *slot = position;
        }
    }
    if let Some(last) = positions.last_mut() {
        *last = count;
    }
    positions
}

/// The character index of a byte position of `source`, given its positions.
fn at(positions: &[usize], byte: usize) -> i64 {
    let found = positions.get(byte).copied().unwrap_or(usize::MAX);
    i64::try_from(found).unwrap_or(i64::MAX)
}

/// A new array of whole numbers.
fn numbers(values: &[i64]) -> u64 {
    let length = u64::try_from(values.len()).unwrap_or(u64::MAX);
    let array = objects::new_array(length, Kind::Numbers);
    let words = values::field_words_mut(array, values.len());
    for (word, value) in words.iter_mut().zip(values) {
        *word = u64::from_ne_bytes(value.to_ne_bytes());
    }
    array
}

/// Why a pattern is not valid, or empty text if it is.
#[must_use]
pub fn valid(pattern: u64) -> u64 {
    let pattern = text::string(pattern);
    match with_compiled(&pattern, |_| ()) {
        Ok(()) => text::new(""),
        Err(error) => text::new(&error.to_string()),
    }
}

/// The character offsets of the matches of a pattern, as pairs in an array.
#[must_use]
pub fn find_all(pattern: u64, source: u64) -> u64 {
    let pattern = text::string(pattern);
    let source = text::string(source);
    let offsets = with_compiled(&pattern, |regex| {
        let positions = character_positions(&source);
        let mut offsets = Vec::new();
        for found in regex.find_iter(&source) {
            offsets.push(at(&positions, found.start()));
            offsets.push(at(&positions, found.end()));
        }
        offsets
    });
    numbers(&offsets.unwrap_or_default())
}

/// The character offsets of the capture groups of the first match, as pairs, or -1 for one that
/// did not match.
#[must_use]
pub fn capture(pattern: u64, source: u64) -> u64 {
    let pattern = text::string(pattern);
    let source = text::string(source);
    let offsets = with_compiled(&pattern, |regex| {
        let Some(found) = regex.captures(&source) else {
            return Vec::new();
        };
        let positions = character_positions(&source);
        let mut offsets = Vec::new();
        for group in 0..regex.captures_len() {
            if let Some(matched) = found.get(group) {
                offsets.push(at(&positions, matched.start()));
                offsets.push(at(&positions, matched.end()));
            } else {
                offsets.extend([-1, -1]);
            }
        }
        offsets
    });
    numbers(&offsets.unwrap_or_default())
}

/// The names of the capture groups after the whole match, in order, or empty text for one without
/// a name.
#[must_use]
pub fn group_names(pattern: u64) -> u64 {
    let pattern = text::string(pattern);
    let names = with_compiled(&pattern, |regex| {
        let names = regex.capture_names().skip(1);
        names.map(|name| text::new(name.unwrap_or(""))).collect()
    });
    let names: Vec<u64> = names.unwrap_or_default();
    values::object_array(&names)
}

#[cfg(test)]
mod tests {
    use super::*;

    // [PRG-51]
    #[test]
    fn a_thread_keeps_the_patterns_that_it_used_last() {
        for number in 0..KEPT * 2 {
            let pattern = format!("^a{{{number}}}$");
            let is_match = with_compiled(&pattern, |regex| regex.is_match(&"a".repeat(number)));
            assert_eq!(is_match, Ok(true));
        }
        assert!(with_compiled("(", |_| ()).is_err());
        COMPILED.with_borrow(|kept| {
            assert_eq!(kept.len(), KEPT);
            let latest = format!("^a{{{}}}$", KEPT * 2 - 1);
            assert_eq!(kept.front().map(|(text, _)| text), Some(&latest));
        });
    }
}
