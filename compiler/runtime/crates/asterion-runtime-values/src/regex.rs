//! Patterns of `std/text/regex` (PRG-51), on the crate `regex`.

use std::collections::BTreeMap;
use std::mem;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{PoisonError, RwLock};

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use regex::Regex;

use crate::{text, values};

/// How many compiled patterns are kept.
const KEPT: usize = 256;

/// A compiled pattern, and whether it was used since the last time that there were too many.
struct Compiled {
    regex: Regex,
    is_used: AtomicBool,
}

/// The patterns that the program used, by their text, for all threads. Compiling one takes some hundred
/// times as long as most matches.
static COMPILED: RwLock<BTreeMap<String, Compiled>> = RwLock::new(BTreeMap::new());

/// The compiled pattern. It is found again without compiling it, unless the program uses too many
/// others meanwhile.
fn compiled(pattern: &str) -> Result<Regex, regex::Error> {
    let kept = COMPILED.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = kept.get(pattern) {
        // Threads that only read the same word do not wait for each other.
        if !known.is_used.load(Ordering::Relaxed) {
            known.is_used.store(true, Ordering::Relaxed);
        }
        return Ok(known.regex.clone());
    }
    drop(kept);
    let regex = Regex::new(pattern)?;
    let mut kept = COMPILED.write().unwrap_or_else(PoisonError::into_inner);
    if kept.len() >= KEPT {
        kept.retain(|_, one| mem::take(one.is_used.get_mut()));
    }
    if kept.len() >= KEPT {
        kept.clear();
    }
    let new = Compiled {
        regex: regex.clone(),
        is_used: AtomicBool::new(false),
    };
    kept.insert(pattern.to_owned(), new);
    Ok(regex)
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
    match compiled(&pattern) {
        Ok(_) => text::new(""),
        Err(error) => text::new(&error.to_string()),
    }
}

/// Whether a part of a text fits a pattern.
#[must_use]
pub fn is_match(pattern: u64, source: u64) -> bool {
    let source = text::as_str(source);
    compiled(text::as_str(pattern)).is_ok_and(|regex| regex.is_match(source))
}

/// The matches of a pattern, `most` of them at most, as a pair of two arrays. The first has the places
/// where each group of each match begins and ends, in characters, or -1 twice for one that did not take
/// part. The second has for each match the text between it and the one before it, and then that of each
/// group, and at its end the text after the last match.
#[must_use]
pub fn matches(pattern: u64, source: u64, most: u64) -> u64 {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let mut found = Matches::new(text::as_str(source));
    let Ok(regex) = compiled(text::as_str(pattern)) else {
        return found.finish();
    };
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
    let names = compiled(&pattern).map(|regex| {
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
    fn patterns_in_use_stay_compiled_and_never_more_than_a_number_of_them() {
        let is_kept = |pattern: &str| COMPILED.read().unwrap().contains_key(pattern);
        for number in 0..KEPT * 3 {
            let pattern = format!("^a{{{number}}}$");
            let regex = compiled(&pattern).unwrap();
            assert!(regex.is_match(&"a".repeat(number)) && !regex.is_match("b"));
            assert!(is_kept(&pattern) && compiled("^often$").unwrap().is_match("often"));
            assert!(COMPILED.read().unwrap().len() <= KEPT);
        }
        assert!(is_kept("^often$") && !is_kept("^a{1}$"));
        assert!(compiled("(").is_err() && !is_kept("("));
        // More patterns than are kept, all of them in use.
        for _ in 0..3 {
            for number in 0..=KEPT {
                assert!(
                    compiled(&format!("{number}"))
                        .unwrap()
                        .is_match(&number.to_string())
                );
            }
        }
        assert!(COMPILED.read().unwrap().len() <= KEPT);
    }
}
