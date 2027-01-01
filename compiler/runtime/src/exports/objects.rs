//! What compiled code calls for objects, their counts, and the objects of handlers.

use asterion_runtime_objects::objects;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{handlers, text};

pub(crate) extern "C" fn ast_alloc(bytes: u64) -> u64 {
    objects::allocate_here(bytes)
}

pub(crate) extern "C" fn ast_release(object: u64) {
    objects::release_here(object);
}

pub(crate) extern "C" fn ast_retain(object: u64) {
    objects::retain(object);
}

pub(crate) extern "C" fn ast_drop(object: u64) {
    objects::drop_reference(object);
}

pub(crate) extern "C" fn ast_retain_shared(object: u64) {
    objects::retain_shared(object);
}

pub(crate) extern "C" fn ast_share(object: u64) {
    objects::share(object);
}

pub(crate) extern "C" fn ast_cell_swap(cell: u64, value: u64) -> u64 {
    objects::retain(value);
    objects::swap_cell(cell, value)
}

pub(crate) extern "C" fn ast_cell_read(cell: u64) -> u64 {
    objects::read_cell(cell)
}

pub(crate) extern "C" fn ast_cell_replace(cell: u64, before: u64, after: u64) -> u64 {
    u64::from(objects::replace_cell(cell, before, after))
}

pub(crate) extern "C" fn ast_cell_swap_word(cell: u64, value: u64) -> u64 {
    objects::swap_cell_word(cell, value)
}

pub(crate) extern "C" fn ast_cell_read_word(cell: u64) -> u64 {
    objects::read_cell_word(cell)
}

pub(crate) extern "C" fn ast_cell_replace_word(cell: u64, before: u64, after: u64) -> u64 {
    u64::from(objects::replace_cell_word(cell, before, after))
}

pub(crate) extern "C" fn ast_make_static(object: u64) {
    objects::make_static(object);
}

pub(crate) extern "C" fn ast_handler(handlers: u64, key: u64) -> u64 {
    match handlers::find(handlers, key) {
        Some(handler) => handler,
        None => failure::panic(&format!("no handler for `{}`", text::string(key))),
    }
}

pub(crate) extern "C" fn ast_callee_handlers(handlers: u64, key: u64) -> u64 {
    let pairs = objects::field_count(handlers) / 2;
    let mut found = handlers;
    for pair in 0..pairs {
        if text::bytes(objects::field(handlers, pair * 2)) == text::bytes(key) {
            let value = objects::field(handlers, pair * 2 + 1);
            if value != 0 {
                found = value;
            }
            break;
        }
    }
    found
}

pub(crate) extern "C" fn ast_row_handlers(handlers: u64, key: u64) -> u64 {
    let found = handlers::find(handlers, key).filter(|found| *found != 0);
    found.unwrap_or(handlers)
}
