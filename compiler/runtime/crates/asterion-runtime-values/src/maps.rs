//! The tree of `Map` and `Set` (TYP-91, decision 0079).
//!
//! A map is a record with its root and the number of its entries. A node has two arrays: a leaf has keys
//! and values, and a branch a key for each child, which is not larger than any key in the child and larger
//! than all before it, and the children. All leaves are equally deep. These are the types that
//! `std/core/map` declares, so everything but finding, putting in, and taking out is written there.
//!
//! The place of an entry is a word: bit 0 says whether the key is there, bits 1 to 6 are the position in
//! the leaf, and each five bits after them the position of the child in a branch, first in the root. It
//! is found first, which can run code of the program. What changes the map only follows it, and cannot
//! fail. So a map that is changed in place is never seen half changed.

mod find;
mod nodes;
mod place;
mod put;
mod remove;
mod take;

pub use find::{find, leaf, next_leaf, value};
pub use put::{put, put_owned};
pub use remove::{without, without_owned};
pub use take::take;

#[cfg(test)]
mod tests;
