//! A loop over a map, which gets some entries at a time.
//!
//! What the loop holds is one object with the next entries, and with a reference to the map. As long as it is
//! there, nobody changes the map or frees what is in it, so the loop reads the keys and values without counting
//! references to them, and compiled code knows that they are from this object. Its mask does not have them. The
//! same object gets the entries after them, unless something else has a reference to it.

use asterion_abi::{ELEMENTS, Kind, MASK, WALK_COUNT, WALK_LEFT, WALK_START};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};

use crate::arrays;
use crate::maps::hashed::leaves::Leaf;
use crate::maps::hashed::nodes::{self, ENTRIES, NodeKind, ROOT, WIDTH, kind};
use crate::maps::hashed::walks::lined;
use crate::maps::hashed::walks::order::{self, Known, Places, Spot};
use crate::maps::ordered;
use crate::orders::Keyed;

/// The most entries at a time, so that one mask is enough for all fields, and that each stretch begins with the first place
/// of a word.
const MOST: u64 = 28;

/// The field with the map.
const MAP: u32 = 3;
/// The field with an array of the leaves of the map as words, or 0 if it needs none.
const LEAVES: u32 = 4;
/// The place in the ordered tree of the next entry that comes from there.
const NEXT: u32 = 5;

/// The start of a loop over a map, or the stop signal of a function of the program.
#[must_use]
pub(crate) fn walk(map: u64) -> Pair {
    if let Some(first) = lined::first_entry(map) {
        return Pair {
            value: over_all(map, first),
            status: 0,
        };
    }
    if !needs_places(map) {
        return started(map, &[]);
    }
    let (hashed, _) = nodes::sides(objects::field(map, ROOT));
    order::with_leaves(hashed, |leaves| {
        if order::known(map).is_none()
            && let Err(stopped) = order::find_out(map, leaves)
        {
            return stopped;
        }
        started(map, leaves)
    })
}

/// Whether the entries of a map are found by the places that it keeps.
fn needs_places(map: u64) -> bool {
    let root = objects::field(map, ROOT);
    let is_one_leaf = kind(root) == NodeKind::Small || objects::field(map, ENTRIES) == 0;
    !is_one_leaf && !has_nothing(nodes::sides(root).0)
}

/// Gives the leaves of a map to a function as [`write_from`] needs them, if the order of the entries is known.
pub(super) fn with_places(map: u64, then: impl FnOnce(&[u64])) -> Option<()> {
    if needs_places(map) {
        order::known(map)?;
        order::with_leaves(nodes::sides(objects::field(map, ROOT)).0, then);
    } else {
        then(&[]);
    }
    Some(())
}

/// A loop that has all entries from the start, where the map has them next to each other.
fn over_all(map: u64, first: u64) -> u64 {
    let walk = nodes::with_fields(0, WALK_START);
    objects::retain(map);
    for field in [WALK_LEFT, LEAVES, NEXT] {
        objects::set_field(walk, field, 0);
    }
    objects::set_field(walk, MAP, map);
    objects::set_field(walk, WALK_COUNT, objects::field(map, ENTRIES));
    memory::write(walk, ELEMENTS, first);
    memory::write(walk, MASK, 1 << MAP);
    walk
}

/// The loop with its first entries. `leaves` is as for [`fill`].
fn started(map: u64, leaves: &[u64]) -> Pair {
    let count = objects::field(map, ENTRIES);
    let walk = room_for(count.min(MOST));
    objects::retain(map);
    objects::set_field(walk, MAP, map);
    objects::set_field(walk, WALK_LEFT, count);
    objects::set_field(walk, NEXT, From::start_of(map).next);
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
        fill(walk, arrays::words(leaves));
    }
    walk
}

/// Another object with the same loop, which has room for the entries that come next.
#[cold]
fn copied(walk: u64) -> u64 {
    let left = objects::field(walk, WALK_LEFT);
    let copy = room_for(left.min(MOST));
    for field in WALK_COUNT..WALK_START {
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
    let walk = nodes::with_fields(0, WALK_START + u32::try_from(entries).unwrap_or(0) * 2);
    let first = u64::from(objects::field_offset(WALK_START).unsigned_abs());
    memory::write(walk, ELEMENTS, walk + first);
    walk
}

/// Writes the next entries. `leaves` is as for [`write_from`].
fn fill(walk: u64, leaves: &[u64]) {
    let map = objects::field(walk, MAP);
    let left = objects::field(walk, WALK_LEFT);
    let count = left.min(MOST);
    let from = From {
        rank: objects::field(map, ENTRIES).saturating_sub(left),
        next: objects::field(walk, NEXT),
    };
    objects::set_field(walk, WALK_LEFT, left - count);
    objects::set_field(walk, WALK_COUNT, count);
    if left == count {
        lined::note_end(map);
    }
    let words = usize::try_from(count * 2).unwrap_or(0);
    let slots = memory::words_mut(objects::elements(walk), words);
    let next = write_from(map, leaves, from, slots);
    objects::set_field(walk, NEXT, next);
}

/// Where in a map a loop is.
#[derive(Debug, Clone, Copy)]
pub(super) struct From {
    /// How many entries were before, which is a multiple of the places in a word.
    rank: u64,
    /// The place in the ordered tree of the next entry that comes from there.
    next: u64,
}

impl From {
    pub(super) fn start_of(map: u64) -> Self {
        let (_, in_order) = nodes::sides(objects::field(map, ROOT));
        Self {
            rank: 0,
            next: u64::from(in_order.is_some()),
        }
    }
}

/// Writes keys and values one after the other until `slots` is full, and gives back the next place in the ordered tree.
/// `leaves` has all leaves as words if the entries are found by their places.
pub(super) fn write_from(map: u64, leaves: &[u64], from: From, slots: &mut [u64]) -> u64 {
    let root = objects::field(map, ROOT);
    if leaves.is_empty() && kind(root) != NodeKind::Both {
        let leaf = Leaf::of(root);
        for (at, slot) in (0..).zip(slots.chunks_exact_mut(2)) {
            write(slot, leaf.key(at), leaf.value(at));
        }
        return from.next;
    }
    let tree = nodes::sides(root).1;
    let mut in_order = ordered::Going::new(tree, from.next);
    if leaves.is_empty() {
        for slot in slots.chunks_exact_mut(2) {
            let entry = in_order.next();
            write(slot, entry.key, entry.value);
        }
    } else if let Some(places) = order::known(map) {
        let mut reading = Reading {
            leaves,
            in_order: tree.is_some().then_some(&mut in_order),
        };
        reading.read(places, usize::try_from(from.rank).unwrap_or(0), slots);
    }
    in_order.place()
}

/// Reads the entries by their places.
struct Reading<'tree> {
    leaves: &'tree [u64],
    /// The ordered tree, if the map has one.
    in_order: Option<&'tree mut ordered::Going>,
}

impl Reading<'_> {
    fn read(&mut self, places: Places, from: usize, slots: &mut [u64]) {
        // One loop for each case, so that none asks again for each entry.
        let has_leaves_only = self.in_order.is_none();
        match (places, has_leaves_only) {
            (Places::Narrow(words), true) => self.each::<16, true>(words, from, slots),
            (Places::Narrow(words), false) => self.each::<16, false>(words, from, slots),
            (Places::Wide(words), true) => self.each::<32, true>(words, from, slots),
            (Places::Wide(words), false) => self.each::<32, false>(words, from, slots),
        }
    }

    /// With `ONLY_LEAVES`, no entry is in the ordered tree. Then no other function is called in the loop, and all that it
    /// needs stays in registers.
    #[inline]
    fn each<const BITS: u32, const ONLY_LEAVES: bool>(
        &mut self,
        words: &[u64],
        from: usize,
        slots: &mut [u64],
    ) {
        // All stretches but the last one have `MOST` entries, so `from` is the first place of a word.
        let each = order::in_word::<BITS>();
        let words = words.get(from / each..).unwrap_or_default();
        if ONLY_LEAVES {
            self.each_leaves::<BITS>(words, slots);
        } else {
            self.each_spots::<BITS>(words, slots);
        }
    }

    /// The entries when no entry is in the ordered tree, so no place is its mark.
    #[inline]
    fn each_leaves<const BITS: u32>(&self, words: &[u64], slots: &mut [u64]) {
        let each = order::in_word::<BITS>();
        let mask = (1 << BITS) - 1;
        for (places, slots) in words.iter().zip(slots.chunks_mut(each * 2)) {
            let mut places = *places;
            for slot in slots.chunks_exact_mut(2) {
                let place = places & mask;
                let leaf = usize::try_from(place / u64::from(WIDTH)).unwrap_or(0);
                let at = place % u64::from(WIDTH);
                let [key, value] = self
                    .leaves
                    .get(leaf)
                    .map_or([0, 0], |word| Known(*word).entry(at));
                write(slot, key, value);
                places >>= BITS;
            }
        }
    }

    /// The entries when some can be in the ordered tree.
    #[inline]
    fn each_spots<const BITS: u32>(&mut self, words: &[u64], slots: &mut [u64]) {
        let each = order::in_word::<BITS>();
        for (places, slots) in words.iter().zip(slots.chunks_mut(each * 2)) {
            let mut places = *places;
            for slot in slots.chunks_exact_mut(2) {
                let [key, value] = match Spot::first_of::<BITS>(places) {
                    Spot::Leaf(leaf, at) => self
                        .leaves
                        .get(leaf)
                        .copied()
                        .map(Known)
                        .map_or([0, 0], |leaf| leaf.entry(at)),
                    Spot::InOrder => {
                        let entry = self.in_order.as_mut().map(|tree| tree.next());
                        let entry = entry.unwrap_or(Keyed { key: 0, value: 0 });
                        [entry.key, entry.value]
                    }
                };
                write(slot, key, value);
                places >>= BITS;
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
        let words = memory::words(objects::elements(walk), count * 2);
        for entry in words.chunks_exact(2) {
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
