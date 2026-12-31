//! Objects: making them, counting their references, and freeing them.
//!
//! Compiled code changes the count of an object that one task owns itself. It calls this library
//! when the count is not above one, or when tasks share the object.
//!
//! With `ASTERION_CHECK_OBJECTS=2`, every object has a mark before it, which this library checks
//! whenever it changes a count. A freed object gets another mark, its words are overwritten with a
//! pattern whose count is negative, and its memory is kept for a while instead of being reused. So
//! a count that is one too low shows up as soon as the code changes the count of the freed object
//! again: compiled code sees the negative count, as if tasks shared the object, and calls this
//! library, which finds the mark of a freed object and stops the program.

use std::sync::atomic::{self, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::{hint, thread};

use asterion_abi::{
    COUNT, ELEMENTS, FIELDS, Kind, LENGTH, MASK, MASKED, OWN_ELEMENTS, SHAPE, STATIC, Shape, WORD,
};

use crate::checks::{self, Checking};
use crate::left::Left;
use crate::reuse::Freed;
use crate::{memory, reuse, samples, upward};

pub use crate::checks::{alive, bytes_made, sample};

/// The words before an object while objects are marked: the mark, and the size of the object.
const MARKS: u64 = 16;

/// The mark of an object that is alive.
const ALIVE_MARK: u64 = u64::from_le_bytes(*b"ASTALIVE");

/// The mark of an object that was freed.
const FREED_MARK: u64 = u64::from_le_bytes(*b"ASTFREED");

/// The byte that overwrites a freed object. Its words are negative, so that compiled code calls
/// this library for any change of the count.
const POISON: u8 = 0xdb;

/// The freed objects that are kept.
static FREED: Mutex<Freed> = Mutex::new(Freed::new());

/// Reserves memory for an object of `bytes` bytes, or gives `None` when there is none.
#[must_use]
pub fn try_allocate(bytes: u64) -> Option<u64> {
    let checking = checks::checking();
    let marks = if checking == Checking::Marked {
        MARKS
    } else {
        0
    };
    let needed = bytes.max(8).checked_add(marks)?;
    let size = usize::try_from(needed).ok()?;
    if checking == Checking::Sampled && samples::is_next(size) {
        let object = samples::take(size);
        return (object != 0).then_some(object);
    }
    let pointer = reuse::allocate(size);
    if pointer.is_null() {
        return None;
    }
    let start = memory::address(pointer);
    if matches!(checking, Checking::No | Checking::Sampled) {
        return Some(start);
    }
    checks::count_alive(1);
    checks::count_bytes(bytes);
    if marks == 0 {
        return Some(start);
    }
    memory::write(start, 0, ALIVE_MARK);
    memory::write(start, 8, bytes.max(8));
    Some(start.wrapping_add(MARKS))
}

/// Reserves memory for an object of `bytes` bytes.
#[must_use]
pub fn allocate(bytes: u64) -> u64 {
    match try_allocate(bytes) {
        Some(object) => object,
        None => upward::panic("there is no memory left"),
    }
}

/// Stops the program if objects are marked and `object` does not have the mark of one that is
/// alive. Static objects have no mark.
fn check(object: u64) {
    if !checks::marked() || count(object) == STATIC {
        return;
    }
    match memory::read(object, -16) {
        ALIVE_MARK => {}
        FREED_MARK => upward::panic(
            "the compiler made a mistake: the reference count of an object changed after it was \
             freed, so a count was one too low before",
        ),
        _ => upward::panic(
            "the compiler made a mistake: a reference count changed in memory that is not an \
             object",
        ),
    }
}

/// The most elements of an array: the place of each one is a number of bytes that fits into an `i32`.
pub const MOST_ELEMENTS: u64 = 268_435_452;

/// A new array of `length` elements, which the caller fills in. Panics if they are too many (TYP-60).
#[must_use]
pub fn new_array(length: u64, kind: Kind) -> u64 {
    if length > MOST_ELEMENTS {
        upward::panic("the array is too large");
    }
    let capacity = u32::try_from(length).unwrap_or(u32::MAX);
    let object = allocate(array_bytes(length));
    let shape = Shape {
        kind,
        tag: 0,
        fields: capacity,
    };
    memory::write(object, COUNT, 1);
    memory::write(object, SHAPE, shape.word());
    memory::write(object, LENGTH, length);
    memory::write(
        object,
        ELEMENTS,
        object + u64::from(OWN_ELEMENTS.unsigned_abs()),
    );
    object
}

/// The size of a new array of `length` elements, in bytes.
pub(crate) fn array_bytes(length: u64) -> u64 {
    let start = u64::from(OWN_ELEMENTS.unsigned_abs());
    length.saturating_mul(8).saturating_add(start)
}

/// The address of the first element of an array. The other elements are behind it.
#[must_use]
#[inline]
pub fn elements(array: u64) -> u64 {
    memory::read(array, ELEMENTS)
}

/// The element at a position that an array has.
#[must_use]
#[inline]
pub fn element(array: u64, position: u64) -> u64 {
    memory::read(elements(array).wrapping_add(position.wrapping_mul(8)), 0)
}

/// Writes the element at a position that an array has room for, while nobody else reads it.
#[inline]
pub fn set_element(array: u64, position: u64, word: u64) {
    memory::write(
        elements(array).wrapping_add(position.wrapping_mul(8)),
        0,
        word,
    );
}

/// The tag of an array of numbers that is a secret, so that its memory is overwritten when it is
/// freed.
const SECRET: u16 = 1;

/// Makes an array of numbers a secret and gives back a reference to it: the array itself if only
/// the caller can reach it, or else a copy.
#[must_use]
pub fn hidden(array: u64) -> u64 {
    let length = memory::read(array, LENGTH);
    let secret = if count(array) == 1 {
        retain(array);
        array
    } else {
        let copy = new_array(length, Kind::Numbers);
        for position in 0..length {
            set_element(copy, position, element(array, position));
        }
        copy
    };
    let shape = memory::read(secret, SHAPE);
    memory::write(secret, SHAPE, shape | (u64::from(SECRET) << 16));
    secret
}

/// Overwrites the elements of an array with this shape that is freed, if it is a secret.
fn wipe_secret(array: u64, shape: u64) {
    if Shape::tag_of(shape) == u64::from(SECRET) {
        memory::wipe(elements(array), 0, shape >> 32);
    }
}

/// Lets go of a reference whose count is not above one.
pub fn release(object: u64) {
    match checks::checking() {
        Checking::No => return release_unchecked(object, reuse::free),
        Checking::Sampled => return release_unchecked(object, reuse::free_sampled),
        Checking::Counted | Checking::Marked => {}
    }
    let mut left = Left::new();
    let mut next = Some(object);
    while let Some(object) = next {
        check(object);
        if is_last(object) {
            left.push_objects(object);
            let shape = memory::read(object, SHAPE);
            match Kind::from_code(shape & 0xff) {
                Some(Kind::Native) => upward::native_freed(object),
                Some(Kind::Numbers) => wipe_secret(object, shape),
                Some(Kind::Fields | Kind::Closure | Kind::Text | Kind::Objects) | None => {}
            }
            free(object);
        }
        next = left.pop();
    }
}

/// `release` while objects are not checked: the same objects are freed, in the same order, but
/// what is checked or counted for the check is left out, the shape of an object is read once, only
/// the fields that hold objects are visited, and the list of objects that are left is made only
/// for an object that holds others. Most objects that are freed hold none.
fn release_unchecked(object: u64, free: impl Fn(*mut u8)) {
    if !is_last(object) {
        return;
    }
    let mut left: Option<Left> = None;
    let mut next = object;
    loop {
        let shape = memory::read(next, SHAPE);
        match Kind::from_code(shape & 0xff) {
            Some(Kind::Fields | Kind::Closure) => {
                let fields = u32::try_from(shape >> 32).unwrap_or(u32::MAX);
                let mut mask = memory::read(next, MASK) & fields_mask(fields);
                while mask != 0 {
                    let field = mask.trailing_zeros();
                    mask &= mask - 1;
                    left.get_or_insert_with(Left::new)
                        .push(memory::read(next, field_offset(field)));
                }
                if fields > MASKED {
                    left.get_or_insert_with(Left::new)
                        .push_fields(next, fields, MASKED);
                }
            }
            Some(Kind::Objects) => {
                let length = memory::read(next, LENGTH);
                for position in 0..length {
                    left.get_or_insert_with(Left::new)
                        .push(element(next, position));
                }
            }
            Some(Kind::Native) => upward::native_freed(next),
            Some(Kind::Numbers) => wipe_secret(next, shape),
            Some(Kind::Text) | None => {}
        }
        free(memory::pointer(next));
        next = loop {
            let Some(object) = left.as_mut().and_then(Left::pop) else {
                return;
            };
            if is_last(object) {
                break object;
            }
        };
    }
}

/// The bits of the first mask of an object with `fields` fields that stand for one of them.
fn fields_mask(fields: u32) -> u64 {
    u64::MAX
        .checked_shr(64_u32.saturating_sub(fields))
        .unwrap_or(0)
}

/// Lets go of one reference to any object, as compiled code does inline: a count above one goes
/// down by one, a count of one or a shared object goes through `release`, and a static object
/// stays. Compiled code calls this on the paths that are rarely taken, where the inline code
/// would only make the program longer.
pub fn drop_reference(object: u64) {
    check(object);
    let count = count(object);
    if count > 1 {
        memory::write(object, COUNT, (count - 1).cast_unsigned());
    } else if count != STATIC {
        release(object);
    }
}

/// Lowers the count of `object`, and says whether that was its last reference.
fn is_last(object: u64) -> bool {
    let count = count(object);
    if count < 0 {
        return memory::atomic_count(object).fetch_add(1, Ordering::AcqRel) == -1;
    }
    if count > 1 {
        memory::write(object, COUNT, (count - 1).cast_unsigned());
    }
    count == 1
}

/// Adds a reference to any object.
pub fn retain(object: u64) {
    check(object);
    let count = count(object);
    if count > 0 {
        memory::write(object, COUNT, (count + 1).cast_unsigned());
    } else if count < 0 {
        retain_shared(object);
    }
}

/// The field at a position of an object with fields.
#[must_use]
#[inline]
pub fn field(object: u64, field: u32) -> u64 {
    memory::read(object.wrapping_add(u64::from(field) * 8), FIELDS)
}

/// Writes the field at a position of an object with fields, which nobody else reads meanwhile.
#[inline]
pub fn set_field(object: u64, field: u32, word: u64) {
    memory::write(object.wrapping_add(u64::from(field) * 8), FIELDS, word);
}

/// Whether the masks of an object with `fields` fields say that field `field` holds an object.
#[must_use]
pub(crate) fn is_marked(object: u64, fields: u32, field: u32) -> bool {
    asterion_abi::mask_offset(fields, field)
        .is_some_and(|mask| memory::read(object, mask) & (1 << (field % MASKED)) != 0)
}

/// Takes the object out of the one field of a cell that tasks share, and gives back the field to put it
/// or another one in. The field is 0 meanwhile, for a few steps of the processor and never while code
/// of the program runs, so other tasks just look again.
fn take_from_cell(cell: u64) -> (&'static AtomicU64, u64) {
    let field = memory::atomic_word(cell, field_offset(0));
    let mut looks = 0_u32;
    loop {
        let object = field.swap(0, Ordering::Acquire);
        if object != 0 {
            return (field, object);
        }
        looks += 1;
        if looks.is_multiple_of(64) {
            // The thread that has it may not be running.
            thread::yield_now();
        } else {
            hint::spin_loop();
        }
    }
}

/// Puts an object into a cell, takes over its reference, and gives back the object that was there with its
/// reference. If tasks share the cell, they see this as one step.
#[must_use]
pub fn swap_cell(cell: u64, value: u64) -> u64 {
    if count(cell) > 0 {
        let before = field(cell, 0);
        memory::write(cell, field_offset(0), value);
        return before;
    }
    share(value);
    let (place, before) = take_from_cell(cell);
    place.store(value, Ordering::Release);
    before
}

/// The object in a cell now, with a reference of its own.
#[must_use]
pub fn read_cell(cell: u64) -> u64 {
    if count(cell) > 0 {
        let now = field(cell, 0);
        retain(now);
        return now;
    }
    let (place, now) = take_from_cell(cell);
    retain(now);
    place.store(now, Ordering::Release);
    now
}

/// Puts `after` into a cell if `before` is still there, and gives back whether it was. Who has a
/// reference to `before` knows that no other object can have its address meanwhile.
#[must_use]
pub fn replace_cell(cell: u64, before: u64, after: u64) -> bool {
    if count(cell) > 0 {
        let is_there = field(cell, 0) == before;
        if is_there && before != after {
            retain(after);
            release(swap_cell(cell, after));
        }
        return is_there;
    }
    share(after);
    let (place, now) = take_from_cell(cell);
    if now != before || before == after {
        place.store(now, Ordering::Release);
        return now == before;
    }
    retain(after);
    place.store(after, Ordering::Release);
    release(before);
    true
}

/// The number of fields of an object with fields.
#[must_use]
pub fn field_count(object: u64) -> u32 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.fields)
}

/// Adds a reference to an object that tasks share.
pub fn retain_shared(object: u64) {
    check(object);
    memory::atomic_count(object).fetch_sub(1, Ordering::Relaxed);
}

/// Marks an object and everything that it holds as shared by tasks that may run at the same time,
/// so that their counts change atomically from now on: a count of `-n` is `n` references (the
/// scheme of Lean 4, decision 0027). Stops at objects that are static or marked already. Only the
/// task that owns the object may call this, before others can reach it.
pub fn share(object: u64) {
    let mut left = Left::new();
    left.push(object);
    while let Some(object) = left.pop() {
        check(object);
        let count = count(object);
        if count <= 0 {
            continue;
        }
        memory::write(object, COUNT, (-count).cast_unsigned());
        left.push_objects(object);
        left.push_handlers(object);
    }
}

/// Makes an object and everything that it holds static.
pub fn make_static(object: u64) {
    let mut left = Left::new();
    left.push(object);
    while let Some(object) = left.pop() {
        if count(object) == STATIC {
            continue;
        }
        check(object);
        memory::write(object, COUNT, STATIC.cast_unsigned());
        checks::count_alive(-1);
        left.push_objects(object);
    }
}

/// The reference count of an object: negative while tasks share it. Read as an atomic number,
/// because other threads may change the count of a shared object at the same time; for one that is
/// not shared, it is the same plain read.
#[must_use]
pub fn count(object: u64) -> i64 {
    memory::atomic_count(object).load(Ordering::Relaxed)
}

/// Whether an object has one reference, which the caller knows of, so that it may change. A task
/// that has the only reference to a shared object is alone with it as well: no other can find it.
#[must_use]
pub fn is_only(object: u64) -> bool {
    match count(object) {
        1 => true,
        -1 => {
            // Sees what the task did that let go of the reference before.
            atomic::fence(Ordering::Acquire);
            true
        }
        _ => false,
    }
}

/// Where field `field` is.
#[must_use]
pub fn field_offset(field: u32) -> i32 {
    let field = i32::try_from(field).unwrap_or(i32::MAX / WORD - 3);
    FIELDS + field * WORD
}

fn free(object: u64) {
    checks::count_alive(-1);
    if !checks::marked() {
        reuse::free(memory::pointer(object));
        return;
    }
    let size = memory::read(object, -8);
    memory::write(object, -16, FREED_MARK);
    memory::fill(object, usize::try_from(size).unwrap_or(0), POISON);
    let mut freed = FREED.lock().unwrap_or_else(PoisonError::into_inner);
    freed.keep(object - MARKS, size);
    while let Some(oldest) = freed.next_to_reuse() {
        reuse::free(memory::pointer(oldest));
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use asterion_abi::{COUNT, FIELDS, Kind, MASK, OWN_ELEMENTS, SHAPE, Shape, WORD};

    use super::{MOST_ELEMENTS, array_bytes, element, field, field_offset, is_only, set_element};
    use super::{alive, allocate, count, drop_reference, hidden, make_static, new_array, release};
    use super::{read_cell, replace_cell, retain, share, swap_cell};
    use crate::checks::{self, Checking};
    use crate::memory;

    /// A new object of three fields, with these values, of which those in `mask` are objects.
    fn three(values: [u64; 3], mask: u64) -> u64 {
        let object = allocate(THREE);
        memory::write(object, COUNT, 1);
        let shape = Shape {
            kind: Kind::Fields,
            tag: 0,
            fields: 3,
        };
        memory::write(object, SHAPE, shape.word());
        memory::write(object, MASK, mask);
        for (field, value) in (0..3).zip(values) {
            memory::write(object, field_offset(field), value);
        }
        object
    }

    // [TYP-60]
    #[test]
    fn each_element_of_the_largest_array_has_a_place_of_its_own() {
        let last = MOST_ELEMENTS - 1;
        let place = i64::try_from(last).map(|last| i64::from(FIELDS) + last * i64::from(WORD));
        let offset = u32::try_from(last).map(field_offset).map(i64::from);
        assert_eq!(offset, place);
    }

    // [PRG-36]
    #[test]
    fn the_memory_of_a_secret_is_overwritten_when_it_is_freed() {
        if checks::checking() != Checking::No {
            // The check overwrites every freed object itself.
            return;
        }
        let array = new_array(4, Kind::Numbers);
        for position in 0..4 {
            set_element(array, position, 7);
        }
        let shown = hidden(array);
        assert_eq!(shown, array);
        let copy = hidden(array);
        assert_ne!(copy, array);
        assert_eq!(element(copy, 3), 7);
        release(copy);
        // A thread takes back the block that it freed last, whose first word links free blocks.
        let again = allocate(array_bytes(4));
        assert_eq!(again, copy);
        for field in 0..4 {
            assert_eq!(memory::read(again, OWN_ELEMENTS + field * WORD), 0);
        }
        drop_reference(shown);
        drop_reference(array);
    }

    /// The bytes of an object of three fields.
    const THREE: u64 = 48;

    /// The number in the object in a cell of the test below.
    fn number(object: u64) -> u64 {
        memory::read(object, field_offset(0))
    }

    /// Adds one to the number in a cell, as `Cell.change` of the library does.
    fn add_one(cell: u64) {
        let mut is_done = false;
        while !is_done {
            let before = read_cell(cell);
            let after = three([number(before) + 1, 0, 0], 0);
            is_done = replace_cell(cell, before, after);
            release(before);
            release(after);
        }
    }

    /// Takes what is in the cell, and starts again with 0.
    fn take(cell: u64) -> u64 {
        let taken = swap_cell(cell, three([0, 0, 0], 0));
        let found = number(taken);
        release(taken);
        found
    }

    // [EFF-32]
    #[test]
    fn a_cell_loses_nothing_that_threads_do_at_the_same_time() {
        // Miri takes a thousand times as long, and tries other orders each time.
        const ROUNDS: u64 = if cfg!(miri) { 6 } else { 2000 };
        let cell = three([three([0, 0, 0], 0), 0, 0], 0b001);
        share(cell);
        let round = |_| {
            for _ in 0..9 {
                add_one(cell);
            }
            take(cell)
        };
        let taken: u64 = thread::scope(|scope| {
            let threads = [(); 4].map(|()| scope.spawn(|| (0..ROUNDS).map(round).sum::<u64>()));
            threads.map(|thread| thread.join().unwrap()).iter().sum()
        });
        let last = read_cell(cell);
        // Shared, with the reference of the cell and this one.
        assert_eq!(count(last), -2);
        assert_eq!(taken + number(last), 4 * 9 * ROUNDS);
        release(last);
        release(cell);
    }

    // [ARC-19]
    #[test]
    fn an_object_that_threads_share_is_freed_once_after_its_last_use() {
        let inner = three([1, 2, 3], 0);
        let outer = three([inner, 5, 6], 0b001);
        share(outer);
        retain(outer);
        retain(inner);
        thread::scope(|scope| {
            scope.spawn(|| {
                assert_eq!(field(outer, 1), 5);
                retain(outer);
                release(outer);
                drop_reference(outer);
            });
            scope.spawn(|| {
                assert_eq!(field(inner, 0), 1);
                release(inner);
            });
            scope.spawn(|| {
                // Whoever is alone with an object changes it in its place.
                if is_only(outer) {
                    memory::write(outer, field_offset(1), 50);
                }
                release(outer);
            });
        });
    }

    // [EFF-32]
    #[test]
    fn a_value_that_was_read_from_a_cell_stays_while_threads_change_the_cell() {
        let cell = three([three([1, 0, 0], 0), 0, 0], 0b001);
        share(cell);
        let round = |own: u64, count: u64| {
            let new = three([own * 10 + count, 0, 0], 0);
            if own == 0 {
                release(swap_cell(cell, new));
                return;
            }
            let now = read_cell(cell);
            assert!(number(now) < 30);
            if own == 1 && !replace_cell(cell, now, new) {
                // Another one was faster.
                thread::yield_now();
            }
            release(now);
            release(new);
        };
        thread::scope(|scope| {
            for own in 0..3 {
                scope.spawn(move || [0, 1, 2].map(|number| round(own, number)));
            }
        });
        release(cell);
    }

    // [ARC-18]
    #[test]
    fn freeing_without_the_check_frees_the_same_objects_in_the_same_order() {
        if checks::checking() != Checking::No {
            // The check keeps freed memory for a while, so the order cannot be seen here.
            return;
        }
        let first = three([1, 2, 3], 0);
        let held = three([4, 5, 6], 0);
        let last = three([7, 8, 9], 0);
        retain(held);
        let parent = three([first, held, last], 0b111);
        release(parent);
        assert_eq!(count(held), 1);
        // A thread takes back the blocks that it freed the last one first. The parent goes first,
        // then the objects that it held, from its last field to its first, as with the check.
        assert_eq!(allocate(THREE), first);
        assert_eq!(allocate(THREE), last);
        assert_eq!(allocate(THREE), parent);
    }

    // [ARC-19]
    #[test]
    fn dropping_a_reference_changes_the_count_as_the_inline_code_does() {
        let (before, _) = alive();
        let plain = new_array(1, Kind::Numbers);
        retain(plain);
        assert_eq!(count(plain), 2);
        drop_reference(plain);
        assert_eq!(count(plain), 1);
        drop_reference(plain);
        assert_eq!(alive().0, before);

        let shared = new_array(1, Kind::Numbers);
        share(shared);
        retain(shared);
        assert_eq!(count(shared), -2);
        drop_reference(shared);
        assert_eq!(count(shared), -1);
        drop_reference(shared);
        assert_eq!(alive().0, before);

        let fixed = new_array(1, Kind::Numbers);
        make_static(fixed);
        drop_reference(fixed);
        retain(fixed);
        assert_eq!(count(fixed), 0);
    }
}
