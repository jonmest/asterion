//! Objects: making them, counting their references, and freeing them, and the memory of arrays.

mod arrays;
mod base;

pub(crate) use arrays::array_bytes;
pub use arrays::{MOST_ELEMENTS, Own, element, elements, hidden, length, new_array};
pub(crate) use base::is_marked;
pub use base::{
    allocate, count, drop_reference, field, field_count, field_offset, is_only, make_static,
    read_cell, release, replace_cell, retain, retain_shared, set_field, share, swap_cell,
    try_allocate,
};

pub use crate::checks::{alive, bytes_made, sample, texts};
