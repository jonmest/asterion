//! The nodes of the tree, and how one is taken apart and put together again.

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::memory;
use asterion_runtime_objects::objects::{self, Own};

use crate::{arrays, values};

/// The most keys of a node.
pub(super) const WIDTH: u64 = 32;

/// Where a map has its root, and the number of its entries.
pub(super) const ROOT: u32 = 0;
pub(super) const ENTRIES: u32 = 1;

/// The variants of `Node`.
pub(super) const LEAF: u16 = 0;
pub(super) const BRANCH: u16 = 1;

/// The fields of both: the keys, and the values or the children.
pub(super) const KEYS: u32 = 0;
pub(super) const REST: u32 = 1;

/// The variant of a node, as its shape says.
#[inline]
pub(super) fn tag_of(object: u64) -> u16 {
    u16::try_from(Shape::tag_of(memory::read(object, SHAPE))).unwrap_or(0)
}

/// Whether something can be changed in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    /// Nothing else can reach what is around it.
    Alone,
    /// Somebody else can.
    Shared,
}

impl Reach {
    /// Whether the node is reached only from here, where `self` says so of what has it.
    pub(super) fn of(self, object: u64) -> Self {
        if self == Reach::Alone && objects::is_only(object) {
            Reach::Alone
        } else {
            Reach::Shared
        }
    }
}

/// A node that was taken apart. The two arrays have a reference each, which belongs to this.
pub(super) struct Node {
    /// The object, of which this has a reference.
    object: u64,
    reach: Reach,
    pub(super) tag: u16,
    pub(super) keys: u64,
    pub(super) rest: u64,
}

impl Node {
    /// Takes a node apart, whose reference belongs to it from now on. A node that nothing else reaches
    /// gives its arrays away until [`Self::done`]; another one keeps them, so that they are copied when
    /// they change.
    pub(super) fn open(object: u64, around: Reach) -> Self {
        let reach = around.of(object);
        let (keys, rest) = (objects::field(object, KEYS), objects::field(object, REST));
        if reach == Reach::Shared {
            objects::retain(keys);
            objects::retain(rest);
        }
        Self {
            object,
            reach,
            tag: tag_of(object),
            keys,
            rest,
        }
    }

    pub(super) fn length(&self) -> u64 {
        arrays::length(self.keys)
    }

    /// Changes the keys with a function that takes the reference to them and gives one to the new ones.
    pub(super) fn change_keys(&mut self, change: impl FnOnce(u64) -> u64) {
        self.keys = change(self.keys);
    }

    /// The same for the values or children.
    pub(super) fn change_rest(&mut self, change: impl FnOnce(u64) -> u64) {
        self.rest = change(self.rest);
    }

    /// Changes the child at a position with a function that takes the reference to it, gives another node
    /// for it, and says something more.
    pub(super) fn change_child<R>(
        &mut self,
        position: u64,
        change: impl FnOnce(u64, Reach) -> (u64, R),
    ) -> R {
        let child = arrays::element(self.rest, position);
        // The array has no reference to the child while it changes. If others reach this node, `open` took a
        // reference to the array, so it may not change.
        if let Some(mut children) = Own::of(self.rest) {
            let (child, more) = change(child, Reach::Alone);
            children.set(position, child);
            arrays::share_added(&children, position, 1);
            return more;
        }
        objects::retain(child);
        let (child, more) = change(child, Reach::Shared);
        self.change_rest(|children| arrays::with_owned(children, position, child));
        objects::release(child);
        more
    }

    /// The node with these arrays: the object itself if nothing else reaches it, or else a new one.
    pub(super) fn done(self) -> u64 {
        if self.reach == Reach::Shared {
            objects::release(self.object);
            return new(self.tag, self.keys, self.rest);
        }
        for (field, array) in [(KEYS, self.keys), (REST, self.rest)] {
            memory::write(self.object, objects::field_offset(field), array);
            // What tasks share stays shared.
            if objects::count(self.object) < 0 {
                objects::share(array);
            }
        }
        self.object
    }
}

/// A new node, which takes the references to its arrays.
pub(super) fn new(tag: u16, keys: u64, rest: u64) -> u64 {
    values::fields(tag, &[keys, rest], 0b11)
}
