//! What compiled code calls for arrays, and for maps, whose trees are made of them (TYP-91).

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::maps::{self, hashes};
use asterion_runtime_values::{arrays, lists, places, text};

pub(crate) extern "C" fn ast_array_new(length: u64, objects: u64) -> u64 {
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    objects::new_array(length, kind)
}

pub(crate) extern "C" fn ast_array_with_room(count: u64) -> u64 {
    arrays::empty(count)
}

pub(crate) extern "C" fn ast_array_repeat(item: u64, count: u64, objects: u64) -> u64 {
    arrays::repeat(item, count, objects)
}

pub(crate) extern "C" fn ast_array_repeat_wide(first: u64, second: u64, count: u64) -> u64 {
    arrays::repeat_wide(first, second, count)
}

pub(crate) extern "C" fn ast_array_new_wide(length: u64) -> u64 {
    objects::new_array_wide(length)
}

pub(crate) extern "C" fn ast_array_push_owned_wide(array: u64, first: u64, second: u64) -> u64 {
    arrays::push_owned_wide(array, first, second)
}

pub(crate) extern "C" fn ast_array_concat_owned_wide(array: u64, others: u64) -> u64 {
    arrays::concat_owned_wide(array, others)
}

pub(crate) extern "C" fn ast_array_with_owned_wide(
    array: u64,
    position: u64,
    first: u64,
    second: u64,
) -> u64 {
    arrays::with_owned_wide(array, position, first, second)
}

pub(crate) extern "C" fn ast_array_reverse_wide(array: u64) -> u64 {
    arrays::reverse_wide(array)
}

pub(crate) extern "C" fn ast_array_slice_owned_wide(array: u64, from: u64, to: u64) -> u64 {
    arrays::slice_owned_wide(array, from, to)
}

pub(crate) extern "C" fn ast_array_take_owned_wide(array: u64, count: u64) -> u64 {
    arrays::take_owned_wide(array, count)
}

pub(crate) extern "C" fn ast_array_insert_owned_wide(
    array: u64,
    position: u64,
    first: u64,
    second: u64,
) -> u64 {
    arrays::insert_owned_wide(array, position, first, second)
}

pub(crate) extern "C" fn ast_array_remove_owned_wide(array: u64, position: u64) -> u64 {
    arrays::remove_owned_wide(array, position)
}

pub(crate) extern "C" fn ast_array_from_list_wide(list: u64, link: u64) -> u64 {
    lists::to_array_wide(list, link)
}

pub(crate) extern "C" fn ast_array_from_list(list: u64, link: u64, objects: u64) -> u64 {
    lists::to_array(list, link, objects)
}

pub(crate) extern "C" fn ast_array_from_list_reversed_wide(list: u64, link: u64) -> u64 {
    lists::to_array_reversed_wide(list, link)
}

pub(crate) extern "C" fn ast_array_from_list_reversed(
    list: u64,
    link: u64,
    objects: u64,
) -> u64 {
    lists::to_array_reversed(list, link, objects)
}

pub(crate) extern "C" fn ast_array_flatten(array: u64, objects: u64) -> u64 {
    arrays::flatten(array, objects)
}

pub(crate) extern "C" fn ast_array_flatten_wide(array: u64) -> u64 {
    arrays::flatten_wide(array)
}

pub(crate) extern "C" fn ast_array_concat_range_owned(
    array: u64,
    others: u64,
    from: u64,
    to: u64,
    objects: u64,
) -> u64 {
    arrays::concat_range_owned(array, others, from, to, objects)
}

pub(crate) extern "C" fn ast_array_push_owned(array: u64, item: u64, objects: u64) -> u64 {
    arrays::push_owned(array, item, objects)
}

pub(crate) extern "C" fn ast_array_concat_owned(array: u64, others: u64, objects: u64) -> u64 {
    arrays::concat_owned(array, others, objects)
}

pub(crate) extern "C" fn ast_array_with_owned(array: u64, position: u64, item: u64) -> u64 {
    arrays::with_owned(array, position, item)
}

pub(crate) extern "C" fn ast_array_reverse(array: u64) -> u64 {
    arrays::reverse(array)
}

pub(crate) extern "C" fn ast_array_slice_owned(
    array: u64,
    from: u64,
    to: u64,
    objects: u64,
) -> u64 {
    arrays::slice_owned(array, from, to, objects)
}

pub(crate) extern "C" fn ast_array_take_owned(array: u64, count: u64, objects: u64) -> u64 {
    arrays::take_owned(array, count, objects)
}

pub(crate) extern "C" fn ast_array_insert_owned(
    array: u64,
    position: u64,
    item: u64,
    objects: u64,
) -> u64 {
    arrays::insert_owned(array, position, item, objects)
}

pub(crate) extern "C" fn ast_array_remove_owned(array: u64, position: u64) -> u64 {
    arrays::remove_owned(array, position)
}

pub(crate) extern "C" fn ast_array_places(
    array: u64,
    compare: u64,
    descending: u64,
    how: u64,
) -> Pair {
    arrays::places(array, compare, descending, how)
}

pub(crate) extern "C" fn ast_empty_place(object: u64, path: u64, position: u64) {
    places::empty(object, path, position);
}

pub(crate) extern "C" fn ast_array_sort_by(
    array: u64,
    order: u64,
    descending: u64,
    how: u64,
) -> Pair {
    arrays::sort_by(array, order, descending, how)
}

pub(crate) extern "C" fn ast_array_sort_by_owned(
    array: u64,
    order: u64,
    descending: u64,
    how: u64,
) -> u64 {
    arrays::sort_by_owned(array, order, descending, how)
}

pub(crate) extern "C" fn ast_array_sort_by_keys(
    array: u64,
    keys: u64,
    order: u64,
    descending: u64,
    how: u64,
) -> Pair {
    arrays::sort_by_keys(array, keys, order, descending, how)
}

pub(crate) extern "C" fn ast_array_sort_by_keys_owned(
    array: u64,
    keys: u64,
    order: u64,
    descending: u64,
    how: u64,
) -> u64 {
    arrays::sort_by_keys_owned(array, keys, order, descending, how)
}

pub(crate) extern "C" fn ast_map_find(map: u64, key: u64, compare: u64, how: u64) -> Pair {
    maps::find(map, key, compare, how)
}

pub(crate) extern "C" fn ast_map_value(map: u64, place: u64, _objects: u64) -> u64 {
    maps::value(map, place)
}

pub(crate) extern "C" fn ast_map_hold(map: u64) -> u64 {
    map
}

pub(crate) extern "C" fn ast_map_take(map: u64, place: u64, objects: u64) -> u64 {
    maps::take(map, place, objects)
}

pub(crate) extern "C" fn ast_map_put_owned(
    map: u64,
    place: u64,
    key: u64,
    value: u64,
    kinds: u64,
) -> u64 {
    maps::put_owned(map, place, key, value, kinds)
}

pub(crate) extern "C" fn ast_map_without_owned(map: u64, place: u64) -> u64 {
    maps::without_owned(map, place)
}

pub(crate) extern "C" fn ast_map_entries(map: u64, kinds: u64) -> Pair {
    maps::entries(map, kinds)
}

pub(crate) extern "C" fn ast_map_walk(map: u64) -> Pair {
    maps::walk(map)
}

pub(crate) extern "C" fn ast_map_walk_on(walk: u64) -> u64 {
    maps::walk_on(walk)
}

pub(crate) extern "C" fn ast_map_revalued(map: u64, values: u64, kinds: u64) -> Pair {
    maps::revalued(map, values, kinds)
}

pub(crate) extern "C" fn ast_map_picked(map: u64, from: u64, kinds: u64) -> u64 {
    maps::picked(map, from, kinds)
}

pub(crate) extern "C" fn ast_map_unsorted(map: u64, kinds: u64) -> Pair {
    maps::unsorted(map, kinds)
}

pub(crate) extern "C" fn ast_map_key(map: u64, place: u64) -> u64 {
    maps::key(map, place)
}

pub(crate) extern "C" fn ast_map_like(map: u64, keys: u64, values: u64, kinds: u64) -> Pair {
    maps::like(map, keys, values, kinds)
}

pub(crate) extern "C" fn ast_map_collect(keys: u64, values: u64, order: u64, kinds: u64) -> Pair {
    maps::collected(keys, values, order, kinds)
}

pub(crate) extern "C" fn ast_hash_word(word: u64) -> u64 {
    hashes::word(word)
}

pub(crate) extern "C" fn ast_hash_double(number: u64) -> u64 {
    hashes::double(number)
}

pub(crate) extern "C" fn ast_hash_text(value: u64) -> u64 {
    hashes::text(text::bytes(value))
}

pub(crate) extern "C" fn ast_hash_both(first: u64, second: u64) -> u64 {
    hashes::both(first, second)
}

pub(crate) extern "C" fn ast_map_leaf(map: u64, place: u64) -> u64 {
    maps::leaf(map, place)
}

pub(crate) extern "C" fn ast_map_next_leaf(map: u64, place: u64) -> u64 {
    maps::next_leaf(map, place)
}
