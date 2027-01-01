//! The branches, which have a child for some of the next bits of a hash.

use asterion_abi::{MASK, SHAPE};
use asterion_runtime_objects::{memory, objects};

use crate::maps::hashed::nodes::{self, WIDTH};
use crate::maps::hashed::place::Class;

/// A branch, whose tag has the number of its children in bits 0 to 4. Each child is at the field that its
/// part of the hash names, and the mask says which of them are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Branch {
    pub(super) node: u64,
}

impl Branch {
    /// A new one without children.
    pub(super) fn new() -> Self {
        let node = nodes::with_fields(1 << 12, WIDTH);
        for field in 0..WIDTH {
            objects::set_field(node, field, 0);
        }
        Self { node }
    }

    #[inline]
    pub(super) fn count(self) -> u32 {
        nodes::tag_of(self.node) & 31
    }

    /// The child for a part of a hash.
    #[inline]
    pub(super) fn child_of(self, part: u32) -> Option<u64> {
        let child = objects::field(self.node, part);
        (child != 0).then_some(child)
    }

    /// The field of the child for a part of a hash.
    #[inline]
    pub(super) fn field_of(self, part: u32) -> Option<u32> {
        self.child_of(part).map(|_| part)
    }

    /// The fields of all children, in the order of the parts.
    pub(super) fn fields(self) -> impl Iterator<Item = u32> + Clone {
        self.parts()
    }

    pub(super) fn children(self) -> impl Iterator<Item = u64> + Clone {
        self.fields()
            .map(move |field| objects::field(self.node, field))
    }

    /// The parts that have a child.
    pub(super) fn parts(self) -> impl Iterator<Item = u32> + Clone {
        let mask = memory::read(self.node, MASK);
        (0..WIDTH).filter(move |part| mask >> part & 1 != 0)
    }

    fn set_count(self, count: u32) {
        memory::write(self.node, SHAPE, nodes::shape(1 << 12 | count, WIDTH));
    }

    /// This branch with one more child, whose reference it takes.
    pub(super) fn with(self, part: u32, child: u64) -> Self {
        let count = self.count();
        nodes::store(self.node, part, child, Class::Object);
        self.set_count(count.saturating_add(1).min(WIDTH));
        self
    }

    /// A new branch with another child in place of each.
    pub(super) fn mapped(self, mut change: impl FnMut(u64) -> u64) -> Self {
        let to = Self::new();
        for part in self.parts() {
            let child = change(objects::field(self.node, part));
            nodes::store(to.node, part, child, Class::Object);
        }
        to.set_count(self.count());
        to
    }

    /// Takes a child off, whose reference goes to the caller.
    pub(super) fn close(self, part: u32) {
        if self.field_of(part).is_none() {
            return;
        }
        objects::set_field(self.node, part, 0);
        let mask = memory::read(self.node, MASK);
        memory::write(self.node, MASK, mask & !(1 << part));
        self.set_count(self.count().saturating_sub(1));
    }
}
