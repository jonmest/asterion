//! A map with the keys of another one and other values.
//!
//! It has the same nodes with other values in them. So no key is hashed or compared, and the order of the entries is
//! that of the other map.

use asterion_abi::LAST_ORDER_TAG;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{objects, once};

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{Entry, Leaf};
use crate::maps::hashed::nodes::{self, ENTRIES, NodeKind, ORDER, PLACES, ROOT, kind};
use crate::maps::hashed::place::{Class, Kinds};
use crate::maps::hashed::walks::order::{self, Spot};
use crate::maps::ordered;
use crate::{arrays, values};

/// A map with the keys of another one, and the values in an array for them in their order, or the stop signal of a
/// function of the program. `kinds` is what the keys and values of the new map are.
#[must_use]
pub(crate) fn revalued(map: u64, new: u64, kinds: u64) -> Pair {
    let kinds = Kinds::new(kinds);
    let root = objects::field(map, ROOT);
    let (hashed, in_order) = nodes::sides(root);
    let count = usize::try_from(objects::field(map, ENTRIES)).unwrap_or(0);
    let given = values::field_words(new, if kinds.has_values() { count } else { 0 });
    let mut copy = Copying {
        kinds,
        leaves: Vec::new(),
    };
    let mut rest = Vec::new();
    let root = if kind(root) == NodeKind::Small || count == 0 {
        let root = copy.node(root);
        for (at, value) in (0..).zip(given) {
            copy.fill(0, at, *value);
        }
        root
    } else {
        let places = match order::places(map) {
            Ok(places) => places,
            Err(stopped) => return stopped,
        };
        let root = copy.node(hashed);
        for rank in 0..count {
            let value = given.get(rank).copied().unwrap_or(0);
            match places.spot(rank) {
                Spot::Leaf(leaf, at) => copy.fill(leaf, at, value),
                Spot::InOrder => rest.push(value),
            }
        }
        root
    };
    let root = match in_order {
        Some(tree) => nodes::both(root, ordered::revalued(tree, &rest, kinds.in_order())),
        None => root,
    };
    Pair {
        value: beside(map, root),
        status: 0,
    }
}

/// A map with this root, whose keys are as in another one.
fn beside(map: u64, root: u64) -> u64 {
    let order = objects::field(map, ORDER);
    if order > LAST_ORDER_TAG {
        objects::retain(order);
    }
    let result = nodes::new_map(root, objects::field(map, ENTRIES), order);
    if let Some(places) = once::known(map, PLACES) {
        objects::retain(places);
        nodes::store(result, PLACES, places, Class::Object);
    }
    result
}

/// A map with the keys of another one, whose values are positions in an array, and with the elements there.
#[must_use]
pub(crate) fn picked(map: u64, from: u64, kinds: u64) -> u64 {
    let kinds = Kinds::new(kinds);
    let given = values::field_words(from, usize::try_from(arrays::length(from)).unwrap_or(0));
    let pick = |position: u64| {
        let position = usize::try_from(position).unwrap_or(0);
        given.get(position).copied().unwrap_or(0)
    };
    let (hashed, in_order) = nodes::sides(objects::field(map, ROOT));
    let mut copy = Copying {
        kinds,
        leaves: Vec::new(),
    };
    let root = copy.node(hashed);
    for (number, old) in order::leaves_of(hashed).into_iter().enumerate() {
        for (at, entry) in (0..).zip(old.entries()) {
            copy.fill(number, at, pick(entry.value));
        }
    }
    let root = match in_order {
        Some(tree) => {
            let entries = ordered::entries_of(tree).into_iter();
            let rest: Vec<u64> = entries.map(|entry| pick(entry.value)).collect();
            nodes::both(root, ordered::revalued(tree, &rest, kinds.in_order()))
        }
        None => root,
    };
    beside(map, root)
}

struct Copying {
    kinds: Kinds,
    /// The new leaves, by the numbers that the places have.
    leaves: Vec<Leaf>,
}

impl Copying {
    fn node(&mut self, node: u64) -> u64 {
        if kind(node) == NodeKind::Branch {
            return Branch { node }.mapped(|child| self.node(child)).node;
        }
        let old = Leaf::of(node);
        if old.room == 0 {
            // That of a map without entries.
            self.leaves.push(old);
            objects::retain(node);
            return node;
        }
        let mut leaf = old.alike(old.has.with_values_of(self.kinds));
        for entry in old.entries() {
            self.kinds.keys().retain(entry.key);
            leaf.push(Entry { value: 0, ..entry }, self.kinds.keys_alone());
        }
        self.leaves.push(leaf);
        leaf.node
    }

    fn fill(&self, leaf: usize, at: u32, value: u64) {
        if self.kinds.has_values()
            && let Some(leaf) = self.leaves.get(leaf).copied()
        {
            let class = self.kinds.values();
            class.retain(value);
            nodes::store(leaf.node, leaf.value_field(at), value, class);
        }
    }
}
