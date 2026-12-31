//! Changes of arrays, maps, and texts, and what a map has at a place.

/// A change of an array, a map, or a text, or what a map has at a place (TYP-90, TYP-91, TYP-92). The
/// place of a key in a map is a number that only these functions read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionOperation {
    /// The positions of the elements of an array in the order of a pure function that gives an
    /// `Ordering`, or the other way round if the third argument is `true`. The positions of equal
    /// elements keep their order (TYP-90).
    ArrayPlaces,
    /// A copy of an array with an element before the one at a position, or at the end if the position is
    /// the length. Panics if it is larger (TYP-90).
    ArrayInsert,
    /// A copy of an array without the element at a position. Panics if there is none (TYP-90).
    ArrayRemove,
    /// The place of a key in a map or a set, or the one where it would be, by a pure function that gives
    /// an `Ordering` (TYP-91, decision 0079).
    MapFind,
    /// The value at the place of a key that is there.
    MapValue,
    /// The same map, with a reference of its own, for [`Self::MapTake`].
    MapHold,
    /// The value at the place of a key that is there, for a function that puts another one there next. It leaves the
    /// map if nothing else has it.
    MapTake,
    /// A map with a value at the place of a key, which stays if it is there.
    MapPut,
    /// A map without what is at a place.
    MapWithout,
    /// The leaf of the tree of a map that a place is in.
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
}

impl CollectionOperation {
    /// Those that the standard library can call. The compiler writes the others.
    pub(super) const IN_LIBRARY: [Self; 11] = [
        Self::ArrayPlaces,
        Self::ArrayInsert,
        Self::ArrayRemove,
        Self::MapFind,
        Self::MapValue,
        Self::MapHold,
        Self::MapTake,
        Self::MapPut,
        Self::MapWithout,
        Self::MapLeaf,
        Self::MapNextLeaf,
    ];

    /// Its name.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::ArrayPlaces => "array_places",
            Self::ArrayInsert => "array_insert",
            Self::ArrayRemove => "array_remove",
            Self::MapFind => "map_find",
            Self::MapValue => "map_value",
            Self::MapHold => "map_hold",
            Self::MapTake => "map_take",
            Self::MapPut => "map_put",
            Self::MapWithout => "map_without",
            Self::MapLeaf => "map_leaf",
            Self::MapNextLeaf => "map_next_leaf",
            Self::TextAppend => "text_append",
            Self::TextAppendOwned => "text_append_owned",
            Self::ArrayInsertOwned => "array_insert_owned",
            Self::ArrayRemoveOwned => "array_remove_owned",
            Self::MapPutOwned => "map_put_owned",
            Self::MapWithoutOwned => "map_without_owned",
        }
    }
}
