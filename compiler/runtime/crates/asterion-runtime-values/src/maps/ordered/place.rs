//! The place of an entry in the tree of a map, as one word.

/// The bits of the position in a leaf, which is at most the most keys of a leaf.
const POSITION: u32 = 6;
/// The bits of the position of a child in a branch.
const STEP: u32 = 5;
/// Where the way through the branches begins.
const PATH: u32 = 1 + POSITION;

/// Bit 0 says whether the key is there, then comes the position in the leaf, and then the position of the
/// child in each branch, first in the root. A program has it as a `usize`: seven bits and nine branches
/// fit into 2^53 - 1, and a tree of ten levels has more than a hundred million entries at least.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Place {
    word: u64,
    /// How many bits of the word have the way through the branches so far.
    used: u32,
}

/// The way through the branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Path(u64);

/// Where a key is among others, or would be.
#[derive(Debug, Clone, Copy)]
pub(super) struct Found {
    pub(super) position: u64,
    pub(super) is_there: bool,
}

impl Place {
    pub(super) fn new(word: u64) -> Self {
        Self { word, used: 0 }
    }

    /// The place in a child of the branch where this way ends.
    #[must_use]
    pub(super) fn below(self, child: u64) -> Self {
        Self {
            word: self.word | child.unbounded_shl(PATH + self.used),
            used: self.used + STEP,
        }
    }

    /// The place at a position in the leaf where this way ends.
    #[must_use]
    pub(super) fn at(self, found: Found) -> Self {
        Self {
            word: self.word | found.position << 1 | u64::from(found.is_there),
            ..self
        }
    }

    /// The word of the place after this one in the same leaf.
    pub(super) fn after(self) -> u64 {
        self.word + 2
    }

    pub(super) fn word(self) -> u64 {
        self.word
    }

    pub(super) fn is_there(self) -> bool {
        self.word & 1 == 1
    }

    pub(super) fn position(self) -> u64 {
        self.word >> 1 & ((1 << POSITION) - 1)
    }

    pub(super) fn path(self) -> Path {
        Path(self.word >> PATH)
    }
}

impl Path {
    /// The position of the child in the first branch, and the way after it.
    pub(super) fn first(self) -> (u64, Path) {
        (self.0 & ((1 << STEP) - 1), Path(self.0 >> STEP))
    }
}

#[cfg(test)]
mod tests {
    use super::{Found, Place};

    // [TYP-91]
    #[test]
    fn a_place_keeps_its_way_and_its_position() {
        let word = Place::default()
            .below(31)
            .below(4)
            .at(Found {
                position: 32,
                is_there: true,
            })
            .word();
        let place = Place::new(word);
        assert!(place.is_there());
        assert_eq!(place.position(), 32);
        let (first, rest) = place.path().first();
        assert_eq!((first, rest.first().0), (31, 4));
    }
}
