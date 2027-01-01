//! Changes of arrays, maps, and texts, and what a map has at a place.

/// A change of an array, a map, or a text, or what a map has at a place (TYP-90, TYP-91, TYP-92). The
/// place of a key in a map is a number that only these functions read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionOperation {
    /// The positions of the elements of an array in the order of a pure function that gives an
    /// `Ordering`, or the other way round if the third argument is `true`. The positions of equal
    /// elements keep their order (TYP-90).
    ArrayPlaces,
    /// A copy of an array ordered by keys at the same positions (TYP-60).
    ArraySortByKeys,
    /// Like [`BuiltIn::ArraySortBy`](crate::BuiltIn::ArraySortBy), for
    /// `items = items.sort(...)`. The compiler adds this, and no library can use it.
    ArraySortByOwned,
    /// Like [`Self::ArraySortByKeys`], for `items = items.sort_by(...)`. The compiler adds this,
    /// and no library can use it.
    ArraySortByKeysOwned,
    /// A copy of an array with an element before the one at a position, or at the end if the position is
    /// the length. Panics if it is larger (TYP-90).
    ArrayInsert,
    /// A copy of an array without the element at a position. Panics if there is none (TYP-90).
    ArrayRemove,
    /// The place of a key in a map or a set, or the one where it would be, by a pure function that gives
    /// an `Ordering` (TYP-106, decision 0079). For a `Map` and a `Set`, the last argument is the evidence for
    /// `Ord`, which also has the hash (TYP-91, decision 0115).
    MapFind,
    /// The value at the place of a key that is there.
    MapValue,
    /// The same map, with a reference of its own, for [`Self::MapTake`].
    MapHold,
    /// The value at the place of a key that is there, for a function that puts another one there next. It leaves the
    /// map if nothing else has it.
    MapTake,
    /// A map with a value at the place of a key, which stays if it is there. The last argument is as for
    /// [`Self::MapFind`].
    MapPut,
    /// A map without what is at a place.
    MapWithout,
    /// A `Map` without entries. The arguments are two empty arrays, which say the types.
    MapNew,
    /// A `Map` with the keys in one array and the values in another, by a function that compares. The last
    /// argument is as for [`Self::MapFind`].
    MapCollect,
    /// The keys and the values of a `Map` or a `Set` in two arrays, in the order of the keys.
    MapEntries,
    /// The same in an order that means nothing.
    MapUnsorted,
    /// The start of a loop over a `Map` or a `Set`, which has the first entries in the order of the keys.
    MapWalk,
    /// How many entries such a loop has at the moment.
    MapWalkCount,
    /// How many entries come after them.
    MapWalkLeft,
    /// One of the keys that it has, by its position.
    MapWalkKey,
    /// The value of that key.
    MapWalkValue,
    /// The loop with the entries after those that it had, of which there are some, for `walk = ..`.
    MapWalkOn,
    /// A `Map` with the keys of another one, and the values in an array for them in their order.
    MapRevalued,
    /// The key of a `Map` at a place where one is.
    MapKey,
    /// A `Map` with some keys of another one, in an array in their order, and with the values of a second
    /// array.
    MapLike,
    /// A `Map` with the keys of another one, whose values are positions in an array, and with the elements there.
    MapPicked,
    /// The hash of a number, a character, a `Bool`, or a text.
    HashOf,
    /// The hash of two things, from their hashes.
    HashBoth,
    /// The leaf of the tree of a sorted map that a place is in.
    MapLeaf,
    /// The place of the first entry in the leaf after the one that a place is in, or 0.
    MapNextLeaf,
    /// A text with another one after it. The compiler writes `text = "${text}${more}"` so, and no library
    /// can use it (TYP-92).
    TextAppend,
    /// Like [`Self::TextAppend`], where the text itself is changed if only the variable can reach it, in
    /// the same way as [`BuiltIn::ArrayPushOwned`](crate::BuiltIn::ArrayPushOwned).
    TextAppendOwned,
    /// Like [`Self::ArrayInsert`], for `items = items.insert(i, item)`, in the same way as
    /// [`BuiltIn::ArrayPushOwned`](crate::BuiltIn::ArrayPushOwned).
    ArrayInsertOwned,
    /// Like [`Self::ArrayRemove`], for `items = items.remove(i)`, in the same way as
    /// [`BuiltIn::ArrayPushOwned`](crate::BuiltIn::ArrayPushOwned).
    ArrayRemoveOwned,
    /// Like [`Self::MapPut`], for `map = map.insert(key, value)`, in the same way as
    /// [`BuiltIn::ArrayPushOwned`](crate::BuiltIn::ArrayPushOwned).
    MapPutOwned,
    /// Like [`Self::MapWithout`], for `map = map.remove(key)`, in the same way as
    /// [`BuiltIn::ArrayPushOwned`](crate::BuiltIn::ArrayPushOwned).
    MapWithoutOwned,
    /// A text with a quoted text of JSON added after it, taking the text over.
    TextAppendJsonEscaped,
    /// A text with the decimal text of an `i64` added after it, taking the text over.
    TextAppendI64,
    /// A text with the decimal text of a `u64` added after it, taking the text over.
    TextAppendU64,
    /// A text with the decimal text of an `f64`, given by its bits, added after it, taking the text
    /// over.
    TextAppendF64,
}

impl CollectionOperation {
    /// Those that the standard library can call. The compiler writes the others.
    pub(super) const IN_LIBRARY: [Self; 26] = [
        Self::ArrayPlaces,
        Self::ArraySortByKeys,
        Self::ArrayInsert,
        Self::ArrayRemove,
        Self::MapFind,
        Self::MapValue,
        Self::MapHold,
        Self::MapTake,
        Self::MapPut,
        Self::MapWithout,
        Self::MapNew,
        Self::MapCollect,
        Self::MapEntries,
        Self::MapUnsorted,
        Self::MapKey,
        Self::MapLike,
        Self::MapRevalued,
        Self::MapPicked,
        Self::HashOf,
        Self::HashBoth,
        Self::MapLeaf,
        Self::MapNextLeaf,
        Self::TextAppendJsonEscaped,
        Self::TextAppendI64,
        Self::TextAppendU64,
        Self::TextAppendF64,
    ];

    /// Whether its last argument is evidence for `Ord` if the keys are found by their hashes.
    #[must_use]
    pub fn takes_order(self) -> bool {
        matches!(
            self,
            Self::MapFind | Self::MapPut | Self::MapPutOwned | Self::MapCollect
        )
    }

    /// Its name.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::ArrayPlaces => "array_places",
            Self::ArraySortByKeys => "array_sort_by_keys",
            Self::ArraySortByOwned => "array_sort_by_owned",
            Self::ArraySortByKeysOwned => "array_sort_by_keys_owned",
            Self::ArrayInsert => "array_insert",
            Self::ArrayRemove => "array_remove",
            Self::MapFind => "map_find",
            Self::MapValue => "map_value",
            Self::MapHold => "map_hold",
            Self::MapTake => "map_take",
            Self::MapPut => "map_put",
            Self::MapWithout => "map_without",
            Self::MapNew => "map_new",
            Self::MapCollect => "map_collect",
            Self::MapEntries => "map_entries",
            Self::MapUnsorted => "map_unsorted",
            Self::MapWalk => "map_walk",
            Self::MapWalkCount => "map_walk_count",
            Self::MapWalkLeft => "map_walk_left",
            Self::MapWalkKey => "map_walk_key",
            Self::MapWalkValue => "map_walk_value",
            Self::MapWalkOn => "map_walk_on",
            Self::MapRevalued => "map_revalued",
            Self::MapPicked => "map_picked",
            Self::MapKey => "map_key",
            Self::MapLike => "map_like",
            Self::HashOf => "hash_of",
            Self::HashBoth => "hash_both",
            Self::MapLeaf => "map_leaf",
            Self::MapNextLeaf => "map_next_leaf",
            Self::TextAppend => "text_append",
            Self::TextAppendOwned => "text_append_owned",
            Self::ArrayInsertOwned => "array_insert_owned",
            Self::ArrayRemoveOwned => "array_remove_owned",
            Self::MapPutOwned => "map_put_owned",
            Self::MapWithoutOwned => "map_without_owned",
            Self::TextAppendJsonEscaped => "text_append_json_escaped",
            Self::TextAppendI64 => "text_append_i64",
            Self::TextAppendU64 => "text_append_u64",
            Self::TextAppendF64 => "text_append_f64",
        }
    }
}
