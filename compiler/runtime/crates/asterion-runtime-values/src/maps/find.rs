//! Where a key is in the tree, or would be, and what is at a place.

use std::cmp::Ordering;

use asterion_abi::LENGTH;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};

use crate::maps::nodes::{BRANCH, KEYS, REST, ROOT};
use crate::maps::place::{Found, Place};
use crate::orders::{self, Compares, WithOrder};
use crate::{arrays, values};

/// The place of a key, or the one where it would be, or the stop signal of the function that compares.
/// `compare` and `how` are as for `with_order`.
#[must_use]
pub fn find(map: u64, key: u64, compare: u64, how: u64) -> Pair {
    let search = Search {
        root: objects::field(map, ROOT),
        key,
    };
    orders::with_order(compare, how, search)
}

pub(super) struct Search {
    pub(super) root: u64,
    pub(super) key: u64,
}

impl WithOrder for Search {
    type Result = Pair;

    fn with(self, order: &mut impl Compares) -> Pair {
        let mut node = self.root;
        let mut place = Place::default();
        while values::tag(node) == BRANCH {
            // The first key is never looked at: the child has all that is smaller, too.
            let found = search(objects::field(node, KEYS), 1, self.key, order);
            let child = if found.is_there {
                found.position
            } else {
                found.position.saturating_sub(1)
            };
            place = place.below(child);
            node = arrays::element(objects::field(node, REST), child);
        }
        let found = search(objects::field(node, KEYS), 0, self.key, order);
        if let Some(stopped) = order.stopped() {
            return stopped;
        }
        Pair {
            value: place.at(found).word(),
            status: 0,
        }
    }
}

/// Looks for a key in an array of keys, from a position on.
#[inline]
fn search(keys: u64, from: u64, key: u64, order: &mut impl Compares) -> Found {
    let count = usize::try_from(memory::read(keys, LENGTH)).unwrap_or(0);
    let words = values::field_words(keys, count);
    let (mut low, mut high) = (from, u64::try_from(count).unwrap_or(0));
    while low < high {
        let middle = low.midpoint(high);
        let Some(other) = usize::try_from(middle).ok().and_then(|at| words.get(at)) else {
            break;
        };
        match order.order(key, *other) {
            Ordering::Less => high = middle,
            Ordering::Greater => low = middle.saturating_add(1),
            Ordering::Equal => {
                return Found {
                    position: middle,
                    is_there: true,
                };
            }
        }
    }
    Found {
        position: low,
        is_there: false,
    }
}

/// The leaf that a place is in, which the map keeps. The way to a place of another map can end at a
/// branch, which is the answer then.
fn leaf_at(map: u64, place: Place) -> u64 {
    let mut node = objects::field(map, ROOT);
    let mut path = place.path();
    while values::tag(node) == BRANCH {
        let children = objects::field(node, REST);
        let (child, rest) = path.first();
        if child >= arrays::length(children) {
            break;
        }
        node = arrays::element(children, child);
        path = rest;
    }
    node
}

/// The value at a place where a key is. `objects` is 1 if values are objects.
#[must_use]
pub fn value(map: u64, place: u64, objects: u64) -> u64 {
    let place = Place::new(place);
    let values = objects::field(leaf_at(map, place), REST);
    let value = arrays::element(values, place.position());
    if objects != 0 {
        objects::retain(value);
    }
    value
}

/// The leaf that a place is in, or a branch for a place that this map does not have.
#[must_use]
pub fn leaf(map: u64, place: u64) -> u64 {
    let leaf = leaf_at(map, Place::new(place));
    objects::retain(leaf);
    leaf
}

/// The place of the first entry in the leaf after the one that a place is in, or 0 if that is the last
/// one.
#[must_use]
pub fn next_leaf(map: u64, place: u64) -> u64 {
    let mut node = objects::field(map, ROOT);
    let mut path = Place::new(place).path();
    let mut passed = Place::default();
    let mut next = 0;
    while values::tag(node) == BRANCH {
        let children = objects::field(node, REST);
        let (child, rest) = path.first();
        let after = child.saturating_add(1);
        if after < arrays::length(children) {
            let first = Found {
                position: 0,
                is_there: true,
            };
            next = passed.below(after).at(first).word();
        }
        passed = passed.below(child);
        node = arrays::element(children, child);
        path = rest;
    }
    next
}
