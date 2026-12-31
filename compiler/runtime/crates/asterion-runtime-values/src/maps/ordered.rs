//! The tree of `SortedMap` and `SortedSet` (TYP-106, decision 0079). A `Map` has one as well, for keys without
//! a hash (`hashed.rs`), and what compiled code calls for a map is for both: the record of a map says which one
//! it is.
//!
//! A map is a record with its root and the number of its entries. A node has two arrays: a leaf has keys
//! and values, and a branch a key for each child, which is not larger than any key in the child and larger
//! than all before it, and the children. All leaves are equally deep. These are the types that
//! `std/core/sorted_map` declares, so everything but finding, putting in, and taking out is written there.
//!
//! The place of an entry is a word: bit 0 says whether the key is there, bits 1 to 6 are the position in
//! the leaf, and each five bits after them the position of the child in a branch, first in the root. It
//! is found first, which can run code of the program. What changes the map only follows it, and cannot
//! fail. So a map that is changed in place is never seen half changed.

mod find;
mod inside;
mod nodes;
mod place;
mod put;
mod remove;
mod take;

pub(crate) use find::{find, value};
pub use find::{leaf, next_leaf};
pub(crate) use inside::{
    Going, empty, entries_of, key_in, length_of, of_few, place_in, put_in_tree, revalued, value_in,
    without_in_tree,
};
pub(crate) use put::put_owned;
pub(crate) use remove::without_owned;
pub(crate) use take::take;

#[cfg(test)]
mod tests;
