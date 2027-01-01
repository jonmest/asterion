//! The nodes of the tree and the record of a map, and how they are read and written.

use asterion_abi::{COUNT, Kind, LAST_ORDER_TAG, MAP_FIELDS, MASK, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects, once};

use crate::maps::hashed::place::Class;
use crate::values;

/// The most entries of a leaf.
pub(super) const WIDTH: u32 = 16;
/// The entries of a leaf that is split: those that it had, and one more.
pub(super) const TOO_MANY: usize = 17;
/// The bits of a hash for one branch, and the most children of one.
pub(super) const PART: u32 = 4;
pub(super) const PARTS: u64 = 1 << PART;
/// The most branches on a way. After them, a leaf that is full stays so, and more keys go into the ordered tree.
pub(super) const WAYS: u32 = 6;

/// The fields of the record of a map.
pub(super) const ROOT: u32 = 0;
pub(super) const ENTRIES: u32 = 1;
/// How the keys are compared and hashed: the tag of an `Order`, or the evidence for `Ord`. 0 in a new map.
pub(super) const ORDER: u32 = 2;
/// Where the entries are in the order of the keys (`walks/order.rs`), or 0 as long as nobody asked.
pub(super) const PLACES: u32 = 3;
/// The entries in the order of the keys, each key with its value after it (`walks/lined.rs`), a note that a loop went through
/// all of them, or 0.
pub(super) const LINED: u32 = 4;

/// The fields of a root with two sides.
pub(super) const HASHED: u32 = 0;
pub(super) const IN_ORDER: u32 = 1;

/// What a node is. The tag of its shape says it from bit 12 on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// Entries.
    Leaf,
    /// Children by the next bits of the hash.
    Branch,
    /// A root with a tree by hashes and one in the order of the keys.
    Both,
    /// The entries of a small map, in the order of their keys. It is always the root.
    Small,
}

/// The tag of a [`NodeKind::Small`], beside what that of each leaf says.
pub(super) const SMALL: u32 = 3 << 12;

/// Whether the record of a map is one of this tree, and not of `SortedMap`.
#[must_use]
#[inline]
pub(crate) fn is_hashed(map: u64) -> bool {
    memory::read(map, SHAPE) >> 32 == u64::from(MAP_FIELDS)
}

#[inline]
pub(super) fn tag_of(node: u64) -> u32 {
    u32::try_from(Shape::tag_of(memory::read(node, SHAPE))).unwrap_or(0)
}

#[inline]
pub(super) fn kind(node: u64) -> NodeKind {
    kind_of(tag_of(node))
}

#[inline]
pub(super) fn kind_of(tag: u32) -> NodeKind {
    match tag >> 12 {
        0 => NodeKind::Leaf,
        1 => NodeKind::Branch,
        2 => NodeKind::Both,
        _ => NodeKind::Small,
    }
}

/// Writes a word into a field and marks whether it is an object. What tasks share stays shared.
#[inline]
pub(super) fn store(node: u64, field: u32, word: u64, class: Class) {
    objects::set_field(node, field, word);
    if class == Class::Object {
        let mask = memory::read(node, MASK);
        memory::write(node, MASK, mask | 1 << field);
        if objects::count(node) < 0 {
            objects::share(word);
        }
    }
}

/// Lets go of a node whose fields went to others.
pub(super) fn free_shell(node: u64) {
    memory::write(node, MASK, 0);
    objects::release(node);
}

/// An object with these fields that hold nothing yet.
pub(super) fn with_fields(tag: u32, fields: u32) -> u64 {
    let object = objects::allocate(24 + u64::from(fields) * 8);
    memory::write(object, COUNT, 1);
    memory::write(object, SHAPE, shape(tag, fields));
    memory::write(object, MASK, 0);
    object
}

pub(super) fn shape(tag: u32, fields: u32) -> u64 {
    let shape = Shape {
        kind: Kind::Fields,
        tag: u16::try_from(tag).unwrap_or(0),
        fields,
    };
    shape.word()
}

/// Takes a reference to each object that a node with at most 64 fields holds.
pub(super) fn retain_marked(node: u64) {
    let mut mask = memory::read(node, MASK);
    while mask != 0 {
        objects::retain(objects::field(node, mask.trailing_zeros()));
        mask &= mask - 1;
    }
}

/// A new root with both sides, whose references it takes.
pub(super) fn both(hashed: u64, in_order: u64) -> u64 {
    values::fields(2 << 12, &[hashed, in_order], 0b11)
}

/// An object with fields as one that can change: itself, or a copy, which takes the reference to it. A copy
/// has a reference to each child, so none of them is alone then, and they are copied when they change.
#[inline]
pub(super) fn own(node: u64) -> u64 {
    if objects::is_only(node) {
        node
    } else {
        own_shared(node)
    }
}

/// The copy of a node that somebody else reaches as well.
#[cold]
fn own_shared(node: u64) -> u64 {
    let shape = memory::read(node, SHAPE);
    let fields = u32::try_from(shape >> 32).unwrap_or(0);
    let copy = objects::allocate(24 + u64::from(fields) * 8);
    memory::write(copy, COUNT, 1);
    memory::write(copy, SHAPE, shape);
    memory::write(copy, MASK, memory::read(node, MASK));
    for field in (0..fields).map(objects::field_offset) {
        memory::write(copy, field, memory::read(node, field));
    }
    retain_marked(copy);
    objects::release(node);
    copy
}

/// The record of a map as one that can change: itself, or a copy, which takes the reference to it. Another task
/// can find out the order of the entries at the same time, so that field is read once. What the map keeps of its entries
/// is gone: something about them is another one soon.
#[inline]
pub(super) fn own_map(map: u64) -> u64 {
    if objects::is_only(map) {
        forget(map, LINED);
        map
    } else {
        own_map_shared(map)
    }
}

/// The copy of a map that somebody else reaches as well.
#[cold]
fn own_map_shared(map: u64) -> u64 {
    let [root, count, order] = [ROOT, ENTRIES, ORDER].map(|field| objects::field(map, field));
    let places = once::known(map, PLACES);
    objects::retain(root);
    let mut mask = 1 << ROOT;
    if order > LAST_ORDER_TAG {
        objects::retain(order);
        mask |= 1 << ORDER;
    }
    if let Some(places) = places {
        objects::retain(places);
        mask |= 1 << PLACES;
    }
    let copy = values::fields(0, &[root, count, order, places.unwrap_or(0), 0], mask);
    objects::release(map);
    copy
}

/// A new map, which takes the references to its root and to the order of its keys.
pub(super) fn new_map(root: u64, count: u64, order: u64) -> u64 {
    let of_order = u64::from(order > LAST_ORDER_TAG) << ORDER;
    values::fields(0, &[root, count, order, 0, 0], 1 << ROOT | of_order)
}

/// Lets go of the order of the entries of a map that can change, because it is another one soon.
pub(super) fn forget_places(map: u64) {
    forget(map, PLACES);
}

/// Lets go of what a map that can change found out and kept in a field.
#[inline]
fn forget(map: u64, field: u32) {
    let kept = objects::field(map, field);
    if kept == 0 {
        return;
    }
    objects::set_field(map, field, 0);
    if kept != once::NOTED {
        let mask = memory::read(map, MASK);
        memory::write(map, MASK, mask & !(1 << field));
        objects::drop_reference(kept);
    }
}

/// The two sides of a map: the tree by hashes, and the ordered one if there is one.
#[inline]
pub(super) fn sides(root: u64) -> (u64, Option<u64>) {
    if kind(root) == NodeKind::Both {
        let in_order = objects::field(root, IN_ORDER);
        return (objects::field(root, HASHED), Some(in_order));
    }
    (root, None)
}
