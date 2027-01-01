//! The place of a key in a map, as one word.

use asterion_abi::CLOSES;
use asterion_runtime_objects::objects;

use crate::maps::hashed::nodes::{PART, PARTS, WAYS};

/// Where the position in a leaf is, and how many bits it has.
const POSITION: u32 = 5;
const POSITIONS: u64 = 31;
/// Where the hash is, or the place in the ordered tree.
const REST: u32 = 10;
const REST_IN_ORDER: u32 = 5;

/// The bits of a hash that a map uses: those of the way through the branches, and the byte in the leaf above
/// all others. A place with them fits a `usize` of the language, which ends at 2^53 (TYP-45).
pub(super) const HASH_BITS: u32 = 42;
const BYTE: u32 = HASH_BITS - 8;

/// What the keys and values of a map are. The place has it too, so that what follows a place knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Kinds(u64);

/// What a word is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    /// A number, which nobody counts references to.
    Number,
    /// The address of an object.
    Object,
}

impl Class {
    fn of(bit: u64) -> Self {
        if bit == 0 { Self::Number } else { Self::Object }
    }

    /// Takes a reference to a word that is an object.
    pub(super) fn retain(self, word: u64) {
        if self == Self::Object {
            objects::retain(word);
        }
    }
}

impl Kinds {
    /// Bit 0 is set if keys are objects, bit 1 if values are, and bit 2 if all values are `Unit` and need no
    /// room, as in a set.
    pub(super) fn new(bits: u64) -> Self {
        Self(bits & 7)
    }

    /// The kinds of a word about types that compiled code gives: bit `position` says that the
    /// type is an object, and bit `CLOSES + position` says that it may close. An optional object
    /// has only the second bit, and is still an object.
    pub(super) fn from_types(bits: u64) -> Self {
        Self((bits | (bits >> CLOSES)) & 7)
    }

    pub(super) fn keys(self) -> Class {
        Class::of(self.0 & 1)
    }

    pub(super) fn values(self) -> Class {
        Class::of(self.0 & 2)
    }

    pub(super) fn has_values(self) -> bool {
        self.0 & 4 == 0
    }

    pub(super) fn bits(self) -> u64 {
        self.0
    }

    /// The same with numbers as values.
    pub(super) fn keys_alone(self) -> Self {
        Self(self.0 & 5)
    }

    /// As the functions for the ordered tree get them.
    pub(super) fn in_order(self) -> u64 {
        self.0 & 3
    }

    /// Whether keys and values are all numbers, which no mask counts references to.
    pub(super) fn all_numbers(self) -> bool {
        self.0.trailing_zeros() >= 2
    }
}

/// The bits of a hash that a map uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Hash(pub(super) u64);

impl Hash {
    pub(super) fn new(hash: u64) -> Self {
        Self(hash & ((1 << HASH_BITS) - 1))
    }

    /// A hash of which only the byte is known.
    pub(super) fn of_byte(byte: u8) -> Self {
        Self(u64::from(byte) << BYTE)
    }

    /// The byte that a leaf has beside the entry.
    pub(super) fn byte(self) -> u8 {
        u8::try_from(self.0 >> BYTE & 0xff).unwrap_or(0)
    }

    /// The position of the child in a branch with `depth` branches above it.
    pub(super) fn part(self, depth: u32) -> u32 {
        debug_assert!(depth < WAYS);
        u32::try_from(self.0 >> (depth * PART) & (PARTS - 1)).unwrap_or(0)
    }
}

/// Bit 0 says whether the key is there, as in the places of `maps.rs`, and bit 1 whether it belongs into the
/// ordered tree. Three bits are the kinds. Then comes the position in the leaf and the hash, or the place in
/// the ordered tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place(pub(super) u64);

/// Where an entry is, or belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// In the leaf that the hash leads to.
    Hashed,
    /// In the ordered tree, at this place.
    InOrder(u64),
}

impl Place {
    /// The place of a key with this hash that is at a position in its leaf.
    pub(super) fn there(hash: Hash, position: u32, kinds: Kinds) -> Self {
        Self(Self::absent(hash, position, kinds).0 | 1)
    }

    /// The place where a key with this hash belongs. The position counts only for the leaf of a small map.
    pub(super) fn absent(hash: Hash, position: u32, kinds: Kinds) -> Self {
        Self(kinds.0 << 2 | u64::from(position) << POSITION | hash.0 << REST)
    }

    /// The place of a key in the ordered tree, which has this place there.
    pub(super) fn in_order(place: u64, kinds: Kinds) -> Self {
        Self(place & 1 | 2 | kinds.0 << 2 | place >> 1 << REST_IN_ORDER)
    }

    pub(super) fn is_there(self) -> bool {
        self.0 & 1 != 0
    }

    pub(super) fn kinds(self) -> Kinds {
        Kinds::new(self.0 >> 2)
    }

    pub(super) fn side(self) -> Side {
        if self.0 & 2 == 0 {
            Side::Hashed
        } else {
            Side::InOrder(self.0 >> REST_IN_ORDER << 1 | self.0 & 1)
        }
    }

    pub(super) fn hash(self) -> Hash {
        Hash::new(self.0 >> REST)
    }

    pub(super) fn position(self) -> u32 {
        u32::try_from(self.0 >> POSITION & POSITIONS).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hash, Kinds, Place, Side};

    // [TYP-91]
    #[test]
    fn a_place_keeps_what_it_is_made_of_and_fits_a_usize() {
        for bits in 0..8 {
            let kinds = Kinds::new(bits);
            let hash = Hash::new(u64::MAX);
            let place = Place::there(hash, 16, kinds);
            assert!(place.is_there() && place.0 < 1 << 53);
            assert_eq!((place.kinds(), place.side()), (kinds, Side::Hashed));
            assert_eq!((place.position(), place.hash()), (16, hash));
            assert!(!Place::absent(hash, 16, kinds).is_there());

            let inside = 0x0003_0000_1234_5679;
            let place = Place::in_order(inside, kinds);
            assert!(place.is_there());
            assert_eq!(
                (place.kinds(), place.side()),
                (kinds, Side::InOrder(inside))
            );
        }
    }
}
