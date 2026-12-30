//! What a `Map` does with one of these trees inside of it, for keys without a hash. Each function has the root
//! of the tree, and not the record of a map.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;

use crate::maps::ordered::nodes::{self, KEYS, LEAF, REST, Reach};
use crate::maps::ordered::place::Place;
use crate::maps::ordered::{find, put, remove};
use crate::orders::{Compares, Keyed};
use crate::{arrays, values};

/// The root of a tree without entries.
pub(crate) fn empty() -> u64 {
    let array = || arrays::new(&[], Kind::Numbers);
    nodes::new(LEAF, array(), array())
}

pub(crate) fn place_in(root: u64, key: u64, order: &mut impl Compares) -> u64 {
    find::place_in(root, key, order).word()
}

pub(crate) fn value_in(root: u64, place: u64, objects: u64) -> u64 {
    find::value_in(root, Place::new(place), objects)
}

pub(crate) fn key_in(root: u64, place: u64) -> u64 {
    find::key_in(root, Place::new(place))
}

/// The root with an entry. It takes the reference to the root, and only borrows the entry.
pub(crate) fn put_in_tree(root: u64, place: u64, entry: Keyed, kinds: u64) -> u64 {
    put::put_in_tree(root, Reach::Alone, place, entry, kinds)
}

/// The root without an entry that is there. It takes the reference to the root.
pub(crate) fn without_in_tree(root: u64, place: u64) -> u64 {
    remove::remove_from_root(root, Reach::Alone, Place::new(place))
}

/// How many keys the node at the top has.
pub(crate) fn length_of(root: u64) -> u64 {
    arrays::length(objects::field(root, KEYS))
}

/// The entries of a node and all below it, in their order.
pub(crate) fn entries_of(root: u64) -> Vec<Keyed> {
    let mut found = Vec::new();
    let mut left = vec![root];
    while let Some(node) = left.pop() {
        let rest = objects::field(node, REST);
        if values::tag(node) == LEAF {
            let keys = objects::field(node, KEYS);
            let entries = 0..arrays::length(keys);
            found.extend(entries.map(|at| Keyed {
                key: arrays::element(keys, at),
                value: arrays::element(rest, at),
            }));
        } else {
            let children = (0..arrays::length(rest)).rev();
            left.extend(children.map(|at| arrays::element(rest, at)));
        }
    }
    found
}
