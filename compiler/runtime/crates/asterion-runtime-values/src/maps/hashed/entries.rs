//! All entries of a map, in the order of their keys.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::Leaf;
use crate::maps::hashed::nodes::{self, ENTRIES, NodeKind, ORDER, ROOT, kind};
use crate::maps::hashed::place::{Class, Kinds};
use crate::maps::ordered;
use crate::orders::{self, Compares, Keyed, WithOrder};
use crate::values;

/// A record with an array of the keys and one of the values, both in the order of the keys, or the stop signal
/// of a function of the program. `kinds` is as in [`Kinds`]; if it says that there are no values, their array
/// is empty.
#[must_use]
pub(crate) fn entries(map: u64, kinds: u64) -> Pair {
    let kinds = Kinds::new(kinds);
    let count = usize::try_from(objects::field(map, ENTRIES)).unwrap_or(0);
    if count == 0 {
        return written(&[], kinds);
    }
    let walk = Sorting::of(map, count);
    match orders::with_keys(objects::field(map, ORDER), walk) {
        Ok(entries) => written(&entries, kinds),
        Err(stopped) => stopped,
    }
}

/// The same in an order that means nothing.
#[must_use]
pub(crate) fn unsorted(map: u64, kinds: u64) -> Pair {
    let count = usize::try_from(objects::field(map, ENTRIES)).unwrap_or(0);
    let Sorting {
        mut hashed,
        ordered,
    } = Sorting::of(map, count);
    hashed.extend(ordered);
    written(&hashed, Kinds::new(kinds))
}

fn gather(node: u64, found: &mut Vec<Keyed>) {
    if kind(node) == NodeKind::Branch {
        for child in (Branch { node }).children() {
            gather(child, found);
        }
        return;
    }
    let leaf = Leaf::of(node);
    found.extend(leaf.entries().map(|entry| Keyed {
        key: entry.key,
        value: entry.value,
    }));
}

struct Sorting {
    hashed: Vec<Keyed>,
    /// Those of the ordered tree, which are in their order.
    ordered: Vec<Keyed>,
}

impl Sorting {
    fn of(map: u64, count: usize) -> Self {
        let (root, ordered) = nodes::sides(objects::field(map, ROOT));
        let mut hashed = Vec::with_capacity(count);
        gather(root, &mut hashed);
        Self {
            hashed,
            ordered: ordered.map_or_else(Vec::new, ordered::entries_of),
        }
    }
}

impl WithOrder for Sorting {
    type Result = Result<Vec<Keyed>, Pair>;

    fn with(mut self, order: &mut impl Compares) -> Self::Result {
        order.sort_keys(&mut self.hashed);
        let all = if self.ordered.is_empty() {
            self.hashed
        } else {
            merged(&self.hashed, &self.ordered, order)
        };
        order.stopped().map_or(Ok(all), Err)
    }
}

/// Two parts, each in its order, as one.
fn merged(hashed: &[Keyed], ordered: &[Keyed], order: &mut impl Compares) -> Vec<Keyed> {
    let mut all = Vec::with_capacity(hashed.len().saturating_add(ordered.len()));
    let mut left = hashed.iter().copied().peekable();
    for entry in ordered {
        while let Some(before) = left.next_if(|one| order.order(one.key, entry.key).is_lt()) {
            all.push(before);
        }
        all.push(*entry);
    }
    all.extend(left);
    all
}

/// The record with both arrays, which get references of their own.
fn written(entries: &[Keyed], kinds: Kinds) -> Pair {
    let kind = |class: Class| match class {
        Class::Number => Kind::Numbers,
        Class::Object => Kind::Objects,
    };
    let keys = array_of(entries, |entry| entry.key, kind(kinds.keys()));
    let entries = if kinds.has_values() { entries } else { &[] };
    let values = array_of(entries, |entry| entry.value, kind(kinds.values()));
    Pair {
        value: values::fields(0, &[keys, values], 0b11),
        status: 0,
    }
}

/// An array with one word of each entry, to which it takes a reference if it is an object.
fn array_of(entries: &[Keyed], word: impl Fn(&Keyed) -> u64, kind: Kind) -> u64 {
    let array = objects::new_array(u64::try_from(entries.len()).unwrap_or(0), kind);
    let slots = values::field_words_mut(array, entries.len());
    for (slot, entry) in slots.iter_mut().zip(entries) {
        *slot = word(entry);
        if kind == Kind::Objects {
            objects::retain(*slot);
        }
    }
    array
}
