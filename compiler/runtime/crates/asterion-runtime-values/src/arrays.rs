//! Arrays: new arrays made from others, and changes of an array in place where nothing else refers
//! to it (EXP-07, decision 0022). An array has room for more elements than it has: the room is the
//! number of fields in its shape, and the length is in its third word.

use std::mem;

use asterion_abi::{FIELDS, Kind, LENGTH, SHAPE, Shape};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects};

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
    values::field_words_mut(array, elements.len()).copy_from_slice(elements);
    array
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

/// `push`, but in place if nothing else refers to the array.
#[must_use]
pub fn push_owned(array: u64, item: u64, objects: u64) -> u64 {
    if !objects::is_only(array) {
        return push(array, item, objects);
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
    objects::retain(array);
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

/// `concat`, but in place if nothing else refers to the first array.
#[must_use]
pub fn concat_owned(array: u64, others: u64, objects: u64) -> u64 {
    if !objects::is_only(array) {
        return concat(array, others, objects);
    }
    let kind = kind_for(array, objects.max(u64::from(holds_objects(others))));
    if others == array {
        return double(array, kind);
    }
    // `others` is distinct and stays as it is while `array` moves to a new place.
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

/// The array after itself, in place if nothing else refers to it.
fn double(array: u64, kind: Kind) -> u64 {
    let length = length(array);
    let total = length.saturating_add(length);
    let changed = with_room(array, total, kind);
    if kind == Kind::Objects {
        retain_range(changed, 0, length);
    }
    copy_elements(changed, length, changed, 0, length);
    memory::write(changed, LENGTH, total);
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

/// `with`, but in place if nothing else refers to the array.
#[must_use]
pub fn with_owned(array: u64, position: u64, item: u64) -> u64 {
    if !objects::is_only(array) || position >= length(array) {
        return with(array, position, item);
    }
    let old = element(array, position);
    if kind(array) == Kind::Objects {
        objects::retain(item);
        objects::release(old);
    }
    set(array, position, item);
    share_added(array, position, 1);
    objects::retain(array);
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

/// `take`, but in place if nothing else refers to the array.
#[must_use]
pub fn take_owned(array: u64, count: u64) -> u64 {
    if !objects::is_only(array) {
        return take(array, count);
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
    objects::retain(array);
    array
}

/// A copy of an array, ordered by a closure that compares two elements. Equal elements keep their
/// order. Gives back the stop signal of the closure instead, if it panics inside `catch_panic` or a
/// request.
#[must_use]
pub fn sort_by(array: u64, compare: u64, greater: u64) -> Pair {
    let code = memory::read(compare, FIELDS);
    let call = closure_code(code);
    // As `entries::keeping` does, which would read the note again for each pair of elements.
    let own = entries::noted();
    let mut stopped = None;
    let mut is_greater = |left: u64, right: u64| {
        if stopped.is_some() {
            return false;
        }
        // A closure without effects gets zero for its handlers.
        let ended = call(compare, 0, left, right);
        entries::note(own);
        if ended.status != 0 {
            stopped = Some(ended);
            return false;
        }
        let order = ended.value;
        let tag = Shape::tag_of(memory::read(order, SHAPE));
        if objects::count(order) != 0 {
            objects::release(order);
        }
        tag == greater
    };
    let length = length(array);
    let kind = kind(array);
    let count = usize::try_from(length).unwrap_or(0);
    let result = allocate(length, length, kind);
    if kind == Kind::Objects {
        retain_range(array, 0, length);
    }
    copy_elements(result, 0, array, 0, length);
    if count > 1 {
        let mut scratch = vec![0u64; count];
        let words = values::field_words_mut(result, count);
        sort_words(words, &mut scratch, &mut is_greater);
    }
    if let Some(stopped) = stopped {
        objects::release(result);
        return stopped;
    }
    Pair {
        value: result,
        status: 0,
    }
}

/// Sorts `words` from the smallest to the largest, in stable order, using `scratch` as the other
/// buffer.
fn sort_words(
    words: &mut [u64],
    scratch: &mut [u64],
    is_greater: &mut impl FnMut(u64, u64) -> bool,
) {
    let length = words.len();
    let mut width = 1usize;
    let mut in_words = true;
    while width < length {
        if in_words {
            merge_pass(words, scratch, width, is_greater);
            in_words = false;
        } else {
            merge_pass(scratch, words, width, is_greater);
            in_words = true;
        }
        width = width.saturating_mul(2);
    }
    if !in_words {
        words.copy_from_slice(scratch);
    }
}

/// One bottom-up merge pass from `source` into `dest`, taking the left run first when equal.
fn merge_pass(
    source: &[u64],
    dest: &mut [u64],
    width: usize,
    is_greater: &mut impl FnMut(u64, u64) -> bool,
) {
    let length = source.len();
    let mut start = 0usize;
    let mut out = dest.iter_mut();
    while start < length {
        let middle = start.saturating_add(width).min(length);
        let end = middle.saturating_add(width).min(length);
        let mut left = source
            .get(start..middle)
            .unwrap_or_default()
            .iter()
            .copied()
            .peekable();
        let mut right = source
            .get(middle..end)
            .unwrap_or_default()
            .iter()
            .copied()
            .peekable();
        while let (Some(first), Some(second)) = (left.peek().copied(), right.peek().copied()) {
            let chosen = if is_greater(first, second) {
                right.next().unwrap_or(first)
            } else {
                left.next().unwrap_or(second)
            };
            if let Some(slot) = out.next() {
                *slot = chosen;
            }
        }
        for item in left.chain(right) {
            if let Some(slot) = out.next() {
                *slot = item;
            }
        }
        start = end;
    }
}

/// The function of a closure without effects, with the closure, its handlers, and two arguments.
type Compare = extern "C" fn(u64, u64, u64, u64) -> Pair;

/// The function at the address of the code of a closure.
fn closure_code(code: u64) -> Compare {
    let pointer = memory::pointer::<u8>(code).cast_const();
    // SAFETY: compiled code put the address of a function into the closure, which takes the closure,
    // its handlers, and the two elements, and gives back a value and a stop signal, in the C calling
    // convention (`SystemV`).
    unsafe { mem::transmute::<*const u8, Compare>(pointer) }
}

/// Marks new elements of an array that tasks share as shared too: an array that one task alone
/// refers to at this moment keeps that mark when it changes in place.
fn share_added(array: u64, from: u64, count: u64) {
    if objects::count(array) < 0 && holds_objects(array) {
        for position in from..from.saturating_add(count) {
            objects::share(element(array, position));
        }
    }
}

/// The array to change in place, with room for `length` elements and of the kind `kind`, as a new
/// reference: the array itself if it has the room, or else a new one with more room, to which its
/// elements move, so that the old one keeps none.
fn with_room(array: u64, length: u64, kind: Kind) -> u64 {
    if length <= room(array) {
        set_kind(array, kind);
        objects::retain(array);
        return array;
    }
    let old = self::length(array);
    let room = length.max(room(array).saturating_mul(2)).max(4);
    let moved = allocate(room, old, kind);
    copy_elements(moved, 0, array, 0, old);
    memory::write(array, LENGTH, 0);
    moved
}

/// A new array with room for `room` elements, of which the first `length` count. The caller fills
/// them in.
fn allocate(room: u64, length: u64, kind: Kind) -> u64 {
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
fn kind_for(array: u64, objects: u64) -> Kind {
    if objects != 0 || holds_objects(array) {
        Kind::Objects
    } else {
        Kind::Numbers
    }
}

fn shape(array: u64) -> Option<Shape> {
    Shape::from_word(memory::read(array, SHAPE))
}

fn kind(array: u64) -> Kind {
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
    memory::read(array, offset(position))
}

fn set(array: u64, position: u64, value: u64) {
    memory::write(array, offset(position), value);
}

pub(crate) fn offset(position: u64) -> i32 {
    objects::field_offset(u32::try_from(position).unwrap_or(u32::MAX))
}

/// All elements, without new references.
#[cfg(test)]
fn elements(array: u64) -> Vec<u64> {
    let count = usize::try_from(length(array)).unwrap_or(0);
    values::field_words(array, count).to_vec()
}

/// Adds a reference to each element in the range.
fn retain_range(array: u64, from: u64, to: u64) {
    for position in from..to {
        objects::retain(element(array, position));
    }
}

/// Copies words of arrays directly, without making a reference to each element.
fn copy_elements(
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
    let words = memory::bytes(source, offset(source_start), length);
    memory::copy(destination, offset(destination_start), words);
}

#[cfg(test)]
mod tests {
    use asterion_abi::{COUNT, Kind};
    use asterion_runtime_objects::{memory, objects};

    use super::{concat_owned, elements, length, new, push, push_owned, slice, take_owned};

    fn numbers(elements: &[u64]) -> u64 {
        new(elements, Kind::Numbers)
    }

    // [EXP-07]
    #[test]
    fn an_array_that_only_the_caller_has_changes_in_place() {
        let array = numbers(&[1, 2, 3, 4]);
        let first = push_owned(array, 5, 0);
        assert_ne!(first, array);
        assert_eq!(length(array), 0);
        objects::release(array);
        let second = push_owned(first, 6, 0);
        assert_eq!(second, first);
        assert_eq!(memory::read(second, COUNT), 2);
        objects::release(first);
        assert_eq!(elements(second), [1, 2, 3, 4, 5, 6]);
        let taken = take_owned(second, 2);
        objects::release(second);
        assert_eq!(elements(taken), [1, 2]);
        let doubled = concat_owned(taken, taken, 0);
        objects::release(taken);
        assert_eq!(elements(doubled), [1, 2, 1, 2]);
        objects::release(doubled);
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
        for object in [pushed, copy, sliced, array, array] {
            objects::release(object);
        }
    }
}
