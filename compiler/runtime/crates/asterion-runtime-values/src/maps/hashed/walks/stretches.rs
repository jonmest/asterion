//! A loop over a map, which gets some entries at a time.
//!
//! What the loop holds is one object with the next entries, and with a reference to the map. As long as it is
//! there, nobody changes the map or frees what is in it, so the loop reads the keys and values without counting
//! references to them, and compiled code knows that they are from this object. Its mask does not have them. The
//! same object gets the entries after them, unless something else has a reference to it.

use std::slice::ChunksExactMut;

use asterion_abi::{Kind, MASK, WALK_COUNT, WALK_LEFT, WALK_START};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};

use crate::maps::hashed::leaves::{BYTES, Leaf};
use crate::maps::hashed::nodes::{self, ENTRIES, NodeKind, ROOT, kind};
use crate::maps::hashed::walks::order::{self, Places, Spot};
use crate::maps::ordered;
use crate::orders::Keyed;
use crate::{arrays, values};

/// The most entries at a time, so that one mask is enough for all fields.
const MOST: u64 = 29;

/// The field with the map.
const MAP: u32 = 0;
/// The field with an array of the leaves of the map as words, or 0 if it needs none.
const LEAVES: u32 = 3;
/// The place in the ordered tree of the next entry that comes from there.
const NEXT: u32 = 4;

/// The start of a loop over a map, or the stop signal of a function of the program.
#[must_use]
pub(crate) fn walk(map: u64) -> Pair {
    let count = objects::field(map, ENTRIES);
    let root = objects::field(map, ROOT);
    let (hashed, _) = nodes::sides(root);
    let is_one_leaf = kind(root) == NodeKind::Small || count == 0;
    let has_places = !is_one_leaf && !has_nothing(hashed);
    if !has_places {
        return started(map, &[]);
    }
    order::with_leaves(hashed, |leaves| {
        if order::known(map).is_none()
            && let Err(stopped) = order::find_out(map, leaves)
        {
            return stopped;
        }
        started(map, leaves)
    })
}

/// The loop with its first entries. `leaves` is as for [`fill`].
fn started(map: u64, leaves: &[u64]) -> Pair {
    let count = objects::field(map, ENTRIES);
    let (_, in_order) = nodes::sides(objects::field(map, ROOT));
    let walk = room_for(count.min(MOST));
    objects::retain(map);
    objects::set_field(walk, MAP, map);
    objects::set_field(walk, WALK_LEFT, count);
    objects::set_field(walk, NEXT, u64::from(in_order.is_some()));
    objects::set_field(walk, LEAVES, 0);
    let mut mask = 1 << MAP;
    if count > MOST && !leaves.is_empty() {
        // For the entries after the first ones.
        objects::set_field(walk, LEAVES, arrays::new(leaves, Kind::Numbers));
        mask |= 1 << LEAVES;
    }
    fill(walk, leaves);
    memory::write(walk, MASK, mask);
    Pair {
        value: walk,
        status: 0,
    }
}

/// The same loop with the entries after those that it had, of which there have to be some. It takes the reference
/// to it.
#[must_use]
pub(crate) fn walk_on(walk: u64) -> u64 {
    let walk = if objects::is_only(walk) {
        walk
    } else {
        copied(walk)
    };
    let leaves = objects::field(walk, LEAVES);
    if leaves == 0 {
        fill(walk, &[]);
    } else {
        let length = usize::try_from(arrays::length(leaves)).unwrap_or(0);
        fill(walk, values::field_words(leaves, length));
    }
    walk
}

/// Another object with the same loop, which has room for the entries that come next.
#[cold]
fn copied(walk: u64) -> u64 {
    let left = objects::field(walk, WALK_LEFT);
    let copy = room_for(left.min(MOST));
    for field in 0..WALK_START {
        objects::set_field(copy, field, objects::field(walk, field));
    }
    memory::write(copy, MASK, memory::read(walk, MASK));
    nodes::retain_marked(copy);
    objects::release(walk);
    copy
}

/// Whether the leaves by hashes have no entry.
fn has_nothing(hashed: u64) -> bool {
    kind(hashed) == NodeKind::Leaf && Leaf::of(hashed).count == 0
}

fn room_for(entries: u64) -> u64 {
    nodes::with_fields(0, WALK_START + u32::try_from(entries).unwrap_or(0) * 2)
}

/// Writes the next entries. `leaves` has the addresses of all leaves if the entries are found by their places.
fn fill(walk: u64, leaves: &[u64]) {
    let map = objects::field(walk, MAP);
    let left = objects::field(walk, WALK_LEFT);
    let count = left.min(MOST);
    let rank = objects::field(map, ENTRIES).saturating_sub(left);
    objects::set_field(walk, WALK_LEFT, left - count);
    objects::set_field(walk, WALK_COUNT, count);
    let (start, count) = (
        usize::try_from(WALK_START).unwrap_or(0),
        usize::try_from(count).unwrap_or(0),
    );
    let words = values::field_words_mut(walk, start + count * 2);
    let slots = words
        .get_mut(start..)
        .unwrap_or_default()
        .chunks_exact_mut(2);
    let root = objects::field(map, ROOT);
    if leaves.is_empty() && kind(root) != NodeKind::Both {
        let leaf = Leaf::of(root);
        for (at, slot) in (0..).zip(slots) {
            write(slot, leaf.key(at), leaf.value(at));
        }
        return;
    }
    let tree = nodes::sides(root).1;
    let mut in_order = ordered::Going::new(tree, objects::field(walk, NEXT));
    if leaves.is_empty() {
        for slot in slots {
            let entry = in_order.next();
            write(slot, entry.key, entry.value);
        }
    } else if let Some(places) = order::known(map) {
        let mut reading = Reading {
            leaves,
            in_order: &mut in_order,
        };
        reading.read(places, usize::try_from(rank).unwrap_or(0), slots);
    }
    objects::set_field(walk, NEXT, in_order.place());
}

/// Reads the entries by their places.
struct Reading<'tree> {
    leaves: &'tree [u64],
    in_order: &'tree mut ordered::Going,
}

impl Reading<'_> {
    fn read(&mut self, places: Places, from: usize, slots: ChunksExactMut<'_, u64>) {
        let first = self.leaves.first().map(|leaf| Leaf::of(*leaf));
        let has_values = first.is_some_and(|leaf| leaf.has.has_values());
        let stride = first.map_or(1, Leaf::stride);
        // One loop for each case, so that none asks again for each entry.
        match (places, has_values) {
            (Places::Narrow(words), true) => self.each::<16, true>(words, from, stride, slots),
            (Places::Narrow(words), false) => self.each::<16, false>(words, from, stride, slots),
            (Places::Wide(words), true) => self.each::<32, true>(words, from, stride, slots),
            (Places::Wide(words), false) => self.each::<32, false>(words, from, stride, slots),
        }
    }

    #[inline]
    fn each<const BITS: u32, const HAS_VALUES: bool>(
        &mut self,
        words: &[u64],
        from: usize,
        stride: u32,
        slots: ChunksExactMut<'_, u64>,
    ) {
        for (rank, slot) in (from..).zip(slots) {
            match order::spot_in::<BITS>(words, rank) {
                Spot::Leaf(leaf, at) => {
                    let leaf = self.leaves.get(leaf).copied().unwrap_or(0);
                    let field = BYTES + at * stride;
                    let value = if HAS_VALUES {
                        objects::field(leaf, field + 1)
                    } else {
                        0
                    };
                    write(slot, objects::field(leaf, field), value);
                }
                Spot::InOrder => {
                    let entry = self.in_order.next();
                    write(slot, entry.key, entry.value);
                }
            }
        }
    }
}

#[inline]
fn write(slot: &mut [u64], key: u64, value: u64) {
    if let [own_key, own_value] = slot {
        (*own_key, *own_value) = (key, value);
    }
}

/// Gives all entries of a map to a function, in the order of their keys.
pub(super) fn each(map: u64, mut each: impl FnMut(Keyed)) -> Result<(), Pair> {
    let started = walk(map);
    if started.status != 0 {
        return Err(started);
    }
    let mut walk = started.value;
    loop {
        let count = usize::try_from(objects::field(walk, WALK_COUNT)).unwrap_or(0);
        let start = usize::try_from(WALK_START).unwrap_or(0);
        let words = values::field_words(walk, start + count * 2);
        for entry in words.get(start..).unwrap_or_default().chunks_exact(2) {
            if let [key, value] = *entry {
                each(Keyed { key, value });
            }
        }
        if objects::field(walk, WALK_LEFT) == 0 {
            break;
        }
        walk = walk_on(walk);
    }
    objects::release(walk);
    Ok(())
}
