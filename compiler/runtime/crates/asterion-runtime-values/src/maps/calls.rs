//! What compiled code calls for a map. The record of a map says which of the two trees it has.

use asterion_runtime_objects::pair::Pair;

use crate::maps::{hashed, ordered};

/// The place of a key, or the one where it would be, or the stop signal of the function that compares.
/// For the ordered tree, `compare` and `how` are as for `with_order`. For the other one, `compare` is the
/// order of the keys and `how` their kinds, as for `ast_map_find`.
#[must_use]
#[inline]
pub fn find(map: u64, key: u64, compare: u64, how: u64) -> Pair {
    if hashed::is_hashed(map) {
        return hashed::find(map, key, compare, how);
    }
    ordered::find(map, key, compare, how)
}

/// The value at a place where a key is. `objects` is 1 if values are objects.
#[must_use]
#[inline]
pub fn value(map: u64, place: u64, objects: u64) -> u64 {
    if hashed::is_hashed(map) {
        return hashed::value(map, place);
    }
    ordered::value(map, place, objects)
}

/// The value at the place of a key of a `Map`, which leaves a hole there if nothing else has the map.
#[must_use]
pub fn take(map: u64, place: u64) -> u64 {
    hashed::take(map, place)
}

/// The map with a value at the place that `find` gave for the key. A key that is there stays. It takes the
/// reference to the map, and changes the map itself if that was the only one. `how` is the order of the keys
/// for a `Map`. Otherwise bit 0 says whether keys are objects, and bit 1 whether values are.
#[must_use]
#[inline]
pub fn put_owned(map: u64, place: u64, key: u64, value: u64, how: u64) -> u64 {
    if hashed::is_hashed(map) {
        return hashed::put_owned(map, place, key, value, how);
    }
    ordered::put_owned(map, place, key, value, how)
}

/// The map without what is at a place, or the same one if nothing is there. It takes the reference to the
/// map, and changes the map itself if that was the only one.
#[must_use]
#[inline]
pub fn without_owned(map: u64, place: u64) -> u64 {
    if hashed::is_hashed(map) {
        return hashed::without_owned(map, place);
    }
    ordered::without_owned(map, place)
}

/// The keys and values of a `Map` in the order of the keys (`hashed::entries`).
#[must_use]
pub fn entries(map: u64, kinds: u64) -> Pair {
    hashed::entries(map, kinds)
}

/// The same in an order that means nothing (`hashed::unsorted`).
#[must_use]
pub fn unsorted(map: u64, kinds: u64) -> Pair {
    hashed::unsorted(map, kinds)
}

/// The key of a `Map` at a place where one is.
#[must_use]
pub fn key(map: u64, place: u64) -> u64 {
    hashed::key(map, place)
}

/// A `Map` with keys that another one has (`hashed::like`).
#[must_use]
pub fn like(map: u64, keys: u64, values: u64, kinds: u64) -> Pair {
    hashed::like(map, keys, values, kinds)
}

/// A `Map` with these keys and values (`hashed::collected`).
#[must_use]
pub fn collected(keys: u64, values: u64, order: u64, kinds: u64) -> Pair {
    hashed::collected(keys, values, order, kinds)
}
