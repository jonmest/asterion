//! The functions that compiled code calls, one for each line of the list in `asterion-abi`. They
//! only pass their words on to the rest of the runtime library.

use std::cmp::Ordering;

use asterion_abi::{Kind, NumberType};

use crate::{console, failure, numbers, objects, text};

pub(crate) extern "C" fn ast_alloc(bytes: u64) -> u64 {
    objects::allocate(bytes)
}

pub(crate) extern "C" fn ast_release(object: u64) {
    objects::release(object);
}

pub(crate) extern "C" fn ast_retain_shared(object: u64) {
    objects::retain_shared(object);
}

pub(crate) extern "C" fn ast_make_static(object: u64) {
    objects::make_static(object);
}

pub(crate) extern "C" fn ast_handler(handlers: u64, key: u64) -> u64 {
    let pairs = objects::field_count(handlers) / 2;
    for pair in 0..pairs {
        let found = objects::field(handlers, pair * 2);
        if found == key || text::bytes(found) == text::bytes(key) {
            let handler = objects::field(handlers, pair * 2 + 1);
            objects::retain(handler);
            return handler;
        }
    }
    failure::panic(&format!("no handler for `{}`", text::string(key)))
}

pub(crate) extern "C" fn ast_print_line(text: u64) {
    console::print(text::bytes(text), console::Ending::Line);
}

pub(crate) extern "C" fn ast_print(text: u64) {
    console::print(text::bytes(text), console::Ending::Nothing);
}

pub(crate) extern "C" fn ast_panic(message: u64) -> ! {
    failure::panic(&text::string(message))
}

pub(crate) extern "C" fn ast_overflow(number: u64, place: u64) -> ! {
    let name = NumberType::from_code(number).map_or("?", NumberType::name);
    failure::panic_at(&format!("the result does not fit `{name}`"), place)
}

pub(crate) extern "C" fn ast_division_by_zero(place: u64) -> ! {
    failure::panic_at("division by zero", place)
}

pub(crate) extern "C" fn ast_text_join(left: u64, right: u64) -> u64 {
    text::join(left, right)
}

pub(crate) extern "C" fn ast_integer_text(value: u64, number: u64) -> u64 {
    text::new(&numbers::integer_text(value, number))
}

pub(crate) extern "C" fn ast_float_text(bits: u64, number: u64) -> u64 {
    text::new(&numbers::float_text(bits, number))
}

pub(crate) extern "C" fn ast_char_text(code: u64) -> u64 {
    let character = u32::try_from(code).ok().and_then(char::from_u32);
    text::new(&character.unwrap_or(char::REPLACEMENT_CHARACTER).to_string())
}

pub(crate) extern "C" fn ast_text_equal(left: u64, right: u64) -> u64 {
    u64::from(text::bytes(left) == text::bytes(right))
}

pub(crate) extern "C" fn ast_text_compare(left: u64, right: u64) -> u64 {
    match text::bytes(left).cmp(text::bytes(right)) {
        Ordering::Less => u64::MAX,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

pub(crate) extern "C" fn ast_array_new(length: u64, objects: u64) -> u64 {
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    objects::new_array(length, kind)
}

pub(crate) extern "C" fn ast_no_element(position: u64, length: u64) -> ! {
    let count = if length == 1 {
        "1 element".to_owned()
    } else {
        format!("{length} elements")
    };
    failure::panic(&format!(
        "there is no element at position {position} in an array with {count}"
    ))
}

pub(crate) extern "C" fn ast_float_remainder(left: u64, right: u64, number: u64) -> u64 {
    numbers::float_remainder(left, right, number)
}

pub(crate) extern "C" fn ast_text_contains(text: u64, part: u64) -> u64 {
    u64::from(text::find(text::bytes(text), text::bytes(part)).is_some())
}

pub(crate) extern "C" fn ast_text_starts_with(text: u64, part: u64) -> u64 {
    u64::from(text::bytes(text).starts_with(text::bytes(part)))
}

pub(crate) extern "C" fn ast_text_ends_with(text: u64, part: u64) -> u64 {
    u64::from(text::bytes(text).ends_with(text::bytes(part)))
}

pub(crate) extern "C" fn ast_text_replace(text: u64, part: u64, by: u64) -> u64 {
    text::replace(text, part, by)
}

pub(crate) extern "C" fn ast_quote(text: u64) -> u64 {
    text::new(&text::quote(&text::string(text)))
}

pub(crate) extern "C" fn ast_quote_character(code: u64) -> u64 {
    let character = u32::try_from(code).ok().and_then(char::from_u32);
    text::new(&text::quote_character(
        character.unwrap_or(char::REPLACEMENT_CHARACTER),
    ))
}
