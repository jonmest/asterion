//! Patterns of `std/text/regex` (PRG-51), on the crate `regex`.

use std::collections::BTreeMap;
use std::mem;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};
use regex::{Regex, RegexBuilder};

use crate::{arrays, places, text, values};

/// How many compiled patterns are kept that have [`SMALL`] bytes at most, as nearly all have.
const KEPT: usize = 256;

/// How many larger ones are kept. One can have 10 MiB, which is the limit of the crate, though its text is
/// as short as `\w{300}`, and in a program that searches for others, somebody else has written it.
const KEPT_LARGE: usize = 16;

/// The most bytes of a small one.
const SMALL: usize = 1 << 20;

/// A compiled pattern, whether it was used since the last time that there were too many, and whether it
/// has more than [`SMALL`] bytes.
struct Compiled {
    regex: Arc<Regex>,
    is_used: AtomicBool,
    is_large: bool,
}

impl Compiled {
    fn new(pattern: &str) -> Result<Self, regex::Error> {
        let small = RegexBuilder::new(pattern).size_limit(SMALL).build();
        let (regex, is_large) = match small {
            Err(regex::Error::CompiledTooBig(_)) => (Regex::new(pattern)?, true),
            small => (small?, false),
        };
        Ok(Self {
            regex: Arc::new(regex),
            is_used: AtomicBool::new(false),
            is_large,
        })
    }
}

/// Makes room for `new` among the patterns that are large as it is, or small: those that nobody used for
/// long go first.
fn make_room(kept: &mut BTreeMap<String, Compiled>, new: &Compiled) {
    let most = if new.is_large { KEPT_LARGE } else { KEPT };
    let is_full = |kept: &BTreeMap<String, Compiled>| {
        let same = kept.values().filter(|one| one.is_large == new.is_large);
        same.count() >= most
    };
    if is_full(kept) {
        kept.retain(|_, one| one.is_large != new.is_large || mem::take(one.is_used.get_mut()));
    }
    if is_full(kept) {
        kept.retain(|_, one| one.is_large != new.is_large);
    }
}

/// The patterns that the program used, by their text, for all threads. Compiling one takes some hundred
/// times as long as most matches.
static COMPILED: RwLock<BTreeMap<String, Compiled>> = RwLock::new(BTreeMap::new());

/// The compiled pattern. It is found again without compiling it, unless the program uses too many
/// others meanwhile. All uses share one: a clone of a `Regex` has empty tables, which each match would
/// then fill anew.
fn compiled(pattern: &str) -> Result<Arc<Regex>, regex::Error> {
    let kept = COMPILED.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = kept.get(pattern) {
        // Threads that only read the same word do not wait for each other.
        if !known.is_used.load(Ordering::Relaxed) {
            known.is_used.store(true, Ordering::Relaxed);
        }
        return Ok(Arc::clone(&known.regex));
    }
    drop(kept);
    let new = Compiled::new(pattern)?;
    let regex = Arc::clone(&new.regex);
    let mut kept = COMPILED.write().unwrap_or_else(PoisonError::into_inner);
    make_room(&mut kept, &new);
    kept.insert(pattern.to_owned(), new);
    Ok(regex)
}

/// The empty text, shared by every use: it never changes, so it has no reference count.
fn empty_text() -> u64 {
    static EMPTY: OnceLock<u64> = OnceLock::new();
    *EMPTY.get_or_init(|| {
        let empty = text::new("");
        objects::make_static(empty);
        empty
    })
}

/// An empty array of objects, shared by every use like [`empty_text`].
fn empty_objects() -> u64 {
    static EMPTY: OnceLock<u64> = OnceLock::new();
    *EMPTY.get_or_init(|| {
        let empty = Own::new(0, Kind::Objects).done();
        objects::make_static(empty);
        empty
    })
}

/// A pattern that is one exact text, perhaps between `^` and `$`, so that it needs no automaton.
enum Exact<'pattern> {
    /// The text somewhere in the source.
    Anywhere(&'pattern str),
    /// The whole source, which is the text.
    Whole(&'pattern str),
}

/// Whether `character` means something in a pattern outside of a class.
fn is_pattern_sign(character: char) -> bool {
    matches!(
        character,
        '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
    )
}

/// Whether `text` is only characters that stand for themselves.
fn is_literal(text: &str) -> bool {
    text.chars()
        .all(|character| !character.is_control() && !is_pattern_sign(character))
}

/// The exact pattern that `pattern` is, if it is one.
fn exact(pattern: &str) -> Option<Exact<'_>> {
    if !pattern.is_empty() && is_literal(pattern) {
        return Some(Exact::Anywhere(pattern));
    }
    let inside = pattern.strip_prefix('^')?.strip_suffix('$')?;
    if inside.is_empty() || is_literal(inside) {
        return Some(Exact::Whole(inside));
    }
    None
}

/// A new array of whole numbers.
fn numbers(values: &[u64]) -> u64 {
    arrays::of_numbers(values.iter().copied())
}

/// Why a pattern is not valid, or empty text if it is.
#[must_use]
pub fn valid(pattern: u64) -> u64 {
    let pattern = text::as_str(pattern);
    if exact(pattern).is_some() {
        return empty_text();
    }
    match compiled(pattern) {
        Ok(_) => empty_text(),
        Err(error) => text::new(&error.to_string()),
    }
}

/// Whether a part of a text fits a pattern.
#[must_use]
pub fn is_match(pattern: u64, source: u64) -> bool {
    let source = text::as_str(source);
    let pattern = text::as_str(pattern);
    match exact(pattern) {
        Some(Exact::Anywhere(literal)) => text::find(source, literal).is_some(),
        Some(Exact::Whole(literal)) => source == literal,
        None => compiled(pattern).is_ok_and(|regex| regex.is_match(source)),
    }
}

/// The matches of a pattern, `most` of them at most, as a pair of two arrays. The first has the places
/// where each group of each match begins and ends, in characters, or -1 twice for one that did not take
/// part. The second has for each match the text between it and the one before it, and then that of each
/// group, and at its end the text after the last match. When `between` is false the texts between the
/// matches are empty, which is all that the callers that only want the matches need.
#[must_use]
pub fn matches(pattern: u64, source: u64, most: u64, between: bool) -> u64 {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let source_text = text::as_str(source);
    let pattern = text::as_str(pattern);
    if let Some(exact) = exact(pattern) {
        return exact_matches(exact, source, source_text, most, between);
    }
    let Ok(regex) = compiled(pattern) else {
        return Matches::new(source, source_text, between).finish();
    };
    let mut found = Matches::new(source, source_text, between);
    // Finding the groups takes longer, so a pattern without them is not asked for them.
    if regex.captures_len() == 1 {
        for one in regex.find_iter(source_text).take(most) {
            found.add_one(one.range());
        }
    } else {
        for one in regex.captures_iter(source_text).take(most) {
            found.add(one.iter().map(|group| group.map(|group| group.range())));
        }
    }
    found.finish()
}

/// The matches of a pattern that is one exact text, without an automaton.
fn exact_matches(
    exact: Exact<'_>,
    source: u64,
    source_text: &str,
    most: usize,
    between: bool,
) -> u64 {
    let mut found = Matches::new(source, source_text, between);
    if most == 0 {
        return found.finish();
    }
    match exact {
        Exact::Anywhere(literal) => {
            let mut at = 0usize;
            let mut taken = 0usize;
            while taken < most {
                let Some(rest) = source_text.get(at..) else {
                    break;
                };
                let Some(offset) = text::find(rest, literal) else {
                    break;
                };
                let Some(start) = at.checked_add(offset) else {
                    break;
                };
                let Some(end) = start.checked_add(literal.len()) else {
                    break;
                };
                found.add_one(start..end);
                at = end;
                taken = taken.saturating_add(1);
            }
        }
        Exact::Whole(literal) => {
            if source_text == literal {
                found.add_one(0..source_text.len());
            }
        }
    }
    found.finish()
}

/// The matches that were found so far.
struct Matches<'text> {
    source: &'text str,
    source_object: u64,
    /// Whether the source is all ASCII, so that bytes and characters count alike.
    is_ascii: bool,
    /// Whether the texts between matches are kept.
    with_between: bool,
    /// Where the last match ends, in bytes.
    end: usize,
    /// The same in characters.
    count: usize,
    places: Vec<u64>,
    pieces: Vec<u64>,
}

impl<'text> Matches<'text> {
    fn new(source_object: u64, source: &'text str, with_between: bool) -> Self {
        Self {
            source,
            source_object,
            is_ascii: source.is_ascii(),
            with_between,
            end: 0,
            count: 0,
            places: Vec::new(),
            pieces: Vec::new(),
        }
    }

    /// Adds a match with only its whole range.
    fn add_one(&mut self, whole: Range<usize>) {
        self.add([Some(whole)].into_iter());
    }

    /// Adds a match, by where its groups are in bytes. The first group is the whole match, and the others
    /// are inside of it.
    fn add(&mut self, mut groups: impl Iterator<Item = Option<Range<usize>>>) {
        let Some(whole) = groups.next().flatten() else {
            return;
        };
        let (whole_start, whole_end) = (whole.start, whole.end);
        let between = if self.with_between {
            self.piece(self.end..whole_start)
        } else {
            empty_text()
        };
        self.pieces.push(between);
        let start = self.count + self.characters(self.end..whole_start);
        let whole_characters = self.characters(whole_start..whole_end);
        self.push_group(Some(whole), start, start + whole_characters);
        for group in groups {
            match group {
                Some(group) => {
                    let from = start + self.characters(whole_start..group.start);
                    let to = from + self.characters(group.clone());
                    self.push_group(Some(group), from, to);
                }
                None => self.push_group(None, 0, 0),
            }
        }
        self.end = whole_end;
        self.count = start + whole_characters;
    }

    /// Adds a group of the match, with its places in characters and its text.
    fn push_group(&mut self, group: Option<Range<usize>>, from: usize, to: usize) {
        let Some(range) = group else {
            self.places.extend([(-1_i64).cast_unsigned(); 2]);
            self.pieces.push(empty_text());
            return;
        };
        self.places.extend(
            [from, to].map(|place| i64::try_from(place).unwrap_or(i64::MAX).cast_unsigned()),
        );
        self.pieces.push(self.piece(range));
    }

    fn part(&self, range: Range<usize>) -> &'text str {
        self.source.get(range).unwrap_or_default()
    }

    fn piece(&self, range: Range<usize>) -> u64 {
        if range.is_empty() {
            return empty_text();
        }
        if range.start == 0 && range.end == self.source.len() {
            objects::retain(self.source_object);
            return self.source_object;
        }
        let part = self.part(range);
        if part.is_empty() {
            empty_text()
        } else {
            text::new(part)
        }
    }

    fn characters(&self, range: Range<usize>) -> usize {
        if self.is_ascii {
            return range.end.saturating_sub(range.start);
        }
        let bytes = self.source.as_bytes().get(range).unwrap_or_default();
        bytes.iter().filter(|byte| (**byte & 0xc0) != 0x80).count()
    }

    fn finish(mut self) -> u64 {
        let tail = if self.with_between {
            self.piece(self.end..self.source.len())
        } else {
            empty_text()
        };
        self.pieces.push(tail);
        let places = if self.places.is_empty() {
            places::nothing()
        } else {
            numbers(&self.places)
        };
        let pieces = values::object_array(&self.pieces);
        values::fields(0, &[places, pieces], 0b11)
    }
}

/// The names of the capture groups after the whole match, in order, or empty text for one without
/// a name.
#[must_use]
pub fn group_names(pattern: u64) -> u64 {
    let pattern = text::as_str(pattern);
    if exact(pattern).is_some() {
        return empty_objects();
    }
    let Ok(regex) = compiled(pattern) else {
        return empty_objects();
    };
    let count = regex.captures_len().saturating_sub(1);
    if count == 0 {
        return empty_objects();
    }
    let Ok(count) = u64::try_from(count) else {
        return empty_objects();
    };
    let mut names = Own::new(count, Kind::Objects);
    for position in 0..count {
        names.set(position, empty_text());
    }
    for (position, name) in (0..).zip(regex.capture_names().skip(1)) {
        if position >= count {
            break;
        }
        if let Some(name) = name {
            names.set(position, text::new(name));
        }
    }
    names.done()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(pattern: &str, source: &str, most: u64) -> (Vec<i64>, Vec<String>) {
        output_with(pattern, source, most, true)
    }

    fn output_with(
        pattern: &str,
        source: &str,
        most: u64,
        between: bool,
    ) -> (Vec<i64>, Vec<String>) {
        let pattern_object = text::new(pattern);
        let source_object = text::new(source);
        let result = matches(pattern_object, source_object, most, between);
        let places_object = objects::field(result, 0);
        let pieces_object = objects::field(result, 1);
        let places = arrays::words(places_object)
            .iter()
            .map(|place| place.cast_signed())
            .collect();
        let pieces = (0..arrays::length(pieces_object))
            .map(|at| text::string(arrays::element(pieces_object, at)))
            .collect();
        objects::release(result);
        objects::release(pattern_object);
        objects::release(source_object);
        (places, pieces)
    }

    fn expected(regex: &Regex, source: &str, most: usize) -> (Vec<i64>, Vec<String>) {
        let groups = regex.captures_len();
        let (mut places, mut pieces) = (Vec::new(), Vec::new());
        let (mut end, mut count) = (0usize, 0usize);
        for found in regex.captures_iter(source).take(most) {
            let Some(whole) = found.get(0) else {
                continue;
            };
            let between = source.get(end..whole.start()).unwrap_or_default();
            pieces.push(between.to_owned());
            let start = count + between.chars().count();
            for group in 0..groups {
                match found.get(group) {
                    Some(group) => {
                        let before = source
                            .get(whole.start()..group.start())
                            .unwrap_or_default()
                            .chars()
                            .count();
                        let from = start + before;
                        let to = from + group.as_str().chars().count();
                        places.extend([
                            i64::try_from(from).unwrap_or(i64::MAX),
                            i64::try_from(to).unwrap_or(i64::MAX),
                        ]);
                        pieces.push(group.as_str().to_owned());
                    }
                    None => {
                        places.extend([-1, -1]);
                        pieces.push(String::new());
                    }
                }
            }
            end = whole.end();
            count = start + whole.as_str().chars().count();
        }
        pieces.push(source.get(end..).unwrap_or_default().to_owned());
        (places, pieces)
    }

    // [PRG-51]
    #[test]
    fn exact_and_compiled_patterns_give_the_same_matches_as_the_crate() {
        let patterns = [
            "a",
            "ab",
            "é😀",
            "^a$",
            "^ab$",
            "^$",
            "^é😀$",
            "(a)|b",
            "\\d+",
            ".*",
            "(?<word>[a-z]+)-(\\d+)?",
        ];
        let sources = [
            "",
            "a",
            "ab",
            "xaby",
            "é😀",
            "a\n",
            "\na",
            "é😀xé😀",
            "123",
            "abc-12",
        ];
        for pattern in patterns {
            let regex = Regex::new(pattern).unwrap();
            let pattern_object = text::new(pattern);
            let problem = valid(pattern_object);
            assert!(text::string(problem).is_empty(), "{pattern:?}");
            objects::release(problem);
            let names_object = group_names(pattern_object);
            let names: Vec<String> = (0..arrays::length(names_object))
                .map(|at| text::string(arrays::element(names_object, at)))
                .collect();
            let expected_names: Vec<String> = regex
                .capture_names()
                .skip(1)
                .map(|name| name.unwrap_or("").to_owned())
                .collect();
            assert_eq!(names, expected_names, "{pattern:?}");
            objects::release(names_object);
            for source in sources {
                let source_object = text::new(source);
                assert_eq!(
                    is_match(pattern_object, source_object),
                    regex.is_match(source),
                    "{pattern:?} on {source:?}"
                );
                objects::release(source_object);
                for most in [0_u64, 1, 2, 100] {
                    assert_eq!(
                        output(pattern, source, most),
                        expected(&regex, source, usize::try_from(most).unwrap()),
                        "{pattern:?} on {source:?}, {most} at most"
                    );
                }
            }
            objects::release(pattern_object);
        }
        let invalid = text::new("(");
        assert!(!text::string(valid(invalid)).is_empty());
        objects::release(invalid);
    }

    // [PRG-51]
    #[test]
    fn shared_empty_and_whole_texts_keep_their_counts_and_are_reused() {
        assert_eq!(empty_text(), empty_text());
        assert_eq!(empty_objects(), empty_objects());
        let pattern = text::new("^abc$");
        let source = text::new("abc");
        assert_eq!(is_match(pattern, source), true);
        let result = matches(pattern, source, 1, true);
        assert_eq!(objects::count(source), 2);
        assert_eq!(arrays::words(objects::field(result, 0)), &[0, 3]);
        objects::release(result);
        assert_eq!(objects::count(source), 1);
        let absent = text::new("zzz");
        let result = matches(absent, source, 1, true);
        assert_eq!(objects::count(source), 2);
        objects::release(result);
        assert_eq!(objects::count(source), 1);
        for object in [pattern, source, absent] {
            objects::release(object);
        }
    }

    // [PRG-51]
    #[test]
    fn exact_patterns_need_no_compiled_one_and_empty_names_are_shared() {
        let pattern = "literal-for-this-test";
        let pattern_object = text::new(pattern);
        let source = text::new("x literal-for-this-test y");
        let problem = valid(pattern_object);
        assert!(text::string(problem).is_empty());
        objects::release(problem);
        assert!(!COMPILED.read().unwrap().contains_key(pattern));
        assert!(is_match(pattern_object, source));
        assert!(!COMPILED.read().unwrap().contains_key(pattern));
        let result = matches(pattern_object, source, 1, true);
        objects::release(result);
        assert!(!COMPILED.read().unwrap().contains_key(pattern));
        let names = group_names(pattern_object);
        assert_eq!(names, empty_objects());
        objects::release(names);
        for object in [pattern_object, source] {
            objects::release(object);
        }
        let plus = text::new("a+");
        let names = group_names(plus);
        assert_eq!(names, empty_objects());
        objects::release(names);
        objects::release(plus);
        let groups = text::new("(a)(b)");
        let names = group_names(groups);
        assert_eq!(arrays::length(names), 2);
        for at in 0..2 {
            assert_eq!(arrays::element(names, at), empty_text());
        }
        objects::release(names);
        objects::release(groups);
    }

    // [PRG-51]
    #[test]
    fn matches_without_between_still_give_places_and_group_texts() {
        let pattern = "(?<yes>é)|(b)";
        let source = "xéy😀b";
        for most in [1u64, 2, 10] {
            let (with_places, with_pieces) = output_with(pattern, source, most, true);
            let (without_places, without_pieces) = output_with(pattern, source, most, false);
            assert_eq!(with_places, without_places);
            assert_eq!(with_pieces.len(), without_pieces.len());
            let step = 4;
            let groups = without_pieces
                .len()
                .saturating_sub(1)
                .checked_div(step)
                .unwrap_or(0);
            for index in 0..groups {
                let base = index * step;
                assert_eq!(without_pieces.get(base).map(String::as_str), Some(""));
                for group in 1..step {
                    assert_eq!(
                        without_pieces.get(base + group),
                        with_pieces.get(base + group)
                    );
                }
            }
            assert_eq!(without_pieces.last().map(String::as_str), Some(""));
        }
    }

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
        // Each use gets the same one, with the tables that the uses before it have filled.
        let (first, second) = (compiled("^often$").unwrap(), compiled("^often$").unwrap());
        assert!(Arc::ptr_eq(&first, &second));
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
        // Of large ones, only some are kept, and they take the place of no small one.
        let small = COMPILED.read().unwrap().len();
        for number in 0..KEPT_LARGE * 2 {
            let pattern = format!("\\w{{60}}x{number}");
            assert!(!compiled(&pattern).unwrap().is_match("word") && is_kept(&pattern));
            let kept = COMPILED.read().unwrap().len();
            assert!(kept > small && kept <= small + KEPT_LARGE);
        }
    }
}
