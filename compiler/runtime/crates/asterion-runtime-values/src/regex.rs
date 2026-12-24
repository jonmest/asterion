//! Patterns of `std/text/regex` (PRG-51), on the crate `regex`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;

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

/// Whether a part of a text fits a pattern.
#[must_use]
pub fn is_match(pattern: u64, source: u64) -> bool {
    let source = text::as_str(source);
    with_compiled(text::as_str(pattern), |regex| regex.is_match(source)).unwrap_or_default()
}

/// The matches of a pattern, `most` of them at most, as a pair of two arrays. The first has the places
/// where each group of each match begins and ends, in characters, or -1 twice for one that did not take
/// part. The second has for each match the text between it and the one before it, and then that of each
/// group, and at its end the text after the last match.
#[must_use]
pub fn matches(pattern: u64, source: u64, most: u64) -> u64 {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let mut found = Matches::new(text::as_str(source));
    let ended = with_compiled(text::as_str(pattern), |regex| {
        // Finding the groups takes longer, so a pattern without them is not asked for them.
        if regex.captures_len() == 1 {
            for one in regex.find_iter(found.source).take(most) {
                found.add([Some(one.range())].into_iter());
            }
        } else {
            for one in regex.captures_iter(found.source).take(most) {
                found.add(one.iter().map(|group| group.map(|group| group.range())));
            }
        }
    });
    if ended.is_err() {
        found = Matches::new(found.source);
    }
    found.finish()
}

/// The matches that were found so far.
struct Matches<'text> {
    source: &'text str,
    /// Where the last match ends, in bytes.
    end: usize,
    /// The same in characters.
    count: usize,
    places: Vec<i64>,
    pieces: Vec<u64>,
}

impl<'text> Matches<'text> {
    fn new(source: &'text str) -> Self {
        Self {
            source,
            end: 0,
            count: 0,
            places: Vec::new(),
            pieces: Vec::new(),
        }
    }

    /// Adds a match, by where its groups are in bytes. The first group is the whole match, and the others
    /// are inside of it.
    fn add(&mut self, mut groups: impl Iterator<Item = Option<Range<usize>>>) {
        let Some(whole) = groups.next().flatten() else {
            return;
        };
        self.pieces.push(self.piece(self.end..whole.start));
        let start = self.count + self.characters(self.end..whole.start);
        self.add_group(Some(whole.clone()), &whole, start);
        for group in groups {
            self.add_group(group, &whole, start);
        }
        self.end = whole.end;
        self.count = start + self.characters(whole);
    }

    /// Adds a group of the match `whole`, which begins after `start` characters.
    fn add_group(&mut self, group: Option<Range<usize>>, whole: &Range<usize>, start: usize) {
        let Some(group) = group else {
            self.places.extend([-1, -1]);
            self.pieces.push(text::new(""));
            return;
        };
        let from = start + self.characters(whole.start..group.start);
        let to = from + self.characters(group.clone());
        self.places
            .extend([from, to].map(|place| i64::try_from(place).unwrap_or(i64::MAX)));
        self.pieces.push(self.piece(group));
    }

    fn part(&self, range: Range<usize>) -> &'text str {
        self.source.get(range).unwrap_or_default()
    }

    fn piece(&self, range: Range<usize>) -> u64 {
        text::new(self.part(range))
    }

    fn characters(&self, range: Range<usize>) -> usize {
        self.part(range).chars().count()
    }

    fn finish(mut self) -> u64 {
        self.pieces.push(self.piece(self.end..self.source.len()));
        let pieces = values::object_array(&self.pieces);
        values::fields(0, &[numbers(&self.places), pieces], 0b11)
    }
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
