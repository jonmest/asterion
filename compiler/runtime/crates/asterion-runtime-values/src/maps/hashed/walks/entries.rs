//! All entries of a map at once.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};
use asterion_runtime_objects::pair::Pair;

use crate::maps::hashed::nodes::{self, ENTRIES, ROOT};
use crate::maps::hashed::place::{Class, Kinds};
use crate::maps::hashed::walks::{order, stretches};
use crate::maps::ordered;
use crate::orders::Keyed;
use crate::values;

/// A record with an array of the keys and one of the values, both in the order of the keys, or the stop signal
/// of a function of the program. `kinds` is as in [`Kinds`]; if it says that there are no values, their array
/// is empty.
#[must_use]
pub(crate) fn entries(map: u64, kinds: u64) -> Pair {
    let mut writing = Writing::new(objects::field(map, ENTRIES), Kinds::from_types(kinds));
    let mut at = 0;
    let all = stretches::each(map, |entry| {
        writing.write(at, entry);
        at += 1;
    });
    if let Err(stopped) = all {
        // The arrays hold nothing yet.
        writing.free();
        return stopped;
    }
    writing.done()
}

/// The same in an order that means nothing.
#[must_use]
pub(crate) fn unsorted(map: u64, kinds: u64) -> Pair {
    let mut writing = Writing::new(objects::field(map, ENTRIES), Kinds::from_types(kinds));
    let (root, ordered) = nodes::sides(objects::field(map, ROOT));
    let leaves = order::leaves_of(root).into_iter();
    let hashed = leaves.flat_map(|leaf| leaf.entries().map(|entry| entry.keyed()));
    let ordered = ordered.map_or_else(Vec::new, ordered::entries_of);
    for (at, entry) in (0..).zip(hashed.chain(ordered)) {
        writing.write(at, entry);
    }
    writing.done()
}

/// The two arrays while they are written.
struct Writing {
    keys: Own,
    values: Own,
    kinds: Kinds,
}

impl Writing {
    fn new(count: u64, kinds: Kinds) -> Self {
        let array = |count: u64, class: Class| {
            let kind = match class {
                Class::Number => Kind::Numbers,
                Class::Object => Kind::Objects,
            };
            Own::new(count, kind)
        };
        Self {
            keys: array(count, kinds.keys()),
            values: array(if kinds.has_values() { count } else { 0 }, kinds.values()),
            kinds,
        }
    }

    /// Writes an entry, to which the arrays get references of their own.
    fn write(&mut self, at: u64, entry: Keyed) {
        self.kinds.keys().retain(entry.key);
        self.keys.set(at, entry.key);
        if self.kinds.has_values() {
            self.kinds.values().retain(entry.value);
            self.values.set(at, entry.value);
        }
    }

    fn free(self) {
        for mut array in [self.keys, self.values] {
            array.set_length(0);
            objects::release(array.done());
        }
    }

    fn done(self) -> Pair {
        Pair {
            value: values::fields(0, &[self.keys.done(), self.values.done()], 0b11),
            status: 0,
        }
    }
}
