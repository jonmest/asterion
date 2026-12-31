//! An array as it is in memory, and what is made of one.

use asterion_abi::{Kind, LENGTH, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

use crate::values;

/// A new array with these elements and room for at least as many. It takes a reference to each
/// element if they are objects.
#[must_use]
pub fn new(elements: &[u64], kind: Kind) -> u64 {
    let length = u64::try_from(elements.len()).unwrap_or(u64::MAX);
    let array = allocate(length, length, kind);
    if kind == Kind::Objects {
        for element in elements {
            objects::retain(*element);
        }
    }
    words_mut(array).copy_from_slice(elements);
    array
}

/// The most elements that an array gets room for before they are there: 128 MiB. A loop that would add more can still
/// end early.
const MOST_ROOM: u64 = 1 << 24;

/// An array without elements, and with room for `count` of them.
#[must_use]
pub fn empty(count: u64) -> u64 {
    let room = if count > MOST_ROOM { 0 } else { count };
    allocate(room, 0, Kind::Numbers)
}

/// A copy of an array with an element added at the end.
#[must_use]
pub fn push(array: u64, item: u64, objects: u64) -> u64 {
    let length = length(array);
    let kind = kind_for(array, objects);
    let result = allocate(length.saturating_add(1), length.saturating_add(1), kind);
    if kind == Kind::Objects {
        retain_range(array, 0, length);
        objects::retain(item);
    }
    copy_elements(result, 0, array, 0, length);
    set(result, length, item);
    result
}

/// What a function makes of a copy of an array that others have as well, whose reference this lets go of.
pub(super) fn copied(array: u64, change: impl FnOnce(u64) -> u64) -> u64 {
    let changed = change(array);
    objects::release(array);
    changed
}

/// `push`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn push_owned(array: u64, item: u64, objects: u64) -> u64 {
    if !objects::is_only(array) {
        return copied(array, |array| push(array, item, objects));
    }
    let current = shape(array);
    let kind = if objects != 0 || current.is_some_and(|shape| shape.kind == Kind::Objects) {
        Kind::Objects
    } else {
        Kind::Numbers
    };
    let length = length(array);
    let room = current.map_or(0, |shape| u64::from(shape.fields));
    if length >= room {
        let changed = with_room(array, length.saturating_add(1), kind);
        if kind == Kind::Objects {
            objects::retain(item);
        }
        set(changed, length, item);
        memory::write(changed, LENGTH, length.saturating_add(1));
        return changed;
    }
    if current.is_some_and(|shape| shape.kind != kind) {
        set_kind(array, kind);
    }
    if kind == Kind::Objects {
        objects::retain(item);
    }
    set(array, length, item);
    share_added(array, length, 1);
    memory::write(array, LENGTH, length.saturating_add(1));
    array
}

/// The elements of one array and then those of another, as a new array.
#[must_use]
pub fn concat(array: u64, others: u64, objects: u64) -> u64 {
    let left = length(array);
    let right = length(others);
    let total = left.saturating_add(right);
    let kind = kind_for(array, objects.max(u64::from(holds_objects(others))));
    let result = allocate(total, total, kind);
    if kind == Kind::Objects {
        retain_range(array, 0, left);
        retain_range(others, 0, right);
    }
    copy_elements(result, 0, array, 0, left);
    copy_elements(result, left, others, 0, right);
    result
}

/// `concat`, which takes the reference to the first array, and changes that itself if that was the only one.
#[must_use]
pub fn concat_owned(array: u64, others: u64, objects: u64) -> u64 {
    if !objects::is_only(array) {
        return copied(array, |array| concat(array, others, objects));
    }
    let kind = kind_for(array, objects.max(u64::from(holds_objects(others))));
    // `others` is another array, because the caller has a reference to that as well.
    let left = length(array);
    let added = length(others);
    let total = left.saturating_add(added);
    let changed = with_room(array, total, kind);
    if kind == Kind::Objects {
        retain_range(others, 0, added);
    }
    copy_elements(changed, left, others, 0, added);
    memory::write(changed, LENGTH, total);
    share_added(changed, left, added);
    changed
}

/// A copy of an array with another element at a position that it has.
#[must_use]
pub fn with(array: u64, position: u64, item: u64) -> u64 {
    let length = length(array);
    let kind = kind(array);
    let result = allocate(length, length, kind);
    let place = valid_position(position, length);
    if kind == Kind::Objects {
        retain_for_with(array, length, place);
        if place.is_some() {
            objects::retain(item);
        }
    }
    copy_elements(result, 0, array, 0, length);
    if let Some(place) = place {
        set(result, place, item);
    }
    result
}

/// A position that fits a place in an array of this length.
fn valid_position(position: u64, length: u64) -> Option<u64> {
    (position < length).then_some(position)
}

/// Retains every element except the one at `place`, as `with` replaces it.
fn retain_for_with(array: u64, length: u64, place: Option<u64>) {
    for position in 0..length {
        if Some(position) != place {
            objects::retain(element(array, position));
        }
    }
}

/// `with`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn with_owned(array: u64, position: u64, item: u64) -> u64 {
    if !objects::is_only(array) || position >= length(array) {
        return copied(array, |array| with(array, position, item));
    }
    if kind(array) == Kind::Objects {
        let old = element(array, position);
        objects::retain(item);
        set(array, position, item);
        share_added(array, position, 1);
        objects::release(old);
    } else {
        set(array, position, item);
    }
    array
}

/// A copy of an array with its elements in the opposite order.
#[must_use]
pub fn reverse(array: u64) -> u64 {
    let length = length(array);
    let kind = kind(array);
    let result = allocate(length, length, kind);
    if kind == Kind::Objects {
        retain_range(array, 0, length);
    }
    for position in 0..length {
        let source = length.saturating_sub(position).saturating_sub(1);
        set(result, position, element(array, source));
    }
    result
}

/// The elements from `from` up to, but not including, `to`, as a new array. Positions after the
/// end count as the end.
#[must_use]
pub fn slice(array: u64, from: u64, to: u64) -> u64 {
    let length = length(array);
    let to = to.min(length);
    let from = from.min(to);
    let count = to.saturating_sub(from);
    let kind = kind(array);
    let result = allocate(count, count, kind);
    if kind == Kind::Objects {
        retain_range(array, from, to);
    }
    copy_elements(result, 0, array, from, count);
    result
}

/// The first `count` elements, or all of them if there are fewer, as a new array.
#[must_use]
pub fn take(array: u64, count: u64) -> u64 {
    slice(array, 0, count)
}

/// `take`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn take_owned(array: u64, count: u64) -> u64 {
    if !objects::is_only(array) {
        return copied(array, |array| take(array, count));
    }
    let length = length(array);
    if count < length {
        if kind(array) == Kind::Objects {
            for position in count..length {
                objects::release(element(array, position));
            }
        }
        memory::write(array, LENGTH, count);
    }
    array
}

/// Marks new elements of an array that tasks share as shared too: an array that one task alone
/// refers to at this moment keeps that mark when it changes in place.
pub(super) fn share_added(array: u64, from: u64, count: u64) {
    if objects::count(array) < 0 && holds_objects(array) {
        for position in from..from.saturating_add(count) {
            objects::share(element(array, position));
        }
    }
}

/// The array to change in place, with room for `length` elements and of the kind `kind`: the array itself
/// if it has the room, or else a new one with more room, to which its elements move. It takes the only
/// reference to the array.
pub(super) fn with_room(array: u64, length: u64, kind: Kind) -> u64 {
    if length <= room(array) {
        set_kind(array, kind);
        return array;
    }
    let old = self::length(array);
    let doubled = room(array).saturating_mul(2).min(objects::MOST_ELEMENTS);
    let room = length.max(doubled).max(4);
    let moved = allocate(room, old, kind);
    copy_elements(moved, 0, array, 0, old);
    memory::write(array, LENGTH, 0);
    objects::release(array);
    moved
}

/// A new array with room for `room` elements, of which the first `length` count. The caller fills
/// them in.
pub(super) fn allocate(room: u64, length: u64, kind: Kind) -> u64 {
    let array = objects::new_array(room, kind);
    if room != length {
        memory::write(array, LENGTH, length);
    }
    array
}

/// Gives an array another kind, without changing its room.
fn set_kind(array: u64, kind: Kind) {
    let room = u32::try_from(room(array)).unwrap_or(u32::MAX);
    let shape = Shape {
        kind,
        tag: 0,
        fields: room,
    };
    memory::write(array, SHAPE, shape.word());
}

/// The kind of an array with the elements of `array` and more, which are objects if `objects` is
/// not zero. An empty array that the program wrote has the kind of numbers.
pub(super) fn kind_for(array: u64, objects: u64) -> Kind {
    if objects != 0 || holds_objects(array) {
        Kind::Objects
    } else {
        Kind::Numbers
    }
}

fn shape(array: u64) -> Option<Shape> {
    Shape::from_word(memory::read(array, SHAPE))
}

pub(crate) fn kind(array: u64) -> Kind {
    shape(array).map_or(Kind::Numbers, |shape| shape.kind)
}

fn holds_objects(array: u64) -> bool {
    kind(array) == Kind::Objects
}

fn room(array: u64) -> u64 {
    shape(array).map_or(0, |shape| u64::from(shape.fields))
}

/// The number of elements.
#[must_use]
pub fn length(array: u64) -> u64 {
    memory::read(array, LENGTH)
}

/// The element at a position.
#[must_use]
pub fn element(array: u64, position: u64) -> u64 {
    objects::element(array, position)
}

/// The words of all elements, which the caller only reads.
pub(crate) fn words<'array>(array: u64) -> &'array [u64] {
    let length = usize::try_from(length(array)).unwrap_or(0);
    values::words_at(objects::elements(array), length)
}

/// The words of all elements, which are changed through this borrow alone.
pub(crate) fn words_mut<'array>(array: u64) -> &'array mut [u64] {
    let length = usize::try_from(length(array)).unwrap_or(0);
    values::words_at_mut(objects::elements(array), length)
}

/// Puts an object back at a position from which it was taken without a word, into an array that only the
/// caller has. The array takes the reference.
pub(crate) fn put_back(array: u64, position: u64, item: u64) {
    set(array, position, item);
    share_added(array, position, 1);
}

pub(super) fn set(array: u64, position: u64, value: u64) {
    objects::set_element(array, position, value);
}

/// All elements, without new references.
#[cfg(test)]
pub(super) fn elements(array: u64) -> Vec<u64> {
    words(array).to_vec()
}

/// Adds a reference to each element in the range.
pub(super) fn retain_range(array: u64, from: u64, to: u64) {
    for position in from..to {
        objects::retain(element(array, position));
    }
}

/// Copies words of arrays directly, without making a reference to each element.
pub(super) fn copy_elements(
    destination: u64,
    destination_start: u64,
    source: u64,
    source_start: u64,
    count: u64,
) {
    if count == 0 {
        return;
    }
    let length = usize::try_from(count).unwrap_or(0).saturating_mul(8);
    let from = objects::elements(source).wrapping_add(source_start.wrapping_mul(8));
    let to = objects::elements(destination).wrapping_add(destination_start.wrapping_mul(8));
    memory::copy(to, 0, memory::bytes(from, 0, length));
}

#[cfg(test)]
mod tests {
    use asterion_abi::{COUNT, Kind};
    use asterion_runtime_objects::{memory, objects};

    use super::{
        MOST_ROOM, concat_owned, elements, empty, length, new, push, push_owned, room, slice,
        take_owned, with_owned,
    };

    fn numbers(elements: &[u64]) -> u64 {
        new(elements, Kind::Numbers)
    }

    // [EXP-07]
    #[test]
    fn an_array_that_only_the_caller_has_changes_in_place() {
        let array = numbers(&[1, 2, 3, 4]);
        let first = push_owned(array, 5, 0);
        assert_ne!(first, array);
        let second = push_owned(first, 6, 0);
        assert_eq!(second, first);
        assert_eq!(memory::read(second, COUNT), 1);
        assert_eq!(elements(second), [1, 2, 3, 4, 5, 6]);
        let changed = with_owned(second, 1, 9);
        assert_eq!((changed, memory::read(changed, COUNT)), (second, 1));
        let taken = take_owned(changed, 2);
        assert_eq!((taken, elements(taken)), (changed, vec![1, 9]));
        // Whoever puts an array after itself needs a second reference to it.
        objects::retain(taken);
        let doubled = concat_owned(taken, taken, 0);
        objects::release(taken);
        assert_eq!(elements(doubled), [1, 9, 1, 9]);
        objects::release(doubled);
    }

    // [TYP-60]
    #[test]
    fn an_array_stays_where_it_is_while_it_has_room_and_a_huge_one_grows() {
        let array = empty(3);
        assert_eq!((length(array), room(array)), (0, 3));
        let full = (1..=3).fold(array, |array, item| push_owned(array, item, 0));
        assert_eq!((full, elements(full)), (array, vec![1, 2, 3]));
        let huge = empty(MOST_ROOM + 1);
        assert_eq!(room(huge), 0);
        // The number of rounds of a loop that has none.
        let none = empty(5_u64.wrapping_sub(9));
        assert_eq!(room(none), 0);
        for array in [full, huge, none] {
            objects::release(array);
        }
    }

    // [EXP-07]
    #[test]
    fn an_array_that_others_have_is_copied() {
        let array = numbers(&[1, 2]);
        objects::retain(array);
        let pushed = push_owned(array, 3, 0);
        assert_ne!(pushed, array);
        assert_eq!(elements(array), [1, 2]);
        assert_eq!(elements(pushed), [1, 2, 3]);
        let copy = push(array, 4, 0);
        assert_eq!(elements(copy), [1, 2, 4]);
        let sliced = slice(array, 1, 9);
        assert_eq!(elements(sliced), [2]);
        for object in [pushed, copy, sliced, array] {
            objects::release(object);
        }
    }
}
