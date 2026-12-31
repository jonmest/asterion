//! Arrays: new arrays made from others, and changes of an array in place where nothing else refers
//! to it (EXP-07, decision 0022). An array has room for more elements than it has: the room is the
//! number of fields in its shape, the length is in its third word, and the address of its first
//! element in its fourth (decision 0121).

mod base;
mod shift;
mod sort;

pub use base::{
    concat, concat_owned, element, empty, length, new, push, push_owned, reverse, slice, take,
    take_owned, with, with_owned,
};
pub(crate) use base::{copy, kind, of_bytes, of_numbers, share_added, taking, words};
pub use shift::{insert, insert_owned, remove, remove_owned};
pub use sort::{places, sort_by};
