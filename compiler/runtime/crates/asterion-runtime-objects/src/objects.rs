//! Objects: making them, counting their references, and freeing them, and the memory of arrays.

mod arrays;
mod base;
mod natives;
mod parts;

#[cfg(test)]
pub(crate) use arrays::array_bytes;
pub use arrays::{
    MOST_ELEMENTS, Own, element, elements, hidden, is_secret, kind, length, new_array,
    new_array_wide, width,
};
pub(crate) use arrays::{bytes_of, each_held};
pub use base::{
    allocate, allocate_here, count, drop_reference, field, field_count, field_offset, is_only,
    read_cell, release, release_here, replace_cell, retain, retain_shared, set_aside, set_field,
    swap_cell, take_up, try_allocate,
};
pub(crate) use base::{check, is_last, is_marked};

pub use natives::native;
pub use parts::{Behind, MAY_CLOSE, can_close, less_of, some_of};

pub use crate::checks::{alive, blocks_made, bytes_made, sample, texts};
pub use crate::left::{make_static, share};
