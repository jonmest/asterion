//! The branches, which have a child for some of the next bits of a hash.

use asterion_runtime_objects::objects;

use crate::maps::hashed::nodes::{self, PART, PARTS, WIDTH};
use crate::maps::hashed::place::Class;

/// The fields of a branch: a bit for each part of a hash that has a child, four bits for each part that say
/// which child it is, and then the children, in the order in which they came.
const THERE: u32 = 0;
const WHICH: u32 = 1;
const FIRST_CHILD: u32 = 2;

/// A branch, whose tag has the number of its children in bits 0 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Branch {
    pub(super) node: u64,
}

impl Branch {
    /// A new one with room for this many children.
    pub(super) fn new(children: u32) -> Self {
        let room = children.max(2).next_multiple_of(2);
        let node = nodes::with_fields(1 << 12, FIRST_CHILD + room);
        nodes::store(node, THERE, 0, Class::Number);
        nodes::store(node, WHICH, 0, Class::Number);
        Self { node }
    }

    #[inline]
    pub(super) fn count(self) -> u32 {
        nodes::tag_of(self.node) & 31
    }

    /// The field of the child for a part of a hash.
    #[inline]
    pub(super) fn field_of(self, part: u32) -> Option<u32> {
        let is_there = objects::field(self.node, THERE) >> part & 1 != 0;
        let which = objects::field(self.node, WHICH) >> (part * PART) & (PARTS - 1);
        is_there.then(|| FIRST_CHILD + u32::try_from(which).unwrap_or(0))
    }

    /// The fields of all children.
    pub(super) fn fields(self) -> impl Iterator<Item = u32> + Clone {
        FIRST_CHILD..FIRST_CHILD + self.count()
    }

    pub(super) fn children(self) -> impl Iterator<Item = u64> + Clone {
        self.fields()
            .map(move |field| objects::field(self.node, field))
    }

    /// The parts that have a child.
    pub(super) fn parts(self) -> impl Iterator<Item = u32> {
        let there = objects::field(self.node, THERE);
        (0..WIDTH).filter(move |part| there >> part & 1 != 0)
    }

    fn room(self) -> u32 {
        objects::field_count(self.node) - FIRST_CHILD
    }

    fn set_count(self, count: u32) {
        let tag = u16::try_from(1 << 12 | count).unwrap_or(0);
        objects::set_compact_tag(self.node, tag);
    }

    fn set_which(self, part: u32, which: u32) {
        let shift = part * PART;
        let others = objects::field(self.node, WHICH) & !((PARTS - 1) << shift);
        nodes::store(
            self.node,
            WHICH,
            others | u64::from(which) << shift,
            Class::Number,
        );
    }

    /// This branch with one more child, whose reference it takes. The branch can change.
    pub(super) fn with(self, part: u32, child: u64) -> Self {
        let count = self.count();
        let to = if count < self.room() {
            self
        } else {
            self.moved(count + count.div_ceil(2))
        };
        let there = objects::field(to.node, THERE);
        nodes::store(to.node, THERE, there | 1 << part, Class::Number);
        to.set_which(part, count);
        nodes::store(to.node, FIRST_CHILD + count, child, Class::Object);
        to.set_count(count + 1);
        to
    }

    /// A new branch with another child in place of each.
    pub(super) fn mapped(self, mut change: impl FnMut(u64) -> u64) -> Self {
        let to = Self::new(self.room());
        for field in [THERE, WHICH] {
            objects::set_field(to.node, field, objects::field(self.node, field));
        }
        for field in self.fields() {
            let child = change(objects::field(self.node, field));
            nodes::store(to.node, field, child, Class::Object);
        }
        to.set_count(self.count());
        to
    }

    /// Moves all children into a new branch with more room.
    fn moved(self, room: u32) -> Self {
        let to = Self::new(room.min(WIDTH));
        for field in [THERE, WHICH] {
            nodes::store(
                to.node,
                field,
                objects::field(self.node, field),
                Class::Number,
            );
        }
        for field in self.fields() {
            nodes::store(
                to.node,
                field,
                objects::field(self.node, field),
                Class::Object,
            );
        }
        to.set_count(self.count());
        nodes::free_shell(self.node);
        to
    }

    /// Takes a child off, whose reference goes to the caller. The last child gets its place.
    pub(super) fn close(self, part: u32) {
        let Some(gone) = self.field_of(part) else {
            return;
        };
        let last = FIRST_CHILD + self.count().saturating_sub(1);
        if let Some(moved) = self.parts().find(|part| self.field_of(*part) == Some(last)) {
            self.set_which(moved, gone - FIRST_CHILD);
        }
        objects::set_field(self.node, gone, objects::field(self.node, last));
        let there = objects::field(self.node, THERE);
        nodes::store(self.node, THERE, there & !(1 << part), Class::Number);
        let fields = objects::field_count(self.node);
        let mask = objects::mask_of_fields(self.node, fields);
        objects::set_mask_of_fields(self.node, fields, mask & !(1 << last));
        self.set_count(last - FIRST_CHILD);
    }
}
