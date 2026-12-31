//! Maps and sets: the tree in which a key is found by its hash, and the one in the order of the keys (TYP-91,
//! TYP-106).

mod calls;
mod hashed;
pub mod hashes;
mod ordered;

pub use calls::{
    collected, entries, find, key, like, picked, put_owned, revalued, take, unsorted, value, walk,
    walk_on, without_owned,
};
pub use ordered::{leaf, next_leaf};
