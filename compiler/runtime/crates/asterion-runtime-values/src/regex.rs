//! Patterns of `std/regex` (PRG-51), on the crate `regex`.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use regex::Regex;

use crate::{text, values};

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
    match Regex::new(&pattern) {
        Ok(_) => text::new(""),
        Err(error) => text::new(&error.to_string()),
    }
}

/// The character offsets of the matches of a pattern, as pairs in an array.
#[must_use]
pub fn find_all(pattern: u64, source: u64) -> u64 {
    let pattern = text::string(pattern);
    let source = text::string(source);
    let Ok(regex) = Regex::new(&pattern) else {
        return numbers(&[]);
    };
    let positions = character_positions(&source);
    let mut offsets = Vec::new();
    for found in regex.find_iter(&source) {
        offsets.push(at(&positions, found.start()));
        offsets.push(at(&positions, found.end()));
    }
    numbers(&offsets)
}

/// The character offsets of the capture groups of the first match, as pairs, or -1 for one that
/// did not match.
#[must_use]
pub fn capture(pattern: u64, source: u64) -> u64 {
    let pattern = text::string(pattern);
    let source = text::string(source);
    let Ok(regex) = Regex::new(&pattern) else {
        return numbers(&[]);
    };
    let positions = character_positions(&source);
    let Some(found) = regex.captures(&source) else {
        return numbers(&[]);
    };
    let mut offsets = Vec::new();
    for group in 0..regex.captures_len() {
        if let Some(matched) = found.get(group) {
            offsets.push(at(&positions, matched.start()));
            offsets.push(at(&positions, matched.end()));
        } else {
            offsets.push(-1);
            offsets.push(-1);
        }
    }
    numbers(&offsets)
}

/// The names of the capture groups after the whole match, in order, or empty text for one without
/// a name.
#[must_use]
pub fn group_names(pattern: u64) -> u64 {
    let pattern = text::string(pattern);
    let Ok(regex) = Regex::new(&pattern) else {
        return values::object_array(&[]);
    };
    let names: Vec<u64> = regex
        .capture_names()
        .skip(1)
        .map(|name| text::new(name.unwrap_or("")))
        .collect();
    values::object_array(&names)
}
