//! Objects: making them, counting their references, and freeing them, and the memory of arrays.

mod arrays;
mod base;
mod natives;
mod parts;

#[cfg(test)]
pub(crate) use arrays::array_bytes;
pub use arrays::{
    MOST_ELEMENTS, Own, element, elements, hidden, is_secret, kind, length, new_array,
};
pub(crate) use arrays::{bytes_of, each_held};
pub(crate) use base::is_marked;
pub use base::{
    allocate, count, drop_reference, field, field_count, field_offset, is_only, make_static,
    read_cell, release, replace_cell, retain, retain_shared, set_field, share, swap_cell,
    try_allocate,
};
pub use natives::native;
pub use parts::{Behind, MAY_CLOSE, can_close, less_of, some_of};

pub use crate::checks::{alive, bytes_made, sample};
