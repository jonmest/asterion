//! The functions of the runtime library for arrays and maps.

/// Calls the macro `$then` with a list of functions, and after them those of arrays and maps, and those of
/// the effects of the system. Only `with_runtime_functions` calls it, and says what the lines mean.
#[doc(hidden)]
#[macro_export]
macro_rules! with_collection_functions {
    ($then:ident $($others:tt)*) => {
        $crate::with_effect_functions! { $then
            $($others)*
            /// A new array that the caller fills in. `objects` is one if the elements are objects.
            fn ast_array_new(length, objects) -> Word = ArrayNew;
            /// A new array of numbers with two-word elements, which the caller fills in.
            fn ast_array_new_wide(length) -> Word = ArrayNewWide;
            /// An array of numbers with two-word elements and an element added at the end. Takes the array.
            fn ast_array_push_owned_wide(array, first, second) -> Word = ArrayPushOwnedWide;
            /// The elements of one array of two-word numbers, and then those of another. Takes the first array.
            fn ast_array_concat_owned_wide(array, others) -> Word = ArrayConcatOwnedWide;
            /// An array with two-word numbers and another element at a position. Takes the array.
            fn ast_array_with_owned_wide(array, position, first, second) -> Word =
                ArrayWithOwnedWide;
            /// A copy of an array of two-word numbers with its elements in the opposite order.
            fn ast_array_reverse_wide(array) -> Word = ArrayReverseWide;
            /// The elements of an array of two-word numbers from `from` up to, but not including,
            /// `to`. Takes the array.
            fn ast_array_slice_owned_wide(array, from, to) -> Word = ArraySliceOwnedWide;
            /// The first `count` elements of an array of two-word numbers. Takes the array.
            fn ast_array_take_owned_wide(array, count) -> Word = ArrayTakeOwnedWide;
            /// An array of two-word numbers with an element before the one at a position. Takes the
            /// array.
            fn ast_array_insert_owned_wide(array, position, first, second) -> Word =
                ArrayInsertOwnedWide;
            /// An array of two-word numbers without the element at a position. Takes the array.
            fn ast_array_remove_owned_wide(array, position) -> Word = ArrayRemoveOwnedWide;
            /// An array of two-word numbers with the elements of a list, whose links have the two
            /// words of the element and then the rest at field 2.
            fn ast_array_from_list_wide(list, link) -> Word = ArrayFromListWide;
            /// The same reversed, from the last element of the list to the first.
            fn ast_array_from_list_reversed_wide(list, link) -> Word =
                ArrayFromListReversedWide;
            /// A new array without elements that has room for `count`, so that it need not move while a loop adds
            /// them. The room for a very large number of elements comes as they are added.
            fn ast_array_with_room(count) -> Word = ArrayWithRoom;
            /// An array with `item` in each of `count` places. `objects` is one if the element is an
            /// object. The new array has a reference to each element, and the function borrows `item`.
            fn ast_array_repeat(item, count, objects) -> Word = ArrayRepeat;
            /// An array of two-word numbers with the same pair in each of `count` places.
            fn ast_array_repeat_wide(first, second, count) -> Word = ArrayRepeatWide;
            /// An array with the elements of a list, whose links are the variant at position
            /// `link`. `objects` is one if the elements are objects.
            fn ast_array_from_list(list, link, objects) -> Word = ArrayFromList;
            /// The same reversed, from the last element of the list to the first.
            fn ast_array_from_list_reversed(list, link, objects) -> Word =
                ArrayFromListReversed;
            /// An array with the elements of all arrays in `array`, one after the other.
            /// `objects` is one if the elements are objects.
            fn ast_array_flatten(array, objects) -> Word = ArrayFlatten;
            /// The same for arrays whose elements are two-word numbers.
            fn ast_array_flatten_wide(array) -> Word = ArrayFlattenWide;
            /// The elements of `array`, and then those of `others` from `from` up to `to`. Takes
            /// the first array over, as `ast_array_concat_owned`.
            fn ast_array_concat_range_owned(array, others, from, to, objects) -> Word =
                ArrayConcatRangeOwned;
            /// An array with an element added at the end. Takes the array: if nothing else refers to it, the
            /// array itself changes, or moves its elements to a larger one. Otherwise, the result is a copy.
            fn ast_array_push_owned(array, item, objects) -> Word = ArrayPushOwned;
            /// The elements of one array, and then those of another. Takes the first array, as
            /// `ast_array_push_owned`.
            fn ast_array_concat_owned(array, others, objects) -> Word = ArrayConcatOwned;
            /// An array with another element at a position, which the caller checked. Takes the array, as
            /// `ast_array_push_owned`.
            fn ast_array_with_owned(array, position, item) -> Word = ArrayWithOwned;
            /// A copy of an array with its elements in the opposite order.
            fn ast_array_reverse(array) -> Word = ArrayReverse;
            /// The elements from `from` up to, but not including, `to`. `objects` is as for `ast_array_push_owned`, which
            /// takes the array as well. The result can share its elements with it (decision 0121).
            fn ast_array_slice_owned(array, from, to, objects) -> Word = ArraySliceOwned;
            /// The first `count` elements, or all if there are fewer, as `ast_array_slice_owned`.
            fn ast_array_take_owned(array, count, objects) -> Word = ArrayTakeOwned;
            /// An array with an element before the one at a position, which is at most the length (TYP-90).
            /// `objects` is 1 if elements are objects. Takes the array, as `ast_array_push_owned`.
            fn ast_array_insert_owned(array, position, item, objects) -> Word = ArrayInsertOwned;
            /// An array without the element at a position, which it has. Takes the array, as
            /// `ast_array_push_owned`.
            fn ast_array_remove_owned(array, position) -> Word = ArrayRemoveOwned;
            /// The positions of the elements in the order of a closure, or the other way round if
            /// `descending` is 1. `order` and `how` are as for `ast_array_sort_by`.
            fn ast_array_places(array, order, descending, how) -> Pair = ArrayPlaces;
            /// The place of a key in a map, or the one where it would be (TYP-91, decision 0079).
            /// `order` and `how` are as `compare` and `how` for `ast_array_sort_by`. For a `Map` (decision 0115), `order`
            /// is the order of its keys: the tag of an `Order`, or the evidence for `Ord`. Then bit 0 of `how` says
            /// whether keys are objects, bit 1 whether values are, and bit 2 whether all values are `Unit`.
            fn ast_map_find(map, key, order, how) -> Pair = MapFind;
            /// The value at a place where a key is, which belongs to the map. `objects` is as for
            /// `ast_map_take`, which stands in its place where the value is changed.
            fn ast_map_value(map, place, objects) -> Lent = MapValue;
            /// The same map, whose reference it takes. Compiled code does this without a call. Whoever needs the map
            /// afterwards has to have a reference of its own, so `ast_map_take` can tell.
            fn ast_map_hold(map) -> Word = MapHold;
            /// The value at a place where a key is, for somebody who puts another one there next, with nothing else
            /// done to the map. If nothing else has the map, the value leaves it, and something that nobody may read
            /// is in its place. `objects` is 1 if values are objects.
            fn ast_map_take(map, place, objects) -> Word = MapTake;
            /// The map with a value at the place that `ast_map_find` gave for the key. Bit 0 of `kinds` says
            /// whether keys are objects, and bit 1 whether values are. For a `Map`, the place says so, and
            /// `kinds` is the order of its keys, as for `ast_map_find`. Takes the map, and changes the map itself
            /// if nothing else refers to it. It cannot fail.
            fn ast_map_put_owned(map, place, key, value, kinds) -> Word = MapPutOwned;
            /// The map without what is at a place, or the same map if nothing is there. Takes the map, as
            /// `ast_map_put_owned`. It cannot fail.
            fn ast_map_without_owned(map, place) -> Word = MapWithoutOwned;
            /// The keys and the values of a `Map` in the order of the keys, as a record with two arrays.
            /// `kinds` is as for `ast_map_find`. If all values are `Unit`, their array is empty.
            fn ast_map_entries(map, kinds) -> Pair = MapEntries;
            /// The start of a loop over a `Map`: an object with the map and with its first entries, in the order of
            /// the keys, without references to them. `WALK_START` and the constants beside it say what is where.
            fn ast_map_walk(map) -> Pair = MapWalk;
            /// The same loop with the entries after those that it had, of which there are some. Takes the object, as
            /// `ast_map_put_owned`.
            fn ast_map_walk_on(walk) -> Word = MapWalkOn;
            /// A `Map` with the keys of another one, and with the values in an array for them in their order.
            /// `kinds` is as for `ast_map_find`, for the new map.
            fn ast_map_revalued(map, values, kinds) -> Pair = MapRevalued;
            /// A `Map` with the keys of another one, whose values are positions in an array, and with the elements
            /// there. `kinds` is as for `ast_map_find`, for the new map.
            fn ast_map_picked(map, from, kinds) -> Word = MapPicked;
            /// The same in an order that means nothing.
            fn ast_map_unsorted(map, kinds) -> Pair = MapUnsorted;
            /// The key of a `Map` at a place where one is, which belongs to the map. It can look different from the
            /// one that was looked for.
            fn ast_map_key(map, place) -> Lent = MapKey;
            /// A `Map` with keys that another one has and the values at the same positions of an array.
            /// `kinds` is as for `ast_map_find`, for the new map.
            fn ast_map_like(map, keys, values, kinds) -> Pair = MapLike;
            /// A `Map` with the keys in one array and the values at the same positions in another. The last
            /// value of a key counts. `order` and `kinds` are as for `ast_map_find`.
            fn ast_map_collect(keys, values, order, kinds) -> Pair = MapCollect;
            /// The hash of a word by which a map finds it: a number, a character, or a `Bool`.
            fn ast_hash_word(word) -> Word = HashWord;
            /// The hash of an `f64`.
            fn ast_hash_double(number) -> Word = HashDouble;
            /// The hash of a text.
            fn ast_hash_text(text) -> Word = HashText;
            /// The hash of two things in their order, from their hashes.
            fn ast_hash_both(first, second) -> Word = HashBoth;
            /// The leaf that a place is in.
            fn ast_map_leaf(map, place) -> Word = MapLeaf;
            /// The place of the first entry in the leaf after the one that a place is in, or 0.
            fn ast_map_next_leaf(map, place) -> Word = MapNextLeaf;
            /// Takes an array out of its place in `object`, right before it changes (`places.rs`).
            fn ast_empty_place(object, path, position) -> Nothing = EmptyPlace;
            /// A copy of an array, ordered by `order`, which gives an `Ordering`. Equal elements keep
            /// their order, and with `descending` 1 the largest comes first. Bits 0 to 15 of `how` are
            /// the position of the variant `Greater`. If the bits above are 0, `order` is a closure,
            /// and otherwise the evidence for `Ord` that has the closure at this position, counted
            /// from 1. `order` is also the tag or the description of the order. If it panics inside
            /// `catch_panic` or a request, the panic goes on.
            fn ast_array_sort_by(array, order, descending, how) -> Pair = ArraySortBy;
            /// The same as `ast_array_sort_by`, taking the reference to the array. It changes the
            /// array itself if nothing else has it. It only gets orders that run no code of the
            /// program, so it cannot stop.
            fn ast_array_sort_by_owned(array, order, descending, how) -> Word = ArraySortByOwned;
            /// A copy of an array ordered by the keys at the same positions, with `order` for the
            /// keys as for `ast_array_sort_by`. Equal keys keep their order.
            fn ast_array_sort_by_keys(array, keys, order, descending, how) -> Pair =
                ArraySortByKeys;
            /// The same as `ast_array_sort_by_keys`, taking the reference to the array. It changes
            /// the array itself if nothing else has it, and only gets orders that run no code of the
            /// program.
            fn ast_array_sort_by_keys_owned(array, keys, order, descending, how) -> Word =
                ArraySortByKeysOwned;
        }
    };
}
