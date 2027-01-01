//! Ordering and hashing of texts by their bytes.

use std::cmp::Ordering;

use crate::maps::hashes;
use crate::orders::sorting;
use crate::text;

use super::compares::{Compares, Direction, Keyed};

/// Texts, by their bytes, which is the order of their characters (TYP-49).
pub(super) struct Texts;

impl Compares for Texts {
    fn hash(&mut self, value: u64) -> u64 {
        hashes::text(text::bytes(value))
    }

    fn is_same(&mut self, left: u64, right: u64) -> bool {
        left == right || text::bytes(left) == text::bytes(right)
    }

    // Eight bytes mostly decide, and are at hand. Keys often begin alike, as `user:1` and `user:2` do, so
    // they are the first ones after what all have in common.
    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        let Some(first) = keys.first().map(|first| text::bytes(first.key)) else {
            return;
        };
        let common = keys.iter().fold(first.len(), |common, key| {
            let pairs = first.iter().zip(text::bytes(key.key)).take(common);
            pairs.take_while(|(one, other)| one == other).count()
        });
        let mut all: Vec<(u64, Keyed)> = keys
            .iter()
            .map(|key| {
                let rest = text::bytes(key.key).get(common..).unwrap_or_default();
                (beginning(rest), *key)
            })
            .collect();
        all.sort_unstable_by(|(one, left), (other, right)| {
            let order = one.cmp(other);
            order.then_with(|| text::bytes(left.key).cmp(text::bytes(right.key)))
        });
        for (slot, (_, key)) in keys.iter_mut().zip(all) {
            *slot = key;
        }
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        text::bytes(left).cmp(text::bytes(right))
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        if words.len() < PREFIX_FEW {
            return sorting::sort_default(self, words, direction);
        }
        let places = sorted_text_places(words, direction);
        let mut sorted = Vec::with_capacity(places.len());
        for place in places {
            let word = usize::try_from(place)
                .ok()
                .and_then(|at| words.get(at))
                .copied()
                .unwrap_or(0);
            sorted.push(word);
        }
        words.copy_from_slice(&sorted);
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        if places.len() < PREFIX_FEW || keys.len() != places.len() {
            return sorting::places_default(self, keys, places, direction);
        }
        for (slot, place) in places.iter_mut().zip(sorted_text_places(keys, direction)) {
            *slot = place;
        }
    }
}

/// Fewer texts than this are sorted as they are, without a prefix key for each.
const PREFIX_FEW: usize = 32;

/// The places of texts in the order of their bytes, and with equal texts the order of their places.
fn sorted_text_places(words: &[u64], direction: Direction) -> Vec<u64> {
    let common = common_start(words);
    let mut all: Vec<(u64, u64)> = words
        .iter()
        .enumerate()
        .map(|(at, word)| {
            let rest = text::bytes(*word).get(common..).unwrap_or_default();
            (beginning(rest), u64::try_from(at).unwrap_or(0))
        })
        .collect();
    all.sort_unstable_by(|(one_prefix, one_place), (other_prefix, other_place)| {
        let one = text_at(words, *one_place);
        let other = text_at(words, *other_place);
        let order = match direction {
            Direction::Ascending => one_prefix.cmp(other_prefix).then_with(|| one.cmp(other)),
            Direction::Descending => other_prefix.cmp(one_prefix).then_with(|| other.cmp(one)),
        };
        order.then_with(|| one_place.cmp(other_place))
    });
    all.iter().map(|(_, place)| *place).collect()
}

/// How many bytes all these texts begin with.
fn common_start(words: &[u64]) -> usize {
    let Some(first) = words.first().map(|word| text::bytes(*word)) else {
        return 0;
    };
    words.iter().fold(first.len(), |common, word| {
        let pairs = first.iter().zip(text::bytes(*word)).take(common);
        pairs.take_while(|(one, other)| one == other).count()
    })
}

/// The bytes of the text at a place, or none if the place is not one.
fn text_at(words: &[u64], place: u64) -> &[u8] {
    usize::try_from(place)
        .ok()
        .and_then(|at| words.get(at))
        .map_or(&[], |word| text::bytes(*word))
}

/// The first eight bytes of a text as a number, which is not greater for a text that comes before.
fn beginning(bytes: &[u8]) -> u64 {
    let mut first = [0; 8];
    for (slot, byte) in first.iter_mut().zip(bytes) {
        *slot = *byte;
    }
    u64::from_be_bytes(first)
}
