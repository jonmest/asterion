//! The leaves, which have the entries.

use asterion_abi::{MASK, SHAPE};
use asterion_runtime_objects::{memory, objects};

use crate::maps::hashed::nodes::{self, WIDTH};
use crate::maps::hashed::place::{Class, Hash, Kinds};
use crate::orders::Compares;

/// The fields of a leaf before its keys: the bytes of the hashes.
const BYTES: u32 = 2;

/// A leaf, as the tag of its shape says it: bits 0 to 4 are the number of entries, bits 5 to 9 the room, bit
/// 10 whether it has values, and bit 11 whether it has hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Leaf {
    pub(super) node: u64,
    pub(super) count: u32,
    pub(super) room: u32,
    pub(super) has: Columns,
}

/// What a leaf has beside the keys, as bits: 1 for values, and 2 for hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Columns(u32);

impl Columns {
    fn new(kinds: Kinds) -> Self {
        Self(u32::from(kinds.has_values()))
    }

    /// Those of a leaf with keys that have this order. It keeps the hashes that only code of the program can
    /// make.
    pub(super) fn for_keys<Order: Compares>(kinds: Kinds) -> Self {
        let hashes = if Order::KEEPS_HASHES { 2 } else { 0 };
        Self(Self::new(kinds).0 | hashes)
    }

    /// Those of a leaf that never gets an entry.
    pub(super) fn none() -> Self {
        Self(0)
    }

    fn count(self) -> u32 {
        1 + (self.0 & 1) + (self.0 >> 1)
    }

    pub(super) fn has_values(self) -> bool {
        self.0 & 1 != 0
    }

    pub(super) fn has_hashes(self) -> bool {
        self.0 & 2 != 0
    }
}

/// An entry on its way from one leaf to another.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Entry {
    pub(super) key: u64,
    pub(super) value: u64,
    pub(super) hash: u64,
}

/// The room of a leaf that gets this many entries. One without any is that of a new map.
fn room_for(count: u32) -> u32 {
    match count {
        0..=2 => count,
        3..=8 => count.next_multiple_of(2),
        9..=12 => 12,
        _ => WIDTH,
    }
}

/// The field of the key at a position of a leaf.
#[inline]
pub(super) fn key_field(at: u32) -> u32 {
    BYTES + at
}

impl Leaf {
    #[inline]
    pub(super) fn of(node: u64) -> Self {
        let tag = nodes::tag_of(node);
        Self {
            node,
            count: tag & 31,
            room: tag >> 5 & 31,
            has: Columns(tag >> 10 & 3),
        }
    }

    /// A new leaf with room for this many entries.
    pub(super) fn new(count: u32, has: Columns) -> Self {
        let room = room_for(count);
        let fields = BYTES + room * has.count();
        let node = nodes::with_fields(room << 5 | has.0 << 10, fields);
        for field in 0..BYTES {
            objects::set_field(node, field, 0);
        }
        Self {
            node,
            count: 0,
            room,
            has,
        }
    }

    #[inline]
    pub(super) fn value_field(self, at: u32) -> u32 {
        BYTES + self.room + at
    }

    fn hash_field(self, at: u32) -> u32 {
        BYTES + self.room * (self.has.count() - 1) + at
    }

    #[inline]
    pub(super) fn key(self, at: u32) -> u64 {
        objects::field(self.node, key_field(at))
    }

    /// The value at a position, or `Unit` if there is no room for values.
    #[inline]
    pub(super) fn value(self, at: u32) -> u64 {
        if self.has.has_values() {
            objects::field(self.node, self.value_field(at))
        } else {
            0
        }
    }

    /// The hash at a position, if the leaf keeps them.
    #[inline]
    pub(super) fn hash(self, at: u32) -> Option<Hash> {
        let has = self.has.has_hashes();
        has.then(|| Hash(objects::field(self.node, self.hash_field(at))))
    }

    /// Whether the mask says that a field holds an object.
    pub(super) fn holds_object(self, field: u32) -> bool {
        memory::read(self.node, MASK) >> field & 1 != 0
    }

    /// The bytes of the hashes, eight in each word.
    #[inline]
    pub(super) fn bytes(self) -> [u64; 2] {
        [0, 1].map(|field| objects::field(self.node, field))
    }

    pub(super) fn byte(self, at: u32) -> u8 {
        let [first, second] = self.bytes();
        let word = if at < 8 { first } else { second };
        u8::try_from(word >> (at % 8 * 8) & 0xff).unwrap_or(0)
    }

    fn set_byte(self, at: u32, byte: u8) {
        let (field, shift) = (at / 8, at % 8 * 8);
        let word = objects::field(self.node, field) & !(0xff << shift);
        let word = word | u64::from(byte) << shift;
        objects::set_field(self.node, field, word);
    }

    fn set_count(&mut self, count: u32) {
        self.count = count;
        let tag = self.room << 5 | self.has.0 << 10 | count;
        let fields = BYTES + self.room * self.has.count();
        memory::write(self.node, SHAPE, nodes::shape(tag, fields));
    }

    /// Puts an entry at the end, whose references it takes. There has to be room.
    pub(super) fn push(&mut self, entry: Entry, kinds: Kinds) {
        let at = self.count;
        let hash = Hash(entry.hash);
        self.set_byte(at, hash.byte());
        nodes::store(self.node, key_field(at), entry.key, kinds.keys());
        if self.has.has_values() {
            let field = self.value_field(at);
            nodes::store(self.node, field, entry.value, kinds.values());
        }
        if self.has.has_hashes() {
            nodes::store(self.node, self.hash_field(at), entry.hash, Class::Number);
        }
        self.set_count(at + 1);
    }

    /// Puts another value at a position, whose reference it takes, if the leaf has values. The old one can have
    /// been taken out.
    pub(super) fn replace_value(self, at: u32, value: u64, class: Class) {
        if !self.has.has_values() {
            return;
        }
        let field = self.value_field(at);
        let old = objects::field(self.node, field);
        let had_old = self.holds_object(field);
        nodes::store(self.node, field, value, class);
        if had_old {
            objects::drop_reference(old);
        }
    }

    /// Takes the last entry off, with the references that the leaf had to it, and puts it at `at` in place of
    /// the one there, whose references are gone already.
    pub(super) fn close(&mut self, at: u32) {
        let last = self.count.saturating_sub(1);
        let byte = self.byte(last);
        self.set_byte(at, byte);
        self.set_byte(last, 0);
        for column in 0..self.has.count() {
            let start = BYTES + self.room * column;
            self.move_field(start + last, start + at);
        }
        self.set_count(last);
    }

    /// Moves a word and its bit of the mask. If both places are one, nothing is there afterwards.
    fn move_field(self, from: u32, to: u32) {
        let word = objects::field(self.node, from);
        objects::set_field(self.node, to, word);
        let mask = memory::read(self.node, MASK);
        let moved = if from == to { 0 } else { mask >> from & 1 };
        let left = mask & !(1 << from) & !(1 << to);
        memory::write(self.node, MASK, left | moved << to);
    }

    /// This leaf with room for `count` entries, as one that can change: itself, or a new one, which takes the
    /// reference to this one.
    pub(super) fn own(self, count: u32) -> Self {
        if objects::is_only(self.node) && count <= self.room {
            return self;
        }
        self.moved(Self::new(count, self.has))
    }

    /// Moves the entries into a new leaf with enough room. If somebody else has this one, they stay here too.
    pub(super) fn moved(self, mut to: Self) -> Self {
        let mask = memory::read(self.node, MASK);
        let mut moved = 0;
        for column in 0..self.has.count() {
            let (from, start) = (BYTES + self.room * column, BYTES + to.room * column);
            for at in 0..self.count {
                let word = objects::field(self.node, from + at);
                objects::set_field(to.node, start + at, word);
            }
            let bits = mask >> from & ((1 << self.count) - 1);
            moved |= bits << start;
        }
        for (field, word) in (0..).zip(self.bytes()) {
            objects::set_field(to.node, field, word);
        }
        memory::write(to.node, MASK, moved);
        to.set_count(self.count);
        if objects::is_only(self.node) {
            nodes::free_shell(self.node);
        } else {
            nodes::retain_marked(to.node);
            objects::release(self.node);
        }
        to
    }

    /// The entries, without a change of their counts. Of a hash that the leaf does not keep, only the byte is
    /// there.
    pub(super) fn entries(self) -> impl Iterator<Item = Entry> {
        (0..self.count).map(move |at| Entry {
            key: self.key(at),
            value: self.value(at),
            hash: self
                .hash(at)
                .unwrap_or_else(|| Hash::of_byte(self.byte(at)))
                .0,
        })
    }
}
