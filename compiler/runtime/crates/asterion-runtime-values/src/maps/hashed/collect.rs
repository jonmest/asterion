//! Making a map of keys that are all there already.
//!
//! The entries are put into groups by the parts of their hashes, as the branches do it, until each group fits
//! into a leaf, which is then written at once. So no leaf is written for a few entries and split later.

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{Columns, Entry, Leaf};
use crate::maps::hashed::nodes::{ORDER, WAYS};
use crate::maps::hashed::place::{Hash, Kinds};
use crate::maps::hashed::{find, put};
use crate::orders::{self, Compares, WithOrder};
use crate::{arrays, values};

/// The most entries of a group that becomes a leaf.
const FITS: usize = 16;

/// The map with these keys and the values at the same positions, or the stop signal of a function of the
/// program. Of equal keys, the first one and the last value stay. `values` is an empty array if `kinds` says
/// that there are none.
#[must_use]
pub(crate) fn collected(keys: u64, values: u64, order: u64, kinds: u64) -> Pair {
    let order = orders::order_of_keys(order);
    let given = Given {
        keys,
        values,
        order,
        kinds: Kinds::new(kinds),
    };
    orders::with_keys(order, given)
}

/// The same for keys that another map has, with the order of that one.
#[must_use]
pub(crate) fn like(map: u64, keys: u64, values: u64, kinds: u64) -> Pair {
    let order = objects::field(map, ORDER);
    if order == 0 {
        // The other map has no entries.
        return done(empty());
    }
    let given = Given {
        keys,
        values,
        order,
        kinds: Kinds::new(kinds),
    };
    orders::with_keys(order, given)
}

fn done(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// A map without entries.
fn empty() -> u64 {
    values::fields(0, &[Leaf::new(0, Columns::none()).node, 0, 0], 0b001)
}

struct Given {
    keys: u64,
    values: u64,
    order: u64,
    kinds: Kinds,
}

impl WithOrder for Given {
    type Result = Pair;

    fn with(self, order: &mut impl Compares) -> Pair {
        let mut entries = Vec::new();
        for at in 0..arrays::length(self.keys) {
            let entry = self.entry(at, order);
            if let Some(stopped) = order.stopped() {
                return stopped;
            }
            match entry {
                Some(entry) => entries.push(entry),
                // The ordered tree gets this one.
                None => return self.one_by_one(),
            }
        }
        let mut groups = Groups {
            kinds: self.kinds,
            order,
            count: 0,
        };
        let mut others = entries.clone();
        let root = groups.node(&mut entries, &mut others, 0);
        let count = groups.count;
        match (root, order.stopped()) {
            (Ok(root), None) => done(self.map(root, count)),
            (Ok(root) | Err(Together(root)), Some(stopped)) => {
                objects::release(root);
                stopped
            }
            (Err(Together(root)), None) => {
                objects::release(root);
                self.one_by_one()
            }
        }
    }
}

impl Given {
    /// The key and the value at a position, or `None` if the key has no hash.
    fn entry(&self, at: u64, order: &mut impl Compares) -> Option<Entry> {
        let key = arrays::element(self.keys, at);
        let hash = order.hash(key);
        (hash != 0).then(|| Entry {
            key,
            value: self.value(at),
            hash: Hash::new(hash).0,
        })
    }

    fn value(&self, at: u64) -> u64 {
        if self.kinds.has_values() {
            arrays::element(self.values, at)
        } else {
            0
        }
    }

    /// The record of the map, which takes the reference to its root.
    fn map(&self, root: u64, count: u64) -> u64 {
        let map = values::fields(0, &[root, count, 0], 0b001);
        put::with_order(map, self.order)
    }

    /// The map as it is when the entries are put in one after another.
    fn one_by_one(&self) -> Pair {
        let mut map = empty();
        for at in 0..arrays::length(self.keys) {
            let key = arrays::element(self.keys, at);
            let place = find(map, key, self.order, self.kinds.bits());
            if place.status != 0 {
                objects::release(map);
                return place;
            }
            map = put::put_owned(map, place.value, key, self.value(at), self.order);
        }
        done(map)
    }
}

/// Too many entries whose hashes go the same way, and a node with those that were written before.
struct Together(u64);

struct Groups<'order, Order> {
    kinds: Kinds,
    order: &'order mut Order,
    /// How many entries were written.
    count: u64,
}

impl<Order: Compares> Groups<'_, Order> {
    /// The node for some entries, with `depth` branches above it. `others` has as much room, for sorting them.
    fn node(
        &mut self,
        entries: &mut [Entry],
        others: &mut [Entry],
        depth: u32,
    ) -> Result<u64, Together> {
        if entries.len() <= FITS {
            return Ok(self.leaf(entries));
        }
        let ends = grouped(entries, others, depth);
        let mut branch = Branch::new(4);
        let all = entries.len();
        let mut start = 0;
        for (part, end) in (0..).zip(ends) {
            let length = end - start;
            start = end;
            if length == 0 {
                continue;
            }
            // The groups are in `others` now.
            let from = end - length;
            let (Some(group), Some(room)) = (others.get_mut(from..end), entries.get_mut(from..end))
            else {
                return Err(Together(branch.node));
            };
            if length > FITS && (depth + 1 == WAYS || length == all) {
                return Err(Together(branch.node));
            }
            match self.node(group, room, depth + 1) {
                Ok(child) => branch = branch.with(part, child),
                Err(Together(child)) => {
                    objects::release(child);
                    return Err(Together(branch.node));
                }
            }
        }
        Ok(branch.node)
    }

    fn leaf(&mut self, entries: &[Entry]) -> u64 {
        let columns = Columns::for_keys::<Order>(self.kinds);
        let mut leaf = Leaf::new(u32::try_from(entries.len()).unwrap_or(0), columns);
        for entry in entries {
            self.kinds.values().retain(entry.value);
            if let Some(at) = find::position(leaf, Hash(entry.hash), entry.key, self.order) {
                leaf.replace_value(at, entry.value, self.kinds.values());
                continue;
            }
            self.kinds.keys().retain(entry.key);
            leaf.push(*entry, self.kinds);
            self.count += 1;
        }
        leaf.node
    }
}

/// Puts the entries into `to`, those with the same part of their hashes together and in their order. Gives
/// where the group for each part ends.
fn grouped(entries: &[Entry], to: &mut [Entry], depth: u32) -> [usize; 16] {
    let part = |entry: &Entry| usize::try_from(Hash(entry.hash).part(depth)).unwrap_or(0);
    let mut ends = [0; 16];
    for entry in entries {
        if let Some(count) = ends.get_mut(part(entry)) {
            *count += 1;
        }
    }
    let mut before = 0;
    let mut next = [0; 16];
    for (next, end) in next.iter_mut().zip(&mut ends) {
        *next = before;
        before += *end;
        *end = before;
    }
    for entry in entries {
        if let Some(next) = next.get_mut(part(entry))
            && let Some(slot) = to.get_mut(*next)
        {
            *slot = *entry;
            *next += 1;
        }
    }
    ends
}
