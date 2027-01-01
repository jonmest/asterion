//! The leaf of a small map, which has its entries in the order of their keys.
//!
//! Most maps have few entries. A search in so few looks at three or four keys, which takes less time than a hash,
//! and a walk has nothing to sort. The leaf keeps the hashes that only code of the program can make, for when
//! the map is not small any more.

use std::cmp::Ordering;

use asterion_runtime_objects::objects;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{Columns, Entry, Leaf};
use crate::maps::hashed::nodes::{NodeKind, WIDTH, kind};
use crate::maps::hashed::place::Kinds;
use crate::orders::{self, Compares, Keyed, WithOrder};

/// Where a key is, or else where it would be.
#[inline]
pub(super) fn position(leaf: Leaf, key: u64, order: &mut impl Compares) -> Result<u32, u32> {
    let (mut low, mut high) = (0, leaf.count);
    while low < high {
        let middle = low.midpoint(high);
        match order.order(key, leaf.key(middle)) {
            Ordering::Less => high = middle,
            Ordering::Greater => low = middle + 1,
            Ordering::Equal => return Ok(middle),
        }
    }
    Err(low)
}

/// The leaf with an entry before the one at a position. It can change, and has room.
pub(super) fn with(mut leaf: Leaf, at: u32, entry: Entry, kinds: Kinds) -> Leaf {
    leaf.open(at);
    leaf.write(at, entry, kinds);
    leaf
}

/// The leaf without the entry at a position. It takes the reference to the leaf.
pub(super) fn without(leaf: Leaf, at: u32) -> u64 {
    let mut leaf = leaf.own(leaf.count);
    leaf.drop_entry(at);
    leaf.close_in_order(at);
    leaf.fitting().node
}

/// A new leaf with entries that are in their order, whose references it takes.
pub(super) fn of(entries: &[Entry], has: Columns, kinds: Kinds) -> Leaf {
    let mut leaf = Leaf::small(u32::try_from(entries.len()).unwrap_or(0), has);
    leaf.fill(entries, kinds);
    leaf
}

/// The root of a map that lost an entry, as that of a small one if it is a single leaf. If only code of the
/// program can compare the keys, it stays, because a change of a map cannot run any.
#[inline]
pub(super) fn again(root: u64, order: u64) -> u64 {
    if kind(root) != NodeKind::Leaf || orders::is_called(order) {
        root
    } else {
        again_slow(root, order)
    }
}

#[cold]
fn again_slow(root: u64, order: u64) -> u64 {
    orders::with_keys(order, Again(Leaf::of(root)))
}

struct Again(Leaf);

impl WithOrder for Again {
    type Result = u64;

    fn with(self, order: &mut impl Compares) -> u64 {
        sorted(self.0, order).node
    }
}

/// The leaf of a small map in place of a tree with few entries, whose reference it takes. It means nothing if a
/// function of the program stopped.
pub(super) fn from_tree(root: u64, order: &mut impl Compares) -> u64 {
    if kind(root) == NodeKind::Leaf {
        return sorted(Leaf::of(root), order).node;
    }
    let mut all = None;
    for child in (Branch { node: root }).children() {
        // Their entries go into one leaf first, which gets references of its own.
        objects::retain(child);
        let child = from_tree(child, order);
        let leaf = Leaf::of(child);
        let mut to: Leaf = all.unwrap_or_else(|| Leaf::new(WIDTH, leaf.has));
        for entry in leaf.entries() {
            to.push(entry, leaf.kinds());
        }
        leaf.given_away();
        all = Some(to);
    }
    objects::release(root);
    all.map_or(root, |all| sorted(all, order).node)
}

/// The most entries of a leaf, as [`WIDTH`].
const MOST: usize = 16;

/// The leaf of a small map in place of another leaf, whose reference it takes.
pub(super) fn sorted(leaf: Leaf, order: &mut impl Compares) -> Leaf {
    let count = usize::try_from(leaf.count).unwrap_or(0);
    if count > MOST {
        return sorted_many(leaf, order);
    }
    let mut all = [Entry::default(); MOST];
    let mut keys = [Keyed { key: 0, value: 0 }; MOST];
    for (at, entry) in (0..count).zip(leaf.entries()) {
        if let (Some(slot), Some(key)) = (all.get_mut(at), keys.get_mut(at)) {
            *slot = entry;
            *key = Keyed {
                key: entry.key,
                value: u64::try_from(at).unwrap_or(0),
            };
        }
    }
    if let Some(slice) = keys.get_mut(..count) {
        order.sort_keys(slice);
    }
    let mut in_order = [Entry::default(); MOST];
    if let Some(keys) = keys.get(..count) {
        for (at, key) in keys.iter().enumerate() {
            let source = usize::try_from(key.value).unwrap_or(0);
            if let (Some(slot), Some(entry)) = (in_order.get_mut(at), all.get(source)) {
                *slot = *entry;
            }
        }
    }
    let entries = in_order.get(..count).unwrap_or_default();
    let small = of(entries, leaf.has, leaf.kinds());
    leaf.given_away();
    small
}

/// The same for a leaf with more than the most entries that a valid leaf has.
#[cold]
fn sorted_many(leaf: Leaf, order: &mut impl Compares) -> Leaf {
    let all: Vec<Entry> = leaf.entries().collect();
    let mut keys: Vec<Keyed> = (0..)
        .zip(&all)
        .map(|(at, entry)| Keyed {
            key: entry.key,
            value: at,
        })
        .collect();
    order.sort_keys(&mut keys);
    let in_order: Vec<Entry> = keys
        .iter()
        .filter_map(|key| all.get(usize::try_from(key.value).ok()?).copied())
        .collect();
    let small = of(&in_order, leaf.has, leaf.kinds());
    leaf.given_away();
    small
}
