//! The entries of a map next to each other, for the loops that go through a map that does not change in between.
//!
//! To find an entry through the order that the map keeps takes a loop several times as long as to read the next element of an
//! array. So when a second loop goes through all of a map, the map keeps its keys and values in one array, and later loops
//! read that. They are words without references of their own: whatever changes the map lets go of the array first. A map
//! that changes between its loops, or whose loops stop early, never gets one.
//!
//! The leaf of a small map can have its entries in this form already.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};
use asterion_runtime_objects::once;

use crate::maps::hashed::leaves::{BYTES, Leaf};
use crate::maps::hashed::nodes::{ENTRIES, LINED, NodeKind, ROOT, kind};
use crate::maps::hashed::walks::stretches::{self, From};

/// The address of the first key of a map whose entries are next to each other, if they are, or if that is worth it now.
pub(super) fn first_entry(map: u64) -> Option<u64> {
    let root = objects::field(map, ROOT);
    if kind(root) == NodeKind::Small && Leaf::of(root).has.is_key_and_value() {
        return Some(root + u64::from(objects::field_offset(BYTES).unsigned_abs()));
    }
    let known = once::known(map, LINED)?;
    let array = if known == once::NOTED {
        once::keep_noted(map, LINED, made(map)?)
    } else {
        known
    };
    Some(objects::elements(array))
}

/// Notes that a loop came to the end of a map.
pub(super) fn note_end(map: u64) {
    once::note(map, LINED);
}

/// A new array with all keys and values, or `None` if nobody knows their order.
fn made(map: u64) -> Option<u64> {
    let count = usize::try_from(objects::field(map, ENTRIES)).ok()?;
    let length = u64::try_from(count.checked_mul(2)?).ok()?;
    let mut array = Own::new(length, Kind::Numbers);
    let words = array.words();
    let written = stretches::with_places(map, |leaves| {
        let from = From::start_of(map);
        stretches::write_from(map, leaves, from, words);
    });
    if written.is_none() {
        array.set_length(0);
        objects::release(array.done());
        return None;
    }
    Some(array.done())
}
