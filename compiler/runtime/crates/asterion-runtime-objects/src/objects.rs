//! Objects: making them, counting their references, and freeing them, and the memory of arrays.

mod arrays;
mod base;
mod cells;
mod freeing;
pub(crate) mod header;
mod natives;
mod parts;
mod release;

#[cfg(test)]
pub(crate) use arrays::array_bytes;
pub use arrays::{
    MOST_ELEMENTS, Own, element, elements, hidden, is_secret, kind, length, new_array,
    new_array_wide, width,
};
pub(crate) use arrays::{bytes_of, each_held, holds_nothing as array_holds_nothing};
pub(crate) use base::check;
pub use base::{
    allocate, allocate_here, count, field, field_count, field_offset, is_only, read_cell,
    replace_cell, retain, retain_many, retain_shared, set_aside, set_field, swap_cell, take_up,
    try_allocate,
};
pub use cells::{read_cell_word, replace_cell_word, swap_cell_word};
pub use header::{
    compact_tag, is_fields_with, is_marked, is_marked_of_fields, kind as kind_of, mask,
    mask_of_fields, set_compact_tag, set_kind, set_mark, set_mark_compact, set_mask,
    set_mask_of_fields, set_shape, shape as shape_of, tag as tag_of, write as write_header,
    write_plain_header,
};
pub use release::{drop_reference, release, release_here};

pub use natives::native;
pub use parts::{Behind, MAY_CLOSE, can_close, less_of, some_of};

pub use crate::checks::{alive, blocks_made, bytes_made, sample, texts};
pub use crate::left::{make_static, share};
