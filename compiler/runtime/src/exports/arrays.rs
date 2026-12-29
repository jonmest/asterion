//! What compiled code calls for arrays, and for maps, whose trees are made of them (TYP-91).

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{arrays, lists, maps, places};

pub(crate) extern "C" fn ast_array_new(length: u64, objects: u64) -> u64 {
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    objects::new_array(length, kind)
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

pub(crate) extern "C" fn ast_array_insert(
    array: u64,
    position: u64,
    item: u64,
    objects: u64,
) -> u64 {
    arrays::insert(array, position, item, objects)
}

pub(crate) extern "C" fn ast_array_insert_owned(
    array: u64,
    position: u64,
    item: u64,
    objects: u64,
) -> u64 {
    arrays::insert_owned(array, position, item, objects)
}

pub(crate) extern "C" fn ast_array_remove(array: u64, position: u64) -> u64 {
    arrays::remove(array, position)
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

pub(crate) extern "C" fn ast_array_sort_by(array: u64, compare: u64, how: u64) -> Pair {
    arrays::sort_by(array, compare, how)
}

pub(crate) extern "C" fn ast_map_find(map: u64, key: u64, compare: u64, how: u64) -> Pair {
    maps::find(map, key, compare, how)
}

pub(crate) extern "C" fn ast_map_value(map: u64, place: u64, objects: u64) -> u64 {
    maps::value(map, place, objects)
}

pub(crate) extern "C" fn ast_map_put(
    map: u64,
    place: u64,
    key: u64,
    value: u64,
    kinds: u64,
) -> u64 {
    maps::put(map, place, key, value, kinds)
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

pub(crate) extern "C" fn ast_map_without(map: u64, place: u64) -> u64 {
    maps::without(map, place)
}

pub(crate) extern "C" fn ast_map_without_owned(map: u64, place: u64) -> u64 {
    maps::without_owned(map, place)
}

pub(crate) extern "C" fn ast_map_leaf(map: u64, place: u64) -> u64 {
    maps::leaf(map, place)
}

pub(crate) extern "C" fn ast_map_next_leaf(map: u64, place: u64) -> u64 {
    maps::next_leaf(map, place)
}
