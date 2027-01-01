//! The leaves, which have the entries.

use asterion_runtime_objects::objects;

use crate::maps::hashed::nodes::{self, WIDTH};
use crate::maps::hashed::place::{Class, Hash, Kinds};
use crate::orders::{Compares, Keyed};

/// The fields of a leaf before its entries: the bytes of the hashes. An entry is a key, its value, and its hash next to
/// each other, so that whoever finds a key has the value at hand.
pub(super) const BYTES: u32 = 2;

/// A leaf, as the tag of its shape says it: bits 0 to 4 are the number of entries, bits 5 to 9 the room, bit
/// 10 whether it has values, and bit 11 whether it has hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Leaf {
    pub(super) node: u64,
    pub(super) count: u32,
    pub(super) room: u32,
    pub(super) has: Columns,
    /// The bits of the tag that say what it is: 0, or `SMALL` for that of a small map.
    form: u32,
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

    /// The same with room for values if these are some that need it.
    pub(super) fn with_values_of(self, kinds: Kinds) -> Self {
        Self(self.0 & 2 | Self::new(kinds).0)
    }

    fn count(self) -> u32 {
        1 + (self.0 & 1) + (self.0 >> 1)
    }

    /// Whether an entry is a key and its value, with nothing else between it and the next one.
    pub(super) fn is_key_and_value(self) -> bool {
        self.0 == 1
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

impl Entry {
    /// The key and the value.
    pub(super) fn keyed(&self) -> Keyed {
        Keyed {
            key: self.key,
            value: self.value,
        }
    }
}

/// The room of a leaf that gets this many entries. One without any is that of a new map. It grows in
/// steps of two times, so that a leaf that gains entries is not moved again for each one.
fn room_for(count: u32) -> u32 {
    match count {
        0 => 0,
        1..=2 => 2,
        3..=4 => 4,
        5..=8 => 8,
        _ => WIDTH,
    }
}

impl Leaf {
    #[inline]
    pub(super) fn of(node: u64) -> Self {
        Self::with_tag(node, nodes::tag_of(node))
    }

    /// The leaf whose tag is known already.
    #[inline]
    pub(super) fn with_tag(node: u64, tag: u32) -> Self {
        Self {
            node,
            count: tag & 31,
            room: tag >> 5 & 31,
            has: Columns(tag >> 10 & 3),
            form: tag >> 12 << 12,
        }
    }

    /// A new leaf with room for this many entries.
    pub(super) fn new(count: u32, has: Columns) -> Self {
        Self::with_room(room_for(count), has)
    }

    /// The tag of its shape, as the fields beside the node say it.
    #[inline]
    pub(super) fn tag(self) -> u32 {
        self.form | self.room << 5 | self.has.0 << 10 | self.count
    }

    /// The same for a small map, whose entries are in their order.
    pub(super) fn small(count: u32, has: Columns) -> Self {
        let form = nodes::SMALL;
        Self {
            form,
            ..Self::new(count, has)
        }
    }

    /// A new leaf of the same form and with the same room, which can have other columns.
    pub(super) fn alike(self, has: Columns) -> Self {
        Self {
            form: self.form,
            ..Self::with_room(self.room, has)
        }
    }

    fn with_room(room: u32, has: Columns) -> Self {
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
            form: 0,
        }
    }

    /// The field of the key at a position.
    #[inline]
    pub(super) fn key_field(self, at: u32) -> u32 {
        BYTES + self.has.count() * at
    }

    #[inline]
    pub(super) fn value_field(self, at: u32) -> u32 {
        self.key_field(at) + 1
    }

    fn hash_field(self, at: u32) -> u32 {
        self.key_field(at) + self.has.count() - 1
    }

    #[inline]
    pub(super) fn key(self, at: u32) -> u64 {
        objects::field(self.node, self.key_field(at))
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

    /// What its keys and values are, as the mask says it of the first entry.
    pub(super) fn kinds(self) -> Kinds {
        let keys = u64::from(self.holds_object(self.key_field(0)));
        if !self.has.has_values() {
            return Kinds::new(keys | 4);
        }
        Kinds::new(keys | u64::from(self.holds_object(self.value_field(0))) << 1)
    }

    /// The mask of the node.
    pub(super) fn mask(self) -> u64 {
        objects::mask(self.node)
    }

    /// Writes the mask of the node.
    pub(super) fn set_mask(self, mask: u64) {
        objects::set_mask(self.node, mask);
    }

    /// Whether the mask says that a field holds an object.
    pub(super) fn holds_object(self, field: u32) -> bool {
        self.mask() >> field & 1 != 0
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
        let tag = self.form | self.room << 5 | self.has.0 << 10 | count;
        objects::set_compact_tag(self.node, u16::try_from(tag).unwrap_or(0));
    }

    /// Puts an entry at the end, whose references it takes. There has to be room.
    pub(super) fn push(&mut self, entry: Entry, kinds: Kinds) {
        let at = self.count;
        self.set_byte(at, Hash(entry.hash).byte());
        self.write(at, entry, kinds);
        self.set_count(at + 1);
    }

    /// Writes the entries of a new leaf, whose references it takes, all at once.
    pub(super) fn fill(&mut self, entries: &[Entry], kinds: Kinds) {
        let mut bytes = [0; 2];
        for (at, entry) in (0..).zip(entries) {
            self.write_words(at, *entry);
            if let Some(word) = bytes.get_mut(at / 8) {
                *word |= u64::from(Hash(entry.hash).byte()) << (at % 8 * 8);
            }
        }
        for (field, word) in (0..).zip(bytes) {
            objects::set_field(self.node, field, word);
        }
        self.set_count(u32::try_from(entries.len()).unwrap_or(0));
        let mut of_one = u64::from(kinds.keys() == Class::Object);
        if self.has.has_values() {
            of_one |= u64::from(kinds.values() == Class::Object) << 1;
        }
        let mask = (0..self.count).fold(0, |mask, at| mask | of_one << self.key_field(at));
        objects::set_mask(self.node, mask);
    }

    fn write_words(self, at: usize, entry: Entry) {
        let at = u32::try_from(at).unwrap_or(0);
        objects::set_field(self.node, self.key_field(at), entry.key);
        if self.has.has_values() {
            objects::set_field(self.node, self.value_field(at), entry.value);
        }
        if self.has.has_hashes() {
            objects::set_field(self.node, self.hash_field(at), entry.hash);
        }
    }

    /// Lets go of what is at a position, before it is closed.
    pub(super) fn drop_entry(self, at: u32) {
        let value = self.has.has_values().then(|| self.value_field(at));
        for field in [Some(self.key_field(at)), value].into_iter().flatten() {
            if self.holds_object(field) {
                objects::drop_reference(objects::field(self.node, field));
            }
        }
    }

    /// This leaf, or a smaller one if it has much room. Room comes back only then, so that a map does not get
    /// and give it in turns.
    #[inline]
    pub(super) fn fitting(self) -> Self {
        if self.count > 0 && self.room > 2 && self.count * 8 <= self.room {
            self.shrink()
        } else {
            self
        }
    }

    /// This leaf as a smaller one, with room for only what it has.
    #[cold]
    fn shrink(self) -> Self {
        let form = self.form;
        self.moved(Self {
            form,
            ..Self::new(self.count, self.has)
        })
    }

    /// Takes the entry at `at` off, for a leaf whose keys and values are numbers, so that no mask holds
    /// references that it has to count.
    pub(super) fn remove_number(&mut self, at: u32) {
        let last = self.count.saturating_sub(1);
        if at >= self.count {
            return;
        }
        if at < last {
            let (to_field, to_shift) = (at / 8, at % 8 * 8);
            let (from_field, from_shift) = (last / 8, last % 8 * 8);
            let from_word = objects::field(self.node, from_field);
            let from_byte = from_word >> from_shift & 0xff;
            if to_field == from_field {
                let word = objects::field(self.node, to_field);
                let word = (word & !(0xff << to_shift)) | from_byte << to_shift;
                let word = word & !(0xff << from_shift);
                objects::set_field(self.node, to_field, word);
            } else {
                let word = objects::field(self.node, to_field);
                let word = (word & !(0xff << to_shift)) | from_byte << to_shift;
                objects::set_field(self.node, to_field, word);
                objects::set_field(self.node, from_field, from_word & !(0xff << from_shift));
            }
            let width = self.has.count();
            let from_start = self.key_field(last);
            let to_start = self.key_field(at);
            for part in 0..width {
                let value = objects::field(self.node, from_start + part);
                objects::set_field(self.node, to_start + part, value);
            }
        } else {
            self.set_byte(last, 0);
        }
        self.set_count(last);
    }

    /// Lets go of a leaf whose entries go to others, which get the references to them.
    pub(super) fn given_away(self) {
        if objects::is_only(self.node) {
            nodes::free_shell(self.node);
        } else {
            nodes::retain_marked(self.node);
            objects::release(self.node);
        }
    }

    /// The number of fields that an entry has.
    pub(super) fn stride(self) -> u32 {
        self.has.count()
    }

    /// Puts another value at a position, whose reference it takes, if the leaf has values. The old one can have
    /// been taken out.
    pub(super) fn replace_value(self, at: u32, value: u64, class: Class) {
        if !self.has.has_values() {
            return;
        }
        let field = self.value_field(at);
        if class == Class::Number {
            objects::set_field(self.node, field, value);
            return;
        }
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
        for part in 0..self.has.count() {
            self.move_field(self.key_field(last) + part, self.key_field(at) + part);
        }
        self.set_count(last);
    }

    /// Moves a word and its bit of the mask. If both places are one, nothing is there afterwards.
    fn move_field(self, from: u32, to: u32) {
        let word = objects::field(self.node, from);
        objects::set_field(self.node, to, word);
        let mask = objects::mask(self.node);
        let moved = if from == to { 0 } else { mask >> from & 1 };
        let left = mask & !(1 << from) & !(1 << to);
        objects::set_mask(self.node, left | moved << to);
    }

    /// Makes a gap at a position, into which an entry can be written. There has to be room.
    pub(super) fn open(&mut self, at: u32) {
        let each = self.has.count();
        let start = self.key_field(at);
        for field in (start..self.key_field(self.count)).rev() {
            objects::set_field(self.node, field + each, objects::field(self.node, field));
        }
        let mask = objects::mask(self.node);
        let before = mask & ((1 << start) - 1);
        objects::set_mask(self.node, before | mask >> start << (start + each));
        self.set_count(self.count + 1);
    }

    /// Closes the gap at a position, whose references are gone already, and keeps the order of the others.
    pub(super) fn close_in_order(&mut self, at: u32) {
        let last = self.count.saturating_sub(1);
        let each = self.has.count();
        let start = self.key_field(at);
        for field in start..self.key_field(last) {
            objects::set_field(self.node, field, objects::field(self.node, field + each));
        }
        let mask = objects::mask(self.node);
        let before = mask & ((1 << start) - 1);
        objects::set_mask(self.node, before | mask >> (start + each) << start);
        self.set_count(last);
    }

    /// Writes an entry into a gap, or at the end. It takes the references of the entry.
    pub(super) fn write(self, at: u32, entry: Entry, kinds: Kinds) {
        nodes::store(self.node, self.key_field(at), entry.key, kinds.keys());
        if self.has.has_values() {
            nodes::store(self.node, self.value_field(at), entry.value, kinds.values());
        }
        if self.has.has_hashes() {
            nodes::store(self.node, self.hash_field(at), entry.hash, Class::Number);
        }
    }

    /// This leaf with room for `count` entries, as one that can change: itself, or a new one, which takes the
    /// reference to this one.
    #[inline]
    pub(super) fn own(self, count: u32) -> Self {
        if objects::is_only(self.node) && count <= self.room {
            self
        } else {
            self.own_shared(count)
        }
    }

    /// This leaf with room for `count` entries, in a new object that takes its reference.
    #[cold]
    fn own_shared(self, count: u32) -> Self {
        let form = self.form;
        self.moved(Self {
            form,
            ..Self::new(count, self.has)
        })
    }

    /// Moves the entries into a new leaf with enough room. If somebody else has this one, they stay here too.
    pub(super) fn moved(self, mut to: Self) -> Self {
        for field in 0..self.key_field(self.count) {
            objects::set_field(to.node, field, objects::field(self.node, field));
        }
        objects::set_mask(to.node, objects::mask(self.node));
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
