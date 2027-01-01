//! An array as it is in memory, and what is made of one.
//!
//! Only [`Own`] can write into an array, and only `Own::of` says whether one that is there may change. So each change
//! in place begins with that question, and makes a copy if the answer is no.

use asterion_abi::Kind;
use asterion_runtime_objects::memory;
use asterion_runtime_objects::objects::{self, Behind, Own};

pub(crate) use asterion_runtime_objects::objects::kind;
pub use asterion_runtime_objects::objects::{element, length};

/// A new array with these elements and room for at least as many. It takes a reference to each
/// element if they are objects.
#[must_use]
pub fn new(elements: &[u64], kind: Kind) -> u64 {
    if kind == Kind::Objects {
        for element in elements {
            objects::retain(*element);
        }
    }
    taking(elements, kind)
}

/// A new array with these elements, whose references it takes over if they are objects.
pub(crate) fn taking(elements: &[u64], kind: Kind) -> u64 {
    let mut array = Own::new(u64::try_from(elements.len()).unwrap_or(u64::MAX), kind);
    array.words().copy_from_slice(elements);
    array.done()
}

/// A new array of these numbers.
#[inline]
pub(crate) fn of_numbers(numbers: impl ExactSizeIterator<Item = u64>) -> u64 {
    let length = u64::try_from(numbers.len()).unwrap_or(u64::MAX);
    let mut array = Own::new(length, Kind::Numbers);
    for (word, number) in array.words().iter_mut().zip(numbers) {
        *word = number;
    }
    array.done()
}

/// The same of the bytes of several parts, one after the other.
pub(crate) fn of_bytes<Part: AsRef<[u8]>>(parts: &[Part]) -> u64 {
    let length: usize = parts.iter().map(|part| part.as_ref().len()).sum();
    let mut array = Own::new(u64::try_from(length).unwrap_or(u64::MAX), Kind::Numbers);
    let mut places = array.words().iter_mut();
    for part in parts {
        let part = part.as_ref();
        for (word, byte) in places.by_ref().take(part.len()).zip(part) {
            *word = u64::from(*byte);
        }
    }
    array.done()
}

/// The most elements that an array gets room for before they are there: 128 MiB. A loop that would add more can still
/// end early.
const MOST_ROOM: u64 = 1 << 24;

/// An array without elements, and with room for `count` of them.
#[must_use]
pub fn empty(count: u64) -> u64 {
    let room = if count > MOST_ROOM { 0 } else { count };
    let mut array = Own::new(room, Kind::Numbers);
    array.set_length(0);
    array.done()
}

/// A copy of an array with an element added at the end.
#[must_use]
pub fn push(array: u64, item: u64, objects: u64) -> u64 {
    let length = length(array);
    let kind = kind_for(array, objects);
    let mut result = Own::new(length.saturating_add(1), kind);
    if kind == Kind::Objects {
        retain_range(array, 0, length);
        objects::retain(item);
    }
    result.copy_from(0, array, 0, length);
    result.set(length, item);
    result.done()
}

/// What a function makes of a copy of an array that others have as well, whose reference this lets go of.
pub(super) fn copied(array: u64, change: impl FnOnce(u64) -> u64) -> u64 {
    let changed = change(array);
    objects::release(array);
    changed
}

/// `push`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
#[inline]
pub fn push_owned(array: u64, item: u64, objects: u64) -> u64 {
    if objects == 0
        && let Some(mut own) = Own::at_once(array)
    {
        let length = length(array);
        if length < own.room() && own.kind() == Kind::Numbers {
            own.set(length, item);
            own.set_length(length.saturating_add(1));
            return own.done();
        }
    }
    push_rare(array, item, objects)
}

/// `push_owned` for everything but a number that goes into free room of an array that nobody else has. A function of
/// its own, as `with_rare`.
#[inline(never)]
fn push_rare(array: u64, item: u64, objects: u64) -> u64 {
    if objects != 0
        && let Some(mut own) = Own::at_once(array)
    {
        let length = length(array);
        if length < own.room() {
            if own.kind() != Kind::Objects {
                own.set_kind(Kind::Objects);
            }
            objects::retain(item);
            own.set(length, item);
            own.set_length(length.saturating_add(1));
            return own.done();
        }
    }
    match Own::of(array) {
        Some(own) => push_more(own, item, objects),
        None => push_shared(array, item, objects),
    }
}

/// `push_owned` for an array that may change.
fn push_more(own: Own, item: u64, objects: u64) -> u64 {
    let array = own.array();
    let length = length(array);
    let kind = kind_for(array, objects);
    let mut changed = with_room(own, length.saturating_add(1), kind);
    if kind == Kind::Objects {
        objects::retain(item);
    }
    changed.set(length, item);
    changed.set_length(length.saturating_add(1));
    share_added(&changed, length, 1);
    changed.done()
}

/// `push_owned` for an array that others have too. If the next place behind it is free, the result shares all
/// elements with it.
fn push_shared(array: u64, item: u64, holds: u64) -> u64 {
    let kind = kind_for(array, holds);
    if kind == Kind::Objects {
        objects::retain(item);
    }
    if let Some(mut behind) = Behind::of(array, 1, kind, holds) {
        behind.set(0, item);
        return behind.done();
    }
    let length = length(array);
    let mut result = with_free_room(array, 1, kind, holds);
    result.set(length, item);
    result.done()
}

/// A copy of an array that others have as well, whose reference this lets go of, with `added` more elements that the
/// caller fills in. It has free room behind them, so that whoever goes on from it shares its elements, and a loop that
/// does so takes a time that fits what it adds.
fn with_free_room(array: u64, added: u64, kind: Kind, holds: u64) -> Own {
    let old = length(array);
    let total = old.saturating_add(added);
    let mut result = if objects::can_close(holds) {
        // Nobody would get the room.
        Own::new(total, kind)
    } else {
        let room = total.saturating_add(total / 2).min(objects::MOST_ELEMENTS);
        Own::with_room(room.max(total), total, kind)
    };
    if kind == Kind::Objects {
        retain_range(array, 0, old);
    }
    result.copy_from(0, array, 0, old);
    objects::release(array);
    result
}

/// The elements of one array and then those of another, as a new array.
#[must_use]
pub fn concat(array: u64, others: u64, objects: u64) -> u64 {
    let left = length(array);
    let right = length(others);
    let kind = kind_for(array, objects.max(u64::from(holds_objects(others))));
    let mut result = Own::new(left.saturating_add(right), kind);
    if kind == Kind::Objects {
        retain_range(array, 0, left);
        retain_range(others, 0, right);
    }
    result.copy_from(0, array, 0, left);
    result.copy_from(left, others, 0, right);
    result.done()
}

/// `concat`, which takes the reference to the first array, and changes that itself if that was the only one.
#[must_use]
pub fn concat_owned(array: u64, others: u64, objects: u64) -> u64 {
    if length(array) == 0 && length(others) != 0 {
        // Values never change, so the result is the other array itself.
        objects::retain(others);
        objects::release(array);
        return others;
    }
    let kind = kind_for(array, objects.max(u64::from(holds_objects(others))));
    let Some(own) = Own::of(array) else {
        return concat_shared(array, others, kind, objects);
    };
    // `others` is another array, because the caller has a reference to that as well.
    let left = length(array);
    let added = length(others);
    let total = left.saturating_add(added);
    let mut changed = with_room(own, total, kind);
    if kind == Kind::Objects {
        retain_range(others, 0, added);
    }
    changed.copy_from(left, others, 0, added);
    changed.set_length(total);
    share_added(&changed, left, added);
    changed.done()
}

/// `concat_owned` for an array that others have too, as `push_shared`.
fn concat_shared(array: u64, others: u64, kind: Kind, holds: u64) -> u64 {
    let (old, added) = (length(array), length(others));
    if added == 0 {
        return array;
    }
    if kind == Kind::Objects {
        retain_range(others, 0, added);
    }
    // The elements of a secret do not go into memory that nobody overwrites.
    let behind = if objects::is_secret(others) {
        None
    } else {
        Behind::of(array, added, kind, holds)
    };
    if let Some(mut behind) = behind {
        for position in 0..added {
            behind.set(position, element(others, position));
        }
        return behind.done();
    }
    let mut result = with_free_room(array, added, kind, holds);
    result.copy_from(old, others, 0, added);
    result.done()
}

/// A copy of an array with another element at a position that it has.
#[must_use]
pub fn with(array: u64, position: u64, item: u64) -> u64 {
    let length = length(array);
    let kind = kind(array);
    let mut result = Own::new(length, kind);
    let place = valid_position(position, length);
    if kind == Kind::Objects {
        retain_for_with(array, length, place);
        if place.is_some() {
            objects::retain(item);
        }
    }
    result.copy_from(0, array, 0, length);
    if let Some(place) = place {
        result.set(place, item);
    }
    result.done()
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
#[inline]
pub fn with_owned(array: u64, position: u64, item: u64) -> u64 {
    if position < length(array)
        && let Some(mut own) = Own::at_once(array)
        && own.kind() == Kind::Numbers
    {
        own.set(position, item);
        return own.done();
    }
    with_rare(array, position, item)
}

/// `with_owned` for everything but a number in an array that nobody else has. A function of its own, so that a number is
/// written without the registers that this needs.
#[inline(never)]
fn with_rare(array: u64, position: u64, item: u64) -> u64 {
    if position >= length(array) {
        return copied(array, |array| with(array, position, item));
    }
    let Some(mut own) = Own::of(array) else {
        return copied(array, |array| with(array, position, item));
    };
    if own.kind() == Kind::Numbers {
        own.set(position, item);
        return own.done();
    }
    let old = element(array, position);
    objects::retain(item);
    own.set(position, item);
    share_added(&own, position, 1);
    objects::release(old);
    own.done()
}

/// A copy of an array with its elements in the opposite order.
#[must_use]
pub fn reverse(array: u64) -> u64 {
    let length = length(array);
    let kind = kind(array);
    let mut result = Own::new(length, kind);
    if kind == Kind::Objects {
        retain_range(array, 0, length);
    }
    for position in 0..length {
        let source = length.saturating_sub(position).saturating_sub(1);
        result.set(position, element(array, source));
    }
    result.keep_secret(array);
    result.done()
}

/// The elements from `from` up to, but not including, `to`. Positions after the end count as the end. It takes the
/// reference to the array. The result shares the elements with it if that keeps at most four times its own size alive;
/// `holds` says what they are. A part that nobody else has becomes shorter itself.
#[must_use]
pub fn slice_owned(array: u64, from: u64, to: u64, holds: u64) -> u64 {
    let length = length(array);
    let to = to.min(length);
    let from = from.min(to);
    let count = to.saturating_sub(from);
    if count == length {
        return array;
    }
    if let Some(shorter) = objects::less_of(array, from, count) {
        return shorter;
    }
    let result = objects::some_of(array, from, count, holds);
    let result = result.unwrap_or_else(|| copy(array, from, to).done());
    objects::release(array);
    result
}

/// The same elements as those of `slice_owned`, in a new array of their own, which the caller can change. It takes no
/// reference.
pub(crate) fn copy(array: u64, from: u64, to: u64) -> Own {
    let length = length(array);
    let to = to.min(length);
    let from = from.min(to);
    let count = to.saturating_sub(from);
    let kind = kind(array);
    let mut result = Own::new(count, kind);
    if kind == Kind::Objects {
        retain_range(array, from, to);
    }
    result.copy_from(0, array, from, count);
    result
}

/// The first `count` elements, or all of them if there are fewer. It takes the reference to the array, and changes the
/// array itself if that was the only one.
#[must_use]
pub fn take_owned(array: u64, count: u64, holds: u64) -> u64 {
    let Some(mut own) = Own::of(array) else {
        return slice_owned(array, 0, count, holds);
    };
    let length = length(array);
    if count < length {
        if kind(array) == Kind::Objects {
            for position in count..length {
                objects::release(element(array, position));
            }
        }
        own.set_length(count);
    }
    own.done()
}

/// Marks new elements of an array that tasks share as shared too: an array that one task alone
/// refers to at this moment keeps that mark when it changes in place.
pub(crate) fn share_added(array: &Own, from: u64, count: u64) {
    let array = array.array();
    if objects::count(array) < 0 && holds_objects(array) {
        for position in from..from.saturating_add(count) {
            objects::share(element(array, position));
        }
    }
}

/// The array to change in place, with room for `length` elements and of the kind `kind`: the array itself
/// if it has the room, or else a new one with more room, to which its elements move.
#[inline]
pub(super) fn with_room(mut own: Own, length: u64, kind: Kind) -> Own {
    if length > own.room() {
        return moved(own, length, kind);
    }
    own.set_kind(kind);
    own
}

/// A new array with the elements of another one, and with room for `length` of them and for more.
fn moved(mut own: Own, length: u64, kind: Kind) -> Own {
    let old = self::length(own.array());
    let doubled = own.room().saturating_mul(2).min(objects::MOST_ELEMENTS);
    let mut moved = Own::with_room(length.max(doubled).max(4), old, kind);
    moved.copy_from(0, own.array(), 0, old);
    // The elements are in the new array now.
    own.set_length(0);
    objects::release(own.done());
    moved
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

fn holds_objects(array: u64) -> bool {
    kind(array) == Kind::Objects
}

/// The words of all elements, which the caller only reads.
pub(crate) fn words<'array>(array: u64) -> &'array [u64] {
    let length = usize::try_from(length(array)).unwrap_or(0);
    memory::words(objects::elements(array), length)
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

/// Copies `count` elements of `source` to `to` at `to_position`, for wide arrays.
fn copy_words(source: u64, from: u64, count: u64, to: &mut Own, to_position: u64) {
    if count == 0 {
        return;
    }
    let source_width = usize::try_from(objects::width(source)).unwrap_or(1);
    if source_width == 2 {
        let source_place = objects::elements(source).wrapping_add(from.wrapping_mul(16));
        if count == 1 {
            let pair = [memory::read(source_place, 0), memory::read(source_place, 8)];
            to.set_words(to_position, &pair);
            return;
        }
        let target_place = objects::elements(to.array()).wrapping_add(to_position.wrapping_mul(16));
        let bytes = usize::try_from(count).unwrap_or(0).saturating_mul(16);
        memory::copy(target_place, 0, memory::bytes(source_place, 0, bytes));
        return;
    }
    let all = wide_words(source);
    for offset in 0..count {
        let position = from.saturating_add(offset);
        let start = usize::try_from(position)
            .unwrap_or(usize::MAX)
            .saturating_mul(source_width);
        let end = start.saturating_add(source_width);
        let slice = all.get(start..end).unwrap_or_default();
        let target = to_position.saturating_add(offset);
        let first = slice.first().copied().unwrap_or(0);
        to.set_words(target, &[first, 0]);
    }
}

/// All words of an array whose elements may take two words.
pub(crate) fn wide_words<'array>(array: u64) -> &'array [u64] {
    let length = usize::try_from(length(array)).unwrap_or(0);
    let width = usize::try_from(objects::width(array)).unwrap_or(1);
    memory::words(objects::elements(array), length.saturating_mul(width))
}

/// A wide array with room for more, holding nothing yet.
fn wide_with_room(room: u64) -> Own {
    Own::with_room_words(room, 0, Kind::Numbers, 2)
}

/// Room to add `added` elements to one that has `old` elements.
fn wide_room(old: u64, added: u64) -> u64 {
    let total = old.saturating_add(added);
    let room = total.saturating_add(total / 2).min(objects::MOST_ELEMENTS);
    room.max(total)
}

/// An element added at the end of an array of two-word numbers. Takes the array over.
#[must_use]
pub fn push_owned_wide(array: u64, first: u64, second: u64) -> u64 {
    let length = length(array);
    if let Some(mut own) = Own::at_once(array)
        && own.kind() == Kind::Numbers
        && own.width() == 2
        && length < own.room()
    {
        own.set_words(length, &[first, second]);
        own.set_length(length.saturating_add(1));
        return own.done();
    }
    if let Some(mut behind) = Behind::of_wide(array, 1) {
        behind.set_wide(0, first, second);
        return behind.done_wide();
    }
    let room = wide_room(length, 1);
    let mut result = wide_with_room(room);
    copy_words(array, 0, length, &mut result, 0);
    result.set_words(length, &[first, second]);
    result.set_length(length.saturating_add(1));
    objects::release(array);
    result.done()
}

/// An array with another element at a position. Takes the array over.
#[must_use]
pub fn with_owned_wide(array: u64, position: u64, first: u64, second: u64) -> u64 {
    let length = length(array);
    if position < length
        && let Some(mut own) = Own::at_once(array)
        && own.kind() == Kind::Numbers
        && own.width() == 2
    {
        own.set_words(position, &[first, second]);
        return own.done();
    }
    let mut result = wide_with_room(length);
    copy_words(array, 0, length, &mut result, 0);
    if position < length {
        result.set_words(position, &[first, second]);
    }
    result.set_length(length);
    objects::release(array);
    result.done()
}

/// The pair of words of one element of an array whose elements may be narrow or wide.
fn pair_at(array: u64, position: u64) -> [u64; 2] {
    let width = objects::width(array);
    let place = objects::elements(array).wrapping_add(position.wrapping_mul(width * 8));
    let first = memory::read(place, 0);
    if width == 2 {
        [first, memory::read(place, 8)]
    } else {
        [first, 0]
    }
}

/// The elements of two arrays of two-word numbers, one after the other. Takes the first array over.
#[must_use]
pub fn concat_owned_wide(array: u64, others: u64) -> u64 {
    let left = length(array);
    let right = length(others);
    if right == 0 {
        return array;
    }
    if left == 0 {
        objects::retain(others);
        objects::release(array);
        return others;
    }
    let total = left.saturating_add(right);
    if let Some(mut own) = Own::of(array)
        && own.kind() == Kind::Numbers
        && own.width() == 2
        && total <= own.room()
    {
        copy_words(others, 0, right, &mut own, left);
        own.set_length(total);
        return own.done();
    }
    if !objects::is_secret(others)
        && let Some(mut behind) = Behind::of_wide(array, right)
    {
        for position in 0..right {
            let [first, second] = pair_at(others, position);
            behind.set_wide(position, first, second);
        }
        return behind.done_wide();
    }
    let mut result = wide_with_room(wide_room(left, right));
    copy_words(array, 0, left, &mut result, 0);
    copy_words(others, 0, right, &mut result, left);
    result.set_length(total);
    objects::release(array);
    result.done()
}

/// A copy of an array of two-word numbers in the opposite order.
#[must_use]
pub fn reverse_wide(array: u64) -> u64 {
    let length = length(array);
    let mut result = Own::new_words(length, Kind::Numbers, 2);
    for position in 0..length {
        let source = length.saturating_sub(position).saturating_sub(1);
        copy_words(array, source, 1, &mut result, position);
    }
    result.done()
}

/// The elements of an array of two-word numbers from `from` up to, but not including, `to`.
/// Takes the array over.
#[must_use]
pub fn slice_owned_wide(array: u64, from: u64, to: u64) -> u64 {
    let length = length(array);
    let to = to.min(length);
    let from = from.min(to);
    let count = to.saturating_sub(from);
    if count == length {
        return array;
    }
    if let Some(shorter) = objects::less_of(array, from, count) {
        return shorter;
    }
    let mut result = wide_with_room(count);
    copy_words(array, from, count, &mut result, 0);
    result.set_length(count);
    objects::release(array);
    result.done()
}

/// The first `count` elements of an array of two-word numbers. Takes the array over.
#[must_use]
pub fn take_owned_wide(array: u64, count: u64) -> u64 {
    let length = length(array);
    if let Some(mut own) = Own::of(array)
        && own.kind() == Kind::Numbers
        && own.width() == 2
    {
        if count < length {
            own.set_length(count);
        }
        return own.done();
    }
    slice_owned_wide(array, 0, count)
}

/// An element before the one at `position` of an array of two-word numbers. Takes the array over.
#[must_use]
pub fn insert_owned_wide(array: u64, position: u64, first: u64, second: u64) -> u64 {
    let length = length(array);
    let position = position.min(length);
    let after = position.saturating_add(1);
    let total = length.saturating_add(1);
    if let Some(mut own) = Own::of(array)
        && own.kind() == Kind::Numbers
        && own.width() == 2
        && own.room() >= total
    {
        for from in (position..length).rev() {
            let [a, b] = pair_at(array, from);
            own.set_words(from.saturating_add(1), &[a, b]);
        }
        own.set_words(position, &[first, second]);
        own.set_length(total);
        return own.done();
    }
    let mut result = wide_with_room(wide_room(length, 1));
    copy_words(array, 0, position, &mut result, 0);
    result.set_words(position, &[first, second]);
    copy_words(
        array,
        position,
        length.saturating_sub(position),
        &mut result,
        after,
    );
    result.set_length(total);
    objects::release(array);
    result.done()
}

/// An array of two-word numbers without the element at `position`. Takes the array over.
#[must_use]
pub fn remove_owned_wide(array: u64, position: u64) -> u64 {
    let length = length(array);
    if position >= length {
        return array;
    }
    let after = position.saturating_add(1);
    let total = length.saturating_sub(1);
    if let Some(mut own) = Own::of(array)
        && own.kind() == Kind::Numbers
        && own.width() == 2
    {
        for from in after..length {
            let [a, b] = pair_at(array, from);
            own.set_words(from.saturating_sub(1), &[a, b]);
        }
        own.set_length(total);
        return own.done();
    }
    let mut result = wide_with_room(total);
    copy_words(array, 0, position, &mut result, 0);
    copy_words(
        array,
        after,
        length.saturating_sub(after),
        &mut result,
        position,
    );
    result.set_length(total);
    objects::release(array);
    result.done()
}

/// An array whose elements are the pairs of words of a list, with the rest at field `words`.
#[must_use]
pub fn from_words(iter: impl IntoIterator<Item = [u64; 2]>) -> u64 {
    let pairs: Vec<[u64; 2]> = iter.into_iter().collect();
    let length = u64::try_from(pairs.len()).unwrap_or(u64::MAX);
    let mut result = Own::new_words(length, Kind::Numbers, 2);
    for (position, pair) in (0..).zip(pairs) {
        result.set_words(position, &pair);
    }
    result.done()
}

#[cfg(test)]
mod tests {
    use asterion_abi::Kind;
    use asterion_runtime_objects::{memory, objects};

    use super::{
        MOST_ROOM, Own, concat_owned, elements, empty, length, new, push, push_owned, slice_owned,
        take_owned, with_owned,
    };
    use crate::arrays::shift;

    fn room(array: u64) -> u64 {
        Own::of(array).unwrap().room()
    }

    fn numbers(elements: &[u64]) -> u64 {
        new(elements, Kind::Numbers)
    }

    /// Every array that gets elements of a secret is one, also if somebody else still has the first one.
    // [PRG-36]
    #[test]
    fn what_is_made_of_a_secret_is_a_secret() {
        type Make = fn(u64) -> u64;
        let ways: [(&str, Make); 8] = [
            ("slice", |key| slice_owned(key, 1, 3, 0)),
            ("take", |key| take_owned(key, 2, 0)),
            ("push", |key| push(key, 9, 0)),
            ("concat", |key| super::concat(key, numbers(&[1]), 0)),
            ("behind another one", |key| {
                super::concat(numbers(&[1]), key, 0)
            }),
            ("with", |key| super::with(key, 0, 9)),
            ("reverse", super::reverse),
            ("insert", |key| shift::insert_owned(key, 1, 9, 0)),
        ];
        for (name, make) in ways {
            let key = objects::hidden(numbers(&[1, 2, 3, 4]));
            // Another owner, so that nothing is changed in place.
            objects::retain(key);
            let made = make(key);
            assert_ne!(made, key, "{name}");
            assert!(objects::is_secret(made), "{name}");
        }
        // An array that has free room, and that others have, does not take the elements of a secret in.
        let mut open = push_owned(numbers(&[1, 2, 3, 4]), 5, 0);
        objects::retain(open);
        let key = objects::hidden(numbers(&[6]));
        open = concat_owned(open, key, 0);
        assert!(objects::is_secret(open));
        // One that grows in place becomes a secret, and stays one when it needs more room.
        let mut grown = concat_owned(numbers(&[1]), key, 0);
        for number in 0..20 {
            grown = push_owned(grown, number, 0);
        }
        assert!(objects::is_secret(grown));
        assert!(!objects::is_secret(numbers(&[1])));
    }

    // [TYP-60]
    #[test]
    fn what_is_added_to_nothing_is_not_copied() {
        let items = new(&[1, 2], Kind::Numbers);
        for start in [new(&[], Kind::Numbers), new(&[], Kind::Objects)] {
            let same = concat_owned(start, items, 0);
            assert_eq!(same, items);
            // Somebody else has it too, so what comes next changes only the copy.
            let longer = push_owned(same, 3, 0);
            assert_eq!(
                (elements(items), elements(longer)),
                (vec![1, 2], vec![1, 2, 3])
            );
            objects::release(longer);
        }
        assert_eq!(objects::count(items), 1);
        objects::release(items);
    }

    /// Whether the result is a part, a copy, or the array itself: the caller's reference goes into it, and the others stay.
    // [ARC-14]
    #[test]
    fn a_slice_takes_one_reference_to_the_array() {
        type Slice = fn(u64, u64, u64, u64) -> u64;
        let take: Slice = |array, _, to, holds| take_owned(array, to, holds);
        let ways: [Slice; 2] = [slice_owned, take];
        for (from, to) in [(0, 8), (1, 8), (0, 7), (7, 8), (0, 1), (3, 3)] {
            let item = numbers(&[1]);
            let array = new(&[item; 8], Kind::Objects);
            for made in ways {
                objects::retain(array);
                let part = made(array, from, to, 1);
                objects::release(part);
                assert_eq!((objects::count(array), objects::count(item)), (1, 9));
            }
            objects::release(array);
            assert_eq!(objects::count(item), 1);
            objects::release(item);
        }
    }

    /// With `push` and with `concat`, the elements are in the same memory afterwards.
    // [EXP-07]
    #[test]
    fn what_is_added_to_a_shared_array_with_room_shares_the_others() {
        type Add = fn(u64, u64) -> u64;
        let open = push_owned(numbers(&[1, 2, 3, 4]), 5, 0);
        let more = numbers(&[7, 8]);
        let ways: [Add; 2] = [
            |array, _| push_owned(array, 6, 0),
            |array, more| concat_owned(array, more, 0),
        ];
        for add in ways {
            objects::retain(open);
            let longer = add(open, more);
            assert_ne!(longer, open);
            assert_eq!(objects::elements(longer), objects::elements(open));
            assert_eq!(elements(open), [1, 2, 3, 4, 5]);
            objects::release(longer);
        }
        objects::release(open);
        objects::release(more);
    }

    // [EXP-07]
    #[test]
    fn an_array_that_only_the_caller_has_changes_in_place() {
        let array = numbers(&[1, 2, 3, 4]);
        let first = push_owned(array, 5, 0);
        assert_ne!(first, array);
        let second = push_owned(first, 6, 0);
        assert_eq!(second, first);
        assert_eq!(memory::read_count(second), 1);
        assert_eq!(elements(second), [1, 2, 3, 4, 5, 6]);
        let changed = with_owned(second, 1, 9);
        assert_eq!((changed, memory::read_count(changed)), (second, 1));
        let taken = take_owned(changed, 2, 0);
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
        objects::retain(array);
        let sliced = slice_owned(array, 1, 9, 0);
        assert_eq!(elements(sliced), [2]);
        for object in [pushed, copy, sliced, array] {
            objects::release(object);
        }
    }

    /// A part as large as a quarter of the array shares its elements, whoever has the array, and a smaller one does not
    /// keep it alive.
    // [TYP-60]
    #[test]
    fn a_reader_that_goes_on_makes_one_object_for_most_of_its_steps() {
        let all: Vec<u64> = (0..100).collect();
        let array = numbers(&all);
        objects::retain(array);
        let mut rest = array;
        let mut objects_of_rest = Vec::new();
        for left in (0..100).rev() {
            rest = slice_owned(rest, 1, u64::MAX, 0);
            assert_eq!(elements(rest), all[usize::try_from(100 - left).unwrap()..]);
            if objects_of_rest.last() != Some(&rest) {
                objects_of_rest.push(rest);
            }
        }
        // A part of 99, and copies of 24, 5, 1, and 0, each with a part that goes on in it.
        assert!(objects_of_rest.len() <= 9, "{}", objects_of_rest.len());
        assert_eq!(elements(array), all);
        objects::release(rest);
        objects::release(array);
    }
}
