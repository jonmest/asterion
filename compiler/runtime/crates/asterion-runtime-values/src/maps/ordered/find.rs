//! Where a key is in the tree, or would be, and what is at a place.

use std::cmp::Ordering;

use asterion_abi::LENGTH;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};

use crate::maps::ordered::nodes::{BRANCH, KEYS, REST, ROOT};
use crate::maps::ordered::place::{Found, Place};
use crate::orders::{self, Compares, WithOrder};
use crate::{arrays, values};

/// The place of a key, or the one where it would be, or the stop signal of the function that compares.
/// `compare` and `how` are as for `with_order`.
#[must_use]
pub(crate) fn find(map: u64, key: u64, compare: u64, how: u64) -> Pair {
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
        let place = place_in(self.root, self.key, order);
        order.stopped().unwrap_or(Pair {
            value: place.word(),
            status: 0,
        })
    }
}

/// The place of a key in a tree. It means nothing if the function that compares stopped.
pub(super) fn place_in(root: u64, key: u64, order: &mut impl Compares) -> Place {
    let mut node = root;
    let mut place = Place::default();
    while values::tag(node) == BRANCH {
        // The first key is never looked at: the child has all that is smaller, too.
        let found = search(objects::field(node, KEYS), 1, key, order);
        let child = if found.is_there {
            found.position
        } else {
            found.position.saturating_sub(1)
        };
        place = place.below(child);
        node = arrays::element(objects::field(node, REST), child);
    }
    place.at(search(objects::field(node, KEYS), 0, key, order))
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
pub(super) fn leaf_at(root: u64, place: Place) -> u64 {
    let mut node = root;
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
pub(crate) fn value(map: u64, place: u64, objects: u64) -> u64 {
    value_in(objects::field(map, ROOT), Place::new(place), objects)
}

pub(super) fn value_in(root: u64, place: Place, objects: u64) -> u64 {
    let values = objects::field(leaf_at(root, place), REST);
    let value = arrays::element(values, place.position());
    if objects != 0 {
        objects::retain(value);
    }
    value
}

/// The key at a place where one is. The caller gets no reference.
pub(super) fn key_in(root: u64, place: Place) -> u64 {
    arrays::element(objects::field(leaf_at(root, place), KEYS), place.position())
}

/// The leaf that a place is in, or a branch for a place that this map does not have.
#[must_use]
pub fn leaf(map: u64, place: u64) -> u64 {
    let leaf = leaf_at(objects::field(map, ROOT), Place::new(place));
    objects::retain(leaf);
    leaf
}

/// The place of the first entry in the leaf after the one that a place is in, or 0 if that is the last
/// one.
#[must_use]
pub fn next_leaf(map: u64, place: u64) -> u64 {
    next_leaf_in(objects::field(map, ROOT), Place::new(place))
}

pub(super) fn next_leaf_in(root: u64, place: Place) -> u64 {
    let mut node = root;
    let mut path = place.path();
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
