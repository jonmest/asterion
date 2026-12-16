//! Storage for nodes that refer to each other by a small typed index (STD-07).

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::{Index, IndexMut};

/// The position of a `T` in its [`Arena`]. Takes four bytes, also inside an `Option`.
pub struct ArenaIndex<T> {
    /// One more than the position, so that zero is free to mean `None`.
    number: NonZeroU32,
    node: PhantomData<fn() -> T>,
}

const _: () = assert!(size_of::<Option<ArenaIndex<String>>>() == 4, "PAT-03");

impl<T> ArenaIndex<T> {
    /// The index of the last of `count` nodes, or `None` if there are none or too many.
    fn last_of(count: usize) -> Option<Self> {
        let number = NonZeroU32::new(u32::try_from(count).ok()?)?;
        Some(Self {
            number,
            node: PhantomData,
        })
    }

    /// How many nodes were added before this one.
    #[must_use]
    pub fn position(self) -> usize {
        usize::try_from(self.number.get() - 1).unwrap_or(usize::MAX)
    }
}

// Written by hand, because deriving these would require the same of `T`.
impl<T> Clone for ArenaIndex<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ArenaIndex<T> {}

impl<T> PartialEq for ArenaIndex<T> {
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

impl<T> Eq for ArenaIndex<T> {}

impl<T> Hash for ArenaIndex<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.number.hash(state);
    }
}

impl<T> fmt::Debug for ArenaIndex<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.position())
    }
}

/// A growing list of nodes. Nodes are never removed, so an [`ArenaIndex`] stays valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arena<T> {
    nodes: Vec<T>,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self { nodes: Vec::new() }
    }
}

impl<T> Arena<T> {
    /// Stores `node` and returns its index.
    ///
    /// # Panics
    /// If the arena already holds 2^32 - 1 nodes, which no source file can cause: files are smaller
    /// than 4 GiB, and every node stands for some text.
    #[expect(
        clippy::expect_used,
        reason = "cannot happen, as explained under Panics"
    )]
    pub fn alloc(&mut self, node: T) -> ArenaIndex<T> {
        self.nodes.push(node);
        ArenaIndex::last_of(self.nodes.len()).expect("an arena holds fewer than 2^32 nodes")
    }

    /// All nodes with their indices, in the order in which they were stored.
    pub fn iter(&self) -> impl Iterator<Item = (ArenaIndex<T>, &T)> {
        (1..)
            .zip(&self.nodes)
            .filter_map(|(count, node)| Some((ArenaIndex::last_of(count)?, node)))
    }

    /// The number of nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the arena has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// Panics only if the index belongs to another arena.
#[expect(
    clippy::indexing_slicing,
    reason = "arenas never shrink, so their indices stay valid"
)]
impl<T> Index<ArenaIndex<T>> for Arena<T> {
    type Output = T;

    fn index(&self, index: ArenaIndex<T>) -> &T {
        &self.nodes[index.position()]
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "arenas never shrink, so their indices stay valid"
)]
impl<T> IndexMut<ArenaIndex<T>> for Arena<T> {
    fn index_mut(&mut self, index: ArenaIndex<T>) -> &mut T {
        &mut self.nodes[index.position()]
    }
}

#[cfg(test)]
mod tests {
    use super::Arena;

    #[test]
    fn an_index_finds_its_node() {
        let mut arena = Arena::default();
        let first = arena.alloc("first");
        let second = arena.alloc("second");
        arena[first] = "changed";
        assert_eq!((arena[first], arena[second]), ("changed", "second"));
        assert_ne!(first, second);
    }

    #[test]
    fn iteration_gives_the_same_indices() {
        let mut arena = Arena::default();
        let allocated = [arena.alloc('a'), arena.alloc('b')];
        let visited: Vec<_> = arena.iter().map(|(index, _)| index).collect();
        assert_eq!(visited, allocated);
    }
}
