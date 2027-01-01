//! All entries of a map at once.

use std::sync::OnceLock;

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
    let mut at = 0;
    order::with_leaves(root, |leaves| {
        for word in leaves {
            let leaf = order::Known(*word).leaf();
            for position in 0..leaf.count {
                let entry = Keyed {
                    key: leaf.key(position),
                    value: leaf.value(position),
                };
                writing.write(at, entry);
                at += 1;
            }
        }
    });
    if let Some(tree) = ordered {
        let mut going = ordered::Going::new(Some(tree), 1);
        while going.place() != 0 {
            writing.write(at, going.next());
            at += 1;
        }
    }
    writing.done()
}

/// The two arrays while they are written.
struct Writing {
    keys: Own,
    values: Option<Own>,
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
            values: kinds.has_values().then(|| array(count, kinds.values())),
            kinds,
        }
    }

    /// Writes an entry, to which the arrays get references of their own.
    fn write(&mut self, at: u64, entry: Keyed) {
        self.kinds.keys().retain(entry.key);
        self.keys.set(at, entry.key);
        if let Some(values) = &mut self.values {
            self.kinds.values().retain(entry.value);
            values.set(at, entry.value);
        }
    }

    fn free(self) {
        let mut keys = self.keys;
        keys.set_length(0);
        objects::release(keys.done());
        if let Some(mut values) = self.values {
            values.set_length(0);
            objects::release(values.done());
        }
    }

    fn done(self) -> Pair {
        let class = self.kinds.values();
        let values = match self.values {
            Some(values) => values.done(),
            None => empty_array(class),
        };
        Pair {
            value: values::fields(0, &[self.keys.done(), values], 0b11),
            status: 0,
        }
    }
}

/// An empty array that every map without values can share.
fn empty_array(class: Class) -> u64 {
    static NUMBERS: OnceLock<u64> = OnceLock::new();
    static OBJECTS: OnceLock<u64> = OnceLock::new();
    let (slot, kind) = match class {
        Class::Number => (&NUMBERS, Kind::Numbers),
        Class::Object => (&OBJECTS, Kind::Objects),
    };
    *slot.get_or_init(|| {
        let array = objects::new_array(0, kind);
        objects::make_static(array);
        array
    })
}
