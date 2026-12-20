//! The functions that compiled code calls, one for each line of the list in `asterion-abi`. They
//! only pass their words on to the rest of the runtime library.

use std::cmp::Ordering;

use asterion_abi::{Kind, NumberType};

use crate::table::Pair;
pub(crate) use crate::tasks::{
    ast_async_alone, ast_async_channel, ast_async_check, ast_async_close, ast_async_lock,
    ast_async_publish, ast_async_publisher, ast_async_receive, ast_async_scope, ast_async_send,
    ast_async_simulate, ast_async_sleep, ast_async_spawn, ast_async_subscribe,
    ast_async_subscribers, ast_async_timeout, ast_async_try_send, ast_async_wait, ast_defer_enter,
    ast_defer_leave, ast_turn_give, ast_turn_new, ast_turn_take,
};
use crate::{
    arrays, caught, clock, console, env, failure, fibers, input, lists, numbers, objects, random,
    system, text,
};

pub(crate) extern "C" fn ast_alloc(bytes: u64) -> u64 {
    objects::allocate(bytes)
}

pub(crate) extern "C" fn ast_release(object: u64) {
    objects::release(object);
}

pub(crate) extern "C" fn ast_retain_shared(object: u64) {
    objects::retain_shared(object);
}

pub(crate) extern "C" fn ast_share(object: u64) {
    objects::share(object);
}

pub(crate) extern "C" fn ast_make_static(object: u64) {
    objects::make_static(object);
}

pub(crate) extern "C" fn ast_handler(handlers: u64, key: u64) -> u64 {
    match find_handler(handlers, key) {
        Some(handler) => {
            objects::retain(handler);
            handler
        }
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
    objects::retain(found);
    found
}

pub(crate) extern "C" fn ast_fiber_new() -> u64 {
    fibers::new()
}

pub(crate) extern "C" fn ast_fiber_start(
    fiber: u64,
    body: u64,
    handlers: u64,
    objects: u64,
) -> Pair {
    let results = if objects == 0 {
        fibers::Results::Numbers
    } else {
        fibers::Results::Objects
    };
    fibers::start(fiber, body, handlers, results)
}

pub(crate) extern "C" fn ast_fiber_resume(fiber: u64, value: u64, objects: u64) -> Pair {
    if objects != 0 {
        objects::retain(value);
    }
    fibers::drive(fiber, Pair { value, status: 0 })
}

pub(crate) extern "C" fn ast_fiber_suspend(fiber: u64, request: u64) -> Pair {
    fibers::put_aside(fiber, request)
}

pub(crate) extern "C" fn ast_fiber_free(fiber: u64) {
    fibers::free(fiber);
}

pub(crate) extern "C" fn ast_catch_panic(body: u64, handlers: u64, objects: u64) -> Pair {
    caught::catch(body, handlers, objects)
}

pub(crate) extern "C" fn ast_row_handlers(handlers: u64, key: u64) -> u64 {
    let found = find_handler(handlers, key).filter(|found| *found != 0);
    let found = found.unwrap_or(handlers);
    objects::retain(found);
    found
}

pub(crate) extern "C" fn ast_print_line(text: u64) {
    console::print(text::bytes(text), console::Ending::Line);
}

pub(crate) extern "C" fn ast_print(text: u64) {
    console::print(text::bytes(text), console::Ending::Nothing);
}

pub(crate) extern "C" fn ast_panic(message: u64) -> u64 {
    if caught::active() {
        objects::retain(message);
        return message;
    }
    failure::panic(&text::string(message))
}

pub(crate) extern "C" fn ast_overflow(number: u64, place: u64) -> u64 {
    let name = NumberType::from_code(number).map_or("?", NumberType::name);
    failure::raise_at(&format!("the result does not fit `{name}`"), place)
}

pub(crate) extern "C" fn ast_division_by_zero(place: u64) -> u64 {
    failure::raise_at("division by zero", place)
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

pub(crate) extern "C" fn ast_float_shown(bits: u64, number: u64) -> u64 {
    text::new(&numbers::float_shown(bits, number))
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

pub(crate) extern "C" fn ast_no_element(position: u64, length: u64, place: u64) -> u64 {
    let count = if length == 1 {
        "1 element".to_owned()
    } else {
        format!("{length} elements")
    };
    failure::raise_at(
        &format!("there is no element at position {position} in an array with {count}"),
        place,
    )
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

pub(crate) extern "C" fn ast_text_split(text: u64, separator: u64) -> u64 {
    text::split(text, separator)
}

pub(crate) extern "C" fn ast_text_split_first(text: u64, separator: u64) -> u64 {
    text::split_first(text, separator)
}

pub(crate) extern "C" fn ast_text_lines(text: u64) -> u64 {
    text::lines(text)
}

pub(crate) extern "C" fn ast_text_trim_start(text: u64) -> u64 {
    text::trim_start(text)
}

pub(crate) extern "C" fn ast_text_trim_end(text: u64) -> u64 {
    text::trim_end(text)
}

pub(crate) extern "C" fn ast_text_join_parts(separator: u64, parts: u64) -> Pair {
    long_text(text::join_parts(separator, parts))
}

pub(crate) extern "C" fn ast_text_repeat(text: u64, count: u64) -> Pair {
    long_text(text::repeat(text, count))
}

/// New text, or a panic if it would have been too long (TYP-62), which comes back only inside
/// `catch_panic`.
fn long_text(made: Option<u64>) -> Pair {
    match made {
        Some(value) => Pair { value, status: 0 },
        None => failure::raised(text::TOO_LONG),
    }
}

pub(crate) extern "C" fn ast_text_reverse(text: u64) -> u64 {
    text::reverse(text)
}

pub(crate) extern "C" fn ast_text_to_upper(text: u64) -> u64 {
    text::to_upper(text)
}

pub(crate) extern "C" fn ast_text_to_lower(text: u64) -> u64 {
    text::to_lower(text)
}

pub(crate) extern "C" fn ast_text_char_count(text: u64) -> u64 {
    text::char_count(text)
}

pub(crate) extern "C" fn ast_text_take(text: u64, count: u64) -> u64 {
    text::take(text, count)
}

pub(crate) extern "C" fn ast_text_skip(text: u64, count: u64) -> u64 {
    text::skip(text, count)
}

pub(crate) extern "C" fn ast_text_pad_start(text: u64, count: u64, fill: u64) -> Pair {
    long_text(text::pad_start(text, count, fill))
}

pub(crate) extern "C" fn ast_text_pad_end(text: u64, count: u64, fill: u64) -> Pair {
    long_text(text::pad_end(text, count, fill))
}

pub(crate) extern "C" fn ast_text_without_start(text: u64, start: u64) -> u64 {
    text::without_start(text, start)
}

pub(crate) extern "C" fn ast_text_without_end(text: u64, end: u64) -> u64 {
    text::without_end(text, end)
}

pub(crate) extern "C" fn ast_text_chars(text: u64) -> u64 {
    text::chars(text)
}

pub(crate) extern "C" fn ast_text_from_chars(characters: u64) -> u64 {
    text::from_chars(characters)
}

pub(crate) extern "C" fn ast_text_bytes(text: u64) -> u64 {
    text::text_bytes(text)
}

pub(crate) extern "C" fn ast_text_from_bytes(bytes: u64) -> u64 {
    text::from_bytes_array(bytes)
}

pub(crate) extern "C" fn ast_char_code(code: u64) -> u64 {
    text::char_code(code)
}

pub(crate) extern "C" fn ast_char_from_code(code: u64) -> u64 {
    text::char_from_code(code)
}

pub(crate) extern "C" fn ast_is_whole_number(text: u64) -> u64 {
    text::is_whole_number(text)
}

pub(crate) extern "C" fn ast_is_decimal_number(text: u64) -> u64 {
    text::is_decimal_number(text)
}

pub(crate) extern "C" fn ast_array_from_list(list: u64, link: u64, objects: u64) -> u64 {
    lists::to_array(list, link, objects)
}

pub(crate) extern "C" fn ast_array_push(array: u64, item: u64, objects: u64) -> u64 {
    arrays::push(array, item, objects)
}

pub(crate) extern "C" fn ast_array_push_owned(array: u64, item: u64, objects: u64) -> u64 {
    arrays::push_owned(array, item, objects)
}

pub(crate) extern "C" fn ast_array_concat(array: u64, others: u64, objects: u64) -> u64 {
    arrays::concat(array, others, objects)
}

pub(crate) extern "C" fn ast_array_concat_owned(array: u64, others: u64, objects: u64) -> u64 {
    arrays::concat_owned(array, others, objects)
}

pub(crate) extern "C" fn ast_array_with(array: u64, position: u64, item: u64) -> u64 {
    arrays::with(array, position, item)
}

pub(crate) extern "C" fn ast_array_with_owned(array: u64, position: u64, item: u64) -> u64 {
    arrays::with_owned(array, position, item)
}

pub(crate) extern "C" fn ast_array_reverse(array: u64) -> u64 {
    arrays::reverse(array)
}

pub(crate) extern "C" fn ast_array_slice(array: u64, from: u64, to: u64) -> u64 {
    arrays::slice(array, from, to)
}

pub(crate) extern "C" fn ast_array_take(array: u64, count: u64) -> u64 {
    arrays::take(array, count)
}

pub(crate) extern "C" fn ast_array_take_owned(array: u64, count: u64) -> u64 {
    arrays::take_owned(array, count)
}

pub(crate) extern "C" fn ast_array_sort_by(array: u64, compare: u64, greater: u64) -> u64 {
    arrays::sort_by(array, compare, greater)
}

pub(crate) extern "C" fn ast_read_line() -> u64 {
    input::read_line()
}

pub(crate) extern "C" fn ast_read_all() -> u64 {
    input::read_all()
}

pub(crate) extern "C" fn ast_env_args() -> u64 {
    env::args()
}

pub(crate) extern "C" fn ast_env_var(name: u64) -> u64 {
    env::var(name)
}

pub(crate) extern "C" fn ast_clock_now() -> u64 {
    clock::now()
}

pub(crate) extern "C" fn ast_random_bytes(count: u64) -> u64 {
    random::bytes(count)
}

pub(crate) extern "C" fn ast_http_call_handler(asked: u64, handler: u64, handlers: u64) -> Pair {
    system::web::call_handler(asked, handler, handlers)
}

pub(crate) extern "C" fn ast_http_asked() -> u64 {
    system::web::asked()
}

pub(crate) extern "C" fn ast_http_answering() -> u64 {
    system::web::answering()
}

pub(crate) extern "C" fn ast_http_kept(stream: u64) -> u64 {
    system::web::kept(stream)
}

pub(crate) extern "C" fn ast_http_keep(stream: u64, bytes: u64) {
    system::web::keep(stream, bytes);
}

pub(crate) extern "C" fn ast_files_open(path: u64, mode: u64) -> Pair {
    system::file_open(path, mode)
}

pub(crate) extern "C" fn ast_files_read(file: u64, count: u64) -> Pair {
    system::file_read(file, count)
}

pub(crate) extern "C" fn ast_files_read_line(file: u64) -> Pair {
    system::file_read_line(file)
}

pub(crate) extern "C" fn ast_files_write(file: u64, bytes: u64) -> Pair {
    system::file_write(file, bytes)
}

pub(crate) extern "C" fn ast_files_seek(file: u64, position: u64) -> Pair {
    system::file_seek(file, position)
}

pub(crate) extern "C" fn ast_files_close(file: u64) {
    system::file_close(file);
}

pub(crate) extern "C" fn ast_files_info(path: u64) -> Pair {
    system::file_info(path)
}

pub(crate) extern "C" fn ast_files_list(path: u64) -> Pair {
    system::file_list(path)
}

pub(crate) extern "C" fn ast_files_create_folder(path: u64) -> Pair {
    system::create_folder(path)
}

pub(crate) extern "C" fn ast_files_rename(from: u64, to: u64) -> Pair {
    system::file_rename(from, to)
}

pub(crate) extern "C" fn ast_files_remove(path: u64) -> Pair {
    system::file_remove(path)
}

pub(crate) extern "C" fn ast_net_listen(address: u64) -> Pair {
    system::net_listen(address)
}

pub(crate) extern "C" fn ast_net_accept(listener: u64) -> Pair {
    system::net_accept(listener)
}

pub(crate) extern "C" fn ast_net_connect(address: u64) -> Pair {
    system::net_connect(address)
}

pub(crate) extern "C" fn ast_net_read(connection: u64, count: u64) -> Pair {
    system::net_read(connection, count)
}

pub(crate) extern "C" fn ast_net_write(connection: u64, bytes: u64) -> Pair {
    system::net_write(connection, bytes)
}

pub(crate) extern "C" fn ast_net_close(connection: u64) {
    system::net_close(connection);
}

pub(crate) extern "C" fn ast_net_stop(listener: u64) {
    system::net_stop(listener);
}

pub(crate) extern "C" fn ast_http_listen(address: u64) -> Pair {
    system::http::listen(address, system::http::Bodies::Whole)
}

pub(crate) extern "C" fn ast_http_next(server: u64) -> Pair {
    system::http::next(server)
}

pub(crate) extern "C" fn ast_http_answer(asked: u64, response: u64) -> Pair {
    system::http::answer(asked, response)
}

pub(crate) extern "C" fn ast_http_stop(server: u64) {
    system::http::stop(server);
}

pub(crate) extern "C" fn ast_http_parts_listen(address: u64) -> Pair {
    system::http::listen(address, system::http::Bodies::InParts)
}

pub(crate) extern "C" fn ast_http_parts_answer(asked: u64, status: u64, headers: u64) -> Pair {
    system::http::answer_parts(asked, status, headers)
}

pub(crate) extern "C" fn ast_http_parts_send(request: u64) -> Pair {
    system::http::send(request)
}

pub(crate) extern "C" fn ast_http_parts_write(writer: u64, bytes: u64) -> Pair {
    system::http::write(writer, bytes)
}

pub(crate) extern "C" fn ast_http_parts_end(writer: u64) -> Pair {
    system::http::end(writer)
}

pub(crate) extern "C" fn ast_http_parts_reply(writer: u64) -> Pair {
    system::http::reply(writer)
}

pub(crate) extern "C" fn ast_http_parts_stop(writer: u64) {
    system::http::stop_writer(writer);
}

pub(crate) extern "C" fn ast_http_open(request: u64) -> Pair {
    system::http::open(request)
}

pub(crate) extern "C" fn ast_http_read(stream: u64, count: u64) -> Pair {
    system::http::read(stream, count)
}

pub(crate) extern "C" fn ast_http_close(stream: u64) {
    system::http::close(stream);
}

pub(crate) extern "C" fn ast_fits(text: u64, number: u64) -> u64 {
    numbers::fits(text, number)
}

pub(crate) extern "C" fn ast_read_integer(text: u64, number: u64) -> u64 {
    numbers::read_integer(text, number)
}

pub(crate) extern "C" fn ast_read_float(text: u64, number: u64) -> u64 {
    numbers::read_float(text, number)
}

pub(crate) extern "C" fn ast_try_convert(value: u64, from: u64, to: u64) -> u64 {
    numbers::try_convert(value, from, to)
}

pub(crate) extern "C" fn ast_float_round(value: u64, number: u64) -> u64 {
    numbers::float_round(value, number)
}

pub(crate) extern "C" fn ast_float_pow(value: u64, power: u64, number: u64) -> u64 {
    numbers::float_pow(value, power, number)
}

pub(crate) extern "C" fn ast_float_sin(value: u64, number: u64) -> u64 {
    numbers::float_sin(value, number)
}

pub(crate) extern "C" fn ast_float_cos(value: u64, number: u64) -> u64 {
    numbers::float_cos(value, number)
}

pub(crate) extern "C" fn ast_float_tan(value: u64, number: u64) -> u64 {
    numbers::float_tan(value, number)
}

pub(crate) extern "C" fn ast_float_exp(value: u64, number: u64) -> u64 {
    numbers::float_exp(value, number)
}

pub(crate) extern "C" fn ast_float_ln(value: u64, number: u64) -> u64 {
    numbers::float_ln(value, number)
}

pub(crate) extern "C" fn ast_shift_too_wide(count: u64, number: u64) -> u64 {
    failure::raise(&numbers::shift_too_wide(count, number))
}

/// The key that links an object of handlers to its parent, where the keys that come after it are
/// looked for (EFF-30).
const PARENT: &[u8] = b"*";

/// The value of the first pair with the key, also in the parents.
pub(crate) fn find_handler(handlers: u64, key: u64) -> Option<u64> {
    let mut handlers = handlers;
    'objects: while handlers != 0 {
        let pairs = objects::field_count(handlers) / 2;
        for pair in 0..pairs {
            let found = objects::field(handlers, pair * 2);
            let value = objects::field(handlers, pair * 2 + 1);
            if found == key || text::bytes(found) == text::bytes(key) {
                return Some(value);
            }
            if text::bytes(found) == PARENT {
                handlers = value;
                continue 'objects;
            }
        }
        return None;
    }
    None
}
