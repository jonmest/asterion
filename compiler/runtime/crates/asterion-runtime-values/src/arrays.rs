//! Arrays: new arrays made from others, and changes of an array in place where nothing else refers
//! to it (EXP-07, decision 0022). An array has room for more elements than it has: the room is the
//! number of fields in its shape, the length is in its third word, and the address of its first
//! element in its fourth (decision 0121).

mod base;
mod combine;
mod repeat;
mod shift;
mod sort;

pub use base::{
    concat, concat_owned, concat_owned_wide, element, empty, from_words, insert_owned_wide, length,
    new, push, push_owned, push_owned_wide, remove_owned_wide, reverse, reverse_wide, slice_owned,
    slice_owned_wide, take_owned, take_owned_wide, with, with_owned, with_owned_wide,
};
pub(crate) use base::{copy, kind, of_bytes, of_numbers, share_added, taking, wide_words, words};
pub use combine::{concat_range_owned, flatten, flatten_wide};
pub use repeat::{repeat, repeat_wide};
pub use shift::{insert, insert_owned, remove, remove_owned};
pub use sort::{places, sort_by, sort_by_keys, sort_by_keys_owned, sort_by_owned};
