//! What a `Map` does with one of these trees inside of it, for keys without a hash. Each function has the root
//! of the tree, and not the record of a map.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;

use crate::maps::ordered::nodes::{self, BRANCH, KEYS, LEAF, REST, Reach};
use crate::maps::ordered::place::Place;
use crate::maps::ordered::{find, put, remove};
use crate::orders::{Compares, Keyed};
use crate::{arrays, values};

/// The root of a tree without entries.
pub(crate) fn empty() -> u64 {
    let array = || arrays::new(&[], Kind::Numbers);
    nodes::new(LEAF, array(), array())
}

/// The root of a tree with entries that fit into one leaf and are in their order. It takes the references to them.
pub(crate) fn of_few(entries: impl Iterator<Item = Keyed> + Clone, kinds: u64) -> u64 {
    let array = |words: Vec<u64>, is_object: bool| {
        let count = u64::try_from(words.len()).unwrap_or(0);
        let kind = if is_object {
            Kind::Objects
        } else {
            Kind::Numbers
        };
        let array = objects::new_array(count, kind);
        values::field_words_mut(array, words.len()).copy_from_slice(&words);
        array
    };
    let keys = array(
        entries.clone().map(|entry| entry.key).collect(),
        kinds & 1 != 0,
    );
    let rest = array(entries.map(|entry| entry.value).collect(), kinds & 2 != 0);
    nodes::new(LEAF, keys, rest)
}

/// A tree with the same keys and other values, in the order of the keys.
pub(crate) fn revalued(root: u64, values: &[u64], kinds: u64) -> u64 {
    let mut left = values;
    copied(root, &mut left, kinds)
}

fn copied(node: u64, left: &mut &[u64], kinds: u64) -> u64 {
    let (keys, rest) = (objects::field(node, KEYS), objects::field(node, REST));
    objects::retain(keys);
    let count = usize::try_from(arrays::length(rest)).unwrap_or(0);
    if values::tag(node) == LEAF {
        let (own, others) = left.split_at(count.min(left.len()));
        *left = others;
        let kind = if kinds & 2 == 0 {
            Kind::Numbers
        } else {
            Kind::Objects
        };
        return nodes::new(LEAF, keys, arrays::new(own, kind));
    }
    let children = values::field_words(rest, count).iter();
    let children: Vec<u64> = children.map(|child| copied(*child, left, kinds)).collect();
    nodes::new(BRANCH, keys, values::object_array(&children))
}

/// A way through the entries of a tree.
pub(crate) struct Going {
    root: Option<u64>,
    /// The place of the next entry, or 0 after the last one.
    place: u64,
    /// The leaf that it is in, or 0 before anybody looked for it.
    leaf: u64,
}

impl Going {
    /// It goes on at a place, which is 1 for the first entry.
    pub(crate) fn new(root: Option<u64>, place: u64) -> Self {
        Self {
            root,
            place,
            leaf: 0,
        }
    }

    pub(crate) fn place(&self) -> u64 {
        self.place
    }

    /// The next entry, of which there has to be one.
    pub(crate) fn next(&mut self) -> Keyed {
        let Some(root) = self.root.filter(|_| self.place != 0) else {
            return Keyed { key: 0, value: 0 };
        };
        let place = Place::new(self.place);
        if self.leaf == 0 {
            self.leaf = find::leaf_at(root, place);
        }
        let [keys, rest] = [KEYS, REST].map(|field| objects::field(self.leaf, field));
        let position = place.position();
        let entry = Keyed {
            key: arrays::element(keys, position),
            value: arrays::element(rest, position),
        };
        if position + 1 < arrays::length(keys) {
            self.place = place.after();
        } else {
            self.place = find::next_leaf_in(root, place);
            self.leaf = 0;
        }
        entry
    }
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
