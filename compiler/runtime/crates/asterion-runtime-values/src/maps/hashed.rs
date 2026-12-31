//! The tree of `Map` and `Set`, in which a key is found by its hash (TYP-91, decision 0115).
//!
//! A map is a record with its root, the number of its entries, and the order of its keys: how they are
//! compared and hashed. The first entry that is put in brings the order, so a loop over the map can sort its
//! entries, which is the only way in which anybody sees them.
//!
//! - A **small map** is one leaf with up to 16 entries in the order of their keys, which is found without a hash
//!   (`small.rs`).
//! - In a larger one, a **leaf** has up to 16 entries in no order, with one byte of the hash of each beside them, so
//!   that a search looks at one key and seldom at two.
//! - A **branch** has up to 16 children, by four bits of the hash, and one word that says which are there.
//! - Beside them, a map can have a **tree in the order of the keys**, that of `SortedMap` (`ordered.rs`). It has
//!   the keys without a hash, and those for which there is no room at the end of the longest way through the
//!   branches. So keys that somebody made to have the same hash are found as fast as in a `SortedMap`.
//!
//! The first walk through a map that is not small finds out the order of its entries, and the map keeps it
//! (`walks/order.rs`).
//!
//! Leaves and branches are ordinary objects with fields, and their mask says exactly which fields hold an
//! object. So what frees, shares, and checks objects knows nothing of maps, and a value can be taken out of
//! its place and put back later.
//!
//! As in `ordered.rs`, the place of a key is found first, which can run code of the program, and what changes the
//! map follows the place and cannot fail. For that, a leaf keeps the hashes of its keys if only code of the
//! program can hash them.

mod branches;
mod collect;
mod find;
mod leaves;
mod nodes;
mod place;
mod put;
mod remove;
mod small;
mod take;
mod walks;

pub(crate) use collect::{collected, like};
pub(crate) use find::{find, key, value};
pub(crate) use nodes::is_hashed;
pub(crate) use put::put_owned;
pub(crate) use remove::without_owned;
pub(crate) use take::take;
pub(crate) use walks::{entries, picked, revalued, unsorted, walk, walk_on};

#[cfg(test)]
mod tests;
