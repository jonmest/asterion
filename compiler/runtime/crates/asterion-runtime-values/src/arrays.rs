//! Arrays: new arrays made from others, and changes of an array in place where nothing else refers
//! to it (EXP-07, decision 0022). An array has room for more elements than it has: the room is the
//! number of fields in its shape, and the length is in its third word.

use std::mem;

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, SHAPE, Shape};

use asterion_runtime_objects::{memory, objects};

/// A new array with these elements and room for at least as many. It takes a reference to each
/// element if they are objects.
#[must_use]
pub fn new(elements: &[u64], kind: Kind) -> u64 {
    let length = u64::try_from(elements.len()).unwrap_or(u64::MAX);
    let array = allocate(length, length, kind);
    for (position, element) in (0..).zip(elements) {
        if kind == Kind::Objects {
            objects::retain(*element);
        }
        set(array, position, *element);
    }
    array
}

/// A copy of an array with an element added at the end.
#[must_use]
pub fn push(array: u64, item: u64, objects: u64) -> u64 {
    let mut elements = elements(array);
    elements.push(item);
    new(&elements, kind_for(array, objects))
}

/// `push`, but in place if nothing else refers to the array.
#[must_use]
pub fn push_owned(array: u64, item: u64, objects: u64) -> u64 {
    if !is_only(array) {
        return push(array, item, objects);
    }
    let kind = kind_for(array, objects);
    let length = length(array);
    let changed = with_room(array, length.saturating_add(1), kind);
    if kind == Kind::Objects {
        objects::retain(item);
    }
    set(changed, length, item);
    memory::write(changed, LENGTH, length.saturating_add(1));
    changed
}

/// The elements of one array and then those of another, as a new array.
#[must_use]
pub fn concat(array: u64, others: u64, objects: u64) -> u64 {
    let mut elements = elements(array);
    elements.extend(self::elements(others));
    new(
        &elements,
        kind_for(array, objects.max(u64::from(holds_objects(others)))),
    )
}

/// `concat`, but in place if nothing else refers to the first array.
#[must_use]
pub fn concat_owned(array: u64, others: u64, objects: u64) -> u64 {
    if !is_only(array) {
        return concat(array, others, objects);
    }
    let kind = kind_for(array, objects.max(u64::from(holds_objects(others))));
    // The elements are read first, because `others` may be the array itself.
    let added = elements(others);
    let length = length(array);
    let total = length.saturating_add(u64::try_from(added.len()).unwrap_or(u64::MAX));
    let changed = with_room(array, total, kind);
    for (position, element) in (length..).zip(added) {
        if kind == Kind::Objects {
            objects::retain(element);
        }
        set(changed, position, element);
    }
    memory::write(changed, LENGTH, total);
    changed
}

/// A copy of an array with another element at a position that it has.
#[must_use]
pub fn with(array: u64, position: u64, item: u64) -> u64 {
    let mut elements = elements(array);
    let place = usize::try_from(position).ok();
    if let Some(element) = place.and_then(|place| elements.get_mut(place)) {
        *element = item;
    }
    new(&elements, kind(array))
}

/// `with`, but in place if nothing else refers to the array.
#[must_use]
pub fn with_owned(array: u64, position: u64, item: u64) -> u64 {
    if !is_only(array) || position >= length(array) {
        return with(array, position, item);
    }
    let old = element(array, position);
    if kind(array) == Kind::Objects {
        objects::retain(item);
        objects::release(old);
    }
    set(array, position, item);
    objects::retain(array);
    array
}

/// A copy of an array with its elements in the opposite order.
#[must_use]
pub fn reverse(array: u64) -> u64 {
    let mut elements = elements(array);
    elements.reverse();
    new(&elements, kind(array))
}

/// The elements from `from` up to, but not including, `to`, as a new array. Positions after the
/// end count as the end.
#[must_use]
pub fn slice(array: u64, from: u64, to: u64) -> u64 {
    let elements = elements(array);
    let to = usize::try_from(to)
        .unwrap_or(usize::MAX)
        .min(elements.len());
    let from = usize::try_from(from).unwrap_or(usize::MAX).min(to);
    new(elements.get(from..to).unwrap_or_default(), kind(array))
}

/// The first `count` elements, or all of them if there are fewer, as a new array.
#[must_use]
pub fn take(array: u64, count: u64) -> u64 {
    slice(array, 0, count)
}

/// `take`, but in place if nothing else refers to the array.
#[must_use]
pub fn take_owned(array: u64, count: u64) -> u64 {
    if !is_only(array) {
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
/// order.
#[must_use]
pub fn sort_by(array: u64, compare: u64, greater: u64) -> u64 {
    let code = memory::read(compare, FIELDS);
    let call = closure_code(code);
    let mut is_greater = |left: u64, right: u64| {
        // A closure without effects gets zero for its handlers.
        let order = call(compare, 0, left, right);
        let tag = Shape::tag_of(memory::read(order, SHAPE));
        objects::release(order);
        tag == greater
    };
    let sorted = merge_sort(&elements(array), &mut is_greater);
    new(&sorted, kind(array))
}

/// The elements, ordered so that an element comes after the next one only if it is not greater.
fn merge_sort(items: &[u64], is_greater: &mut impl FnMut(u64, u64) -> bool) -> Vec<u64> {
    if items.len() <= 1 {
        return items.to_vec();
    }
    let (left, right) = items.split_at(items.len() / 2);
    let left = merge_sort(left, is_greater);
    let right = merge_sort(right, is_greater);
    let mut merged = Vec::with_capacity(items.len());
    let mut left = left.into_iter().peekable();
    let mut right = right.into_iter().peekable();
    while let (Some(first), Some(second)) = (left.peek().copied(), right.peek().copied()) {
        if is_greater(first, second) {
            merged.push(second);
            right.next();
        } else {
            merged.push(first);
            left.next();
        }
    }
    merged.extend(left);
    merged.extend(right);
    merged
}

/// The function of a closure without effects, with the closure, its handlers, and two arguments.
type Compare = extern "C" fn(u64, u64, u64, u64) -> u64;

/// The function at the address of the code of a closure.
fn closure_code(code: u64) -> Compare {
    let pointer = memory::pointer::<u8>(code).cast_const();
    // SAFETY: compiled code put the address of a function into the closure, which takes the closure,
    // its handlers, and the two elements, and gives back one word, in the C calling convention
    // (`SystemV`): the type of the parameter of `array_sort_by` has no effects.
    unsafe { mem::transmute::<*const u8, Compare>(pointer) }
}

/// Whether nothing but the caller refers to an array, so that it may change.
fn is_only(array: u64) -> bool {
    memory::read(array, COUNT) == 1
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
    for position in 0..old {
        set(moved, position, element(array, position));
    }
    memory::write(array, LENGTH, 0);
    moved
}

/// A new array with room for `room` elements, of which the first `length` count. The caller fills
/// them in.
fn allocate(room: u64, length: u64, kind: Kind) -> u64 {
    let array = objects::new_array(room, kind);
    memory::write(array, LENGTH, length);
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

fn offset(position: u64) -> i32 {
    objects::field_offset(u32::try_from(position).unwrap_or(u32::MAX))
}

/// All elements, without new references.
fn elements(array: u64) -> Vec<u64> {
    (0..length(array))
        .map(|position| element(array, position))
        .collect()
}

#[cfg(test)]
mod tests {
    use asterion_abi::{COUNT, Kind};

    use super::{concat_owned, elements, length, new, push, push_owned, slice, take_owned};
    use asterion_runtime_objects::{memory, objects};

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
