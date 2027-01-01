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
    FIELDS, HEADER, Kind, LENGTH, MOST_REFERENCES, SHAPE, Shape, TEXT_BYTES, WIDE_ALLOC, WORD,
};

use crate::checks::{self, Checking};
use crate::left::{self, Left, share};
use crate::objects::header;
use crate::reuse::Freed;
use crate::{entries, memory, reuse, samples, upward};

use super::release::{LEAST_SHARED, change_shared, release, step_count};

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

/// The bytes of an object and the word before its header, from the bytes that compiled code asks
/// for.
#[inline]
fn split_allocation(bytes: u64) -> (u64, u64) {
    if bytes & WIDE_ALLOC != 0 {
        (bytes & !WIDE_ALLOC, 8)
    } else {
        (bytes, 0)
    }
}

/// Reserves memory for an object of `bytes` bytes, or gives `None` when there is none. The high bit
/// asks for a wide object, with a word before its header.
#[must_use]
pub fn try_allocate(bytes: u64) -> Option<u64> {
    if bytes & WIDE_ALLOC == 0 && checks::is_off() {
        let size = usize::try_from(bytes.max(8)).ok()?;
        let block = reuse::take(size);
        if !block.is_null() {
            return Some(memory::address(block));
        }
    }
    let (bytes, prefix) = split_allocation(bytes);
    let checking = checks::checking();
    let marks = if checking == Checking::Marked {
        MARKS
    } else {
        0
    };
    let payload = bytes.max(8);
    let counted = payload.checked_add(prefix)?;
    let needed = counted.checked_add(marks)?;
    let size = usize::try_from(needed).ok()?;
    if checking == Checking::Sampled && samples::is_next(size) {
        let object = samples::take(size, prefix);
        return (object != 0).then_some(object);
    }
    let pointer = reuse::allocate(size);
    if pointer.is_null() {
        return None;
    }
    let start = memory::address(pointer);
    if matches!(checking, Checking::No | Checking::Sampled) {
        return Some(start.wrapping_add(prefix));
    }
    checks::count_alive(1);
    checks::count_bytes(counted);
    if marks == 0 {
        return Some(start.wrapping_add(prefix));
    }
    memory::write(start, 0, ALIVE_MARK);
    memory::write(start, 8, payload);
    Some(start.wrapping_add(MARKS + prefix))
}

/// Reserves memory for an object of `bytes` bytes.
#[must_use]
#[inline(never)]
pub fn allocate(bytes: u64) -> u64 {
    allocate_here(bytes)
}

/// `allocate` as a part of its caller. Only the function that compiled code calls has it: a function that
/// allocates now and then would only get longer, and its other ways slower.
#[must_use]
#[inline]
pub fn allocate_here(bytes: u64) -> u64 {
    if bytes & WIDE_ALLOC != 0 {
        return allocate_wide(bytes);
    }
    let block = reuse::take(usize::try_from(bytes).unwrap_or(usize::MAX));
    if block.is_null() {
        return allocate_another(bytes);
    }
    memory::address(block)
}

/// `allocate_here` for a wide object, with a word before its header.
#[inline(never)]
fn allocate_wide(bytes: u64) -> u64 {
    let payload = (bytes & !WIDE_ALLOC).max(8);
    let block = reuse::take(usize::try_from(payload.saturating_add(8)).unwrap_or(usize::MAX));
    if block.is_null() {
        allocate_another(bytes)
    } else {
        memory::address(block).wrapping_add(8)
    }
}

/// `allocate` if this thread has no memory at hand, or if somebody checks objects.
#[inline(never)]
fn allocate_another(bytes: u64) -> u64 {
    match try_allocate(bytes) {
        Some(object) => object,
        None => upward::panic("there is no memory left"),
    }
}

/// The word before an object of a wide object, or zero.
fn prefix_of(object: u64) -> i32 {
    if asterion_abi::header_kind(memory::read_header(object)) == 7 {
        8
    } else {
        0
    }
}

/// Stops the program if objects are marked and `object` does not have the mark of one that is
/// alive. Static objects have no mark.
pub(crate) fn check(object: u64) {
    if object == 0 || !checks::marked() || count(object) == 0 {
        return;
    }
    let prefix = prefix_of(object);
    match memory::read(object, -16 - prefix) {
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

/// Stops the program if objects are marked and something in `object` is closed when nobody has it any more, although the
/// compiler said that nothing is. It would be closed too late (`parts::Behind`).
pub(super) fn check_closes_nothing(object: u64) {
    if !checks::marked() {
        return;
    }
    check_closes_nothing_in(object);
}

/// Does the work of [`check_closes_nothing`] while objects are marked, also when `object` is zero.
fn check_closes_nothing_in(object: u64) {
    if object == 0 {
        return;
    }
    let mut left = Left::new();
    left.push(object);
    let mut looks = 0..MOST_LOOKS;
    while let (Some(object), Some(_)) = (left.pop(), looks.next()) {
        if object == 0 {
            continue;
        }
        let Some(shape) = header::shape(object) else {
            continue;
        };
        if shape.kind == Kind::Native {
            upward::panic(
                "the compiler made a mistake: an array shares its room for something that is closed when nobody has \
                 it any more",
            );
        }
        left::visit_objects(object, shape, |inner| left.push(inner));
        left::visit_handlers(object, shape, |inner| left.push(inner));
    }
}

/// How many objects one check looks at.
const MOST_LOOKS: u32 = 1000;

/// Adds a reference to any object.
pub fn retain(object: u64) {
    if object == 0 {
        return;
    }
    check(object);
    let word = memory::atomic_header(object).load(Ordering::Relaxed);
    let count = asterion_abi::header_count(word);
    if count > 0 {
        if count != MOST_REFERENCES {
            memory::write(object, HEADER, step_count(word, 1));
        }
    } else if count < 0 {
        retain_shared(object);
    }
}

/// Adds `times` references to any object, with one change of its count.
pub fn retain_many(object: u64, times: u64) {
    if object == 0 || times == 0 {
        return;
    }
    let word = memory::atomic_header(object).load(Ordering::Relaxed);
    let count = asterion_abi::header_count(word);
    if count == 0 {
        return;
    }
    check(object);
    if count > 0 {
        if count != MOST_REFERENCES {
            let raised = raise_count(count, times);
            memory::write(object, HEADER, asterion_abi::with_count(word, raised));
        }
    } else if count > LEAST_SHARED {
        retain_many_shared(object, times, word);
    }
}

/// The positive count of an object after `times` more references, up to the largest.
fn raise_count(count: i64, times: u64) -> i64 {
    let added = i64::try_from(times).unwrap_or(i64::MAX);
    count.saturating_add(added).min(MOST_REFERENCES)
}

/// The negative count of an object that tasks share after `times` more references.
fn lower_count(count: i64, times: u64) -> i64 {
    let added = i64::try_from(times).unwrap_or(i64::MAX);
    count.saturating_sub(added).max(LEAST_SHARED)
}

/// Adds `times` references to an object that tasks share, with atomic changes of its count.
fn retain_many_shared(object: u64, times: u64, mut word: u64) {
    let header = memory::atomic_header(object);
    loop {
        let count = asterion_abi::header_count(word);
        if count >= 0 || count <= LEAST_SHARED {
            return;
        }
        let lowered = lower_count(count, times);
        match header.compare_exchange_weak(
            word,
            asterion_abi::with_count(word, lowered),
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return,
            Err(other) => word = other,
        }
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

/// What the field of a shared cell holds while a task takes its value. It has a bit set that no
/// address of an object has on the native targets, and 0 is a value that a cell can hold: an
/// absent immediate option. Cells whose values are numbers use the word operations instead, which
/// never reserve a value.
const TAKING: u64 = 1 << 63;

/// Takes the object out of the one field of a cell that tasks share, and gives back the field to put it
/// or another one in. The field is [`TAKING`] meanwhile, for a few steps of the processor and never
/// while code of the program runs, so other tasks just look again.
fn take_from_cell(cell: u64) -> (&'static AtomicU64, u64) {
    let field = memory::atomic_word(cell, field_offset(0));
    let mut looks = 0_u32;
    loop {
        let object = field.swap(TAKING, Ordering::Acquire);
        if object != TAKING {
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
        if field(cell, 0) != before {
            return false;
        }
        if before != after {
            retain(after);
            memory::write(cell, field_offset(0), after);
            release(before);
        }
        return true;
    }
    let (place, now) = take_from_cell(cell);
    if now != before || before == after {
        place.store(now, Ordering::Release);
        return now == before;
    }
    share(after);
    retain(after);
    place.store(after, Ordering::Release);
    release(before);
    true
}

/// The number of fields of an object with fields.
#[must_use]
pub fn field_count(object: u64) -> u32 {
    header::fields(object)
}

/// Adds a reference to an object that tasks share.
pub fn retain_shared(object: u64) {
    if object == 0 {
        return;
    }
    check(object);
    let _ = change_shared(object, -1);
}

/// The bytes that an object held for Rust code takes, which while set aside is not counted.
fn held_bytes(object: u64) -> u64 {
    let Some(shape) = Shape::from_legacy(memory::read_atomic(object, SHAPE)) else {
        return 0;
    };
    if shape.kind != Kind::Text {
        return 0;
    }
    let length = memory::read(object, LENGTH);
    let room = u64::from(shape.fields);
    let head = u64::from(TEXT_BYTES.unsigned_abs());
    length.max(room).saturating_add(head)
}

/// Says that a new object is not one of the program yet, only of Rust code that holds it. So whoever ends the program
/// meanwhile did not forget it, while objects are checked.
pub fn set_aside(object: u64) {
    check(object);
    let bytes = held_bytes(object);
    checks::uncount(bytes);
    checks::count_alive(-1);
}

/// Says that an object from [`set_aside`] is one of the program now, or that it is let go of.
pub fn take_up(object: u64) {
    check(object);
    let bytes = held_bytes(object);
    checks::count_alive(1);
    checks::count_bytes(bytes);
}

/// The reference count of an object: negative while tasks share it. Read as an atomic number,
/// because other threads may change the count of a shared object at the same time; for one that is
/// not shared, it is the same plain read.
#[must_use]
pub fn count(object: u64) -> i64 {
    if object == 0 {
        return 0;
    }
    memory::read_count(object)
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

pub(super) fn free(object: u64) {
    checks::count_alive(-1);
    let block = header::block_start(object);
    if !checks::marked() {
        reuse::free(memory::pointer(block));
        return;
    }
    let prefix = object.wrapping_sub(block);
    let prefix = i32::try_from(prefix).unwrap_or(8);
    let size = memory::read(object, -8 - prefix);
    memory::write(object, -16, FREED_MARK);
    if prefix != 0 {
        memory::write(object, -16 - prefix, FREED_MARK);
    }
    memory::fill(object, usize::try_from(size).unwrap_or(0), POISON);
    entries::ask_for_room(entries::TO_LET_GO);
    let mut freed = FREED.lock().unwrap_or_else(PoisonError::into_inner);
    let counted = size.saturating_add(u64::try_from(prefix).unwrap_or(0));
    freed.keep(block - MARKS, counted);
    while let Some(oldest) = freed.next_to_reuse() {
        reuse::free(memory::pointer(oldest));
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use asterion_abi::{FIELDS, Kind, OWN_ELEMENTS, Shape, WORD, allocation_bytes};

    use super::{check_closes_nothing_in, read_cell, replace_cell, retain, retain_many, swap_cell};
    use crate::checks::{self, Checking};
    use crate::memory;
    use crate::objects::{MOST_ELEMENTS, Own, array_bytes, element, field, field_offset, is_only};
    use crate::objects::{
        alive, allocate, count, drop_reference, field_count, hidden, kind_of, make_static, mask,
        new_array, read_cell_word, release, replace_cell_word, set_mark, set_mark_compact,
        shape_of, share, swap_cell_word, tag_of, write_header,
    };

    /// A new object of three fields, with these values, of which those in `mask` are objects.
    fn three(values: [u64; 3], mask: u64) -> u64 {
        let object = allocate(allocation_bytes(3));
        let shape = Shape {
            kind: Kind::Fields,
            tag: 0,
            fields: 3,
        };
        write_header(object, shape, mask);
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
        let mut own = Own::new(4, Kind::Numbers);
        own.words().fill(7);
        let array = own.done();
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

    // [PRG-36]
    #[test]
    fn the_memory_of_a_secret_wide_array_is_overwritten_when_it_is_freed() {
        if checks::checking() != Checking::No {
            // The check overwrites every freed object itself.
            return;
        }
        let mut own = Own::new_words(4, Kind::Numbers, 2);
        for position in 0_u64..4 {
            own.set_words(position, &[position + 1, position + 101]);
        }
        let array = own.done();
        let shown = hidden(array);
        assert_eq!(shown, array);
        let copy = hidden(array);
        assert_ne!(copy, array);
        for position in 0_u64..4 {
            let offset = i32::try_from(position).unwrap_or(0) * 16;
            assert_eq!(memory::read(copy, OWN_ELEMENTS + offset), position + 1);
            assert_eq!(
                memory::read(copy, OWN_ELEMENTS + offset + 8),
                position + 101
            );
        }
        release(copy);
        let bytes = u64::from(OWN_ELEMENTS.unsigned_abs()) + 4 * 2 * u64::from(WORD.unsigned_abs());
        let again = allocate(bytes);
        assert_eq!(again, copy);
        for word in 0..8 {
            assert_eq!(memory::read(again, OWN_ELEMENTS + word * WORD), 0);
        }
        drop_reference(shown);
        drop_reference(array);
    }

    /// The bytes of an object of three fields.
    const THREE: u64 = 32;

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
    fn a_cell_of_one_task_reads_swaps_and_replaces_without_losing_a_reference() {
        let first = three([1, 0, 0], 0);
        let second = three([2, 0, 0], 0);
        let third = three([3, 0, 0], 0);
        let other = three([4, 0, 0], 0);
        let cell = three([first, 0, 0], 0b001);
        let now = read_cell(cell);
        assert_eq!(now, first);
        assert_eq!(count(first), 2);
        release(now);
        assert_eq!(count(first), 1);

        let before = swap_cell(cell, second);
        assert_eq!(before, first);
        assert_eq!(field(cell, 0), second);
        assert_eq!(count(second), 1);
        release(before);

        assert!(!replace_cell(cell, other, third));
        assert_eq!(field(cell, 0), second);
        assert_eq!(count(third), 1);
        assert!(replace_cell(cell, second, second));
        assert_eq!(field(cell, 0), second);
        assert_eq!(count(second), 1);
        assert!(replace_cell(cell, second, third));
        assert_eq!(field(cell, 0), third);
        assert_eq!(count(third), 2);

        release(third);
        release(other);
        release(cell);
    }

    // [EFF-32]
    #[test]
    fn a_cell_holds_zero_as_an_absent_option_without_counting_it() {
        let value = three([4, 0, 0], 0);
        let other = three([5, 0, 0], 0);
        let cell = three([0, 0, 0], 0b001);
        assert_eq!(read_cell(cell), 0);
        assert_eq!(swap_cell(cell, value), 0);
        assert_eq!(count(value), 1);
        assert_eq!(swap_cell(cell, 0), value);
        release(value);
        assert_eq!(read_cell(cell), 0);
        assert!(!replace_cell(cell, other, other));
        assert!(replace_cell(cell, 0, other));
        assert_eq!(count(other), 2);
        release(other);
        release(cell);
    }

    // [EFF-32]
    #[test]
    fn a_shared_cell_keeps_zero_while_tasks_take_its_value() {
        let cell = three([0, 0, 0], 0b001);
        share(cell);
        assert_eq!(read_cell(cell), 0);
        let value = three([1, 0, 0], 0);
        assert_eq!(swap_cell(cell, value), 0);
        assert_eq!(count(value), -1);
        assert_eq!(swap_cell(cell, 0), value);
        release(value);
        assert_eq!(read_cell(cell), 0);
        let fresh = three([2, 0, 0], 0);
        assert!(replace_cell(cell, 0, fresh));
        assert_eq!(count(fresh), -2);
        assert_eq!(swap_cell(cell, 0), fresh);
        release(fresh);
        release(cell);
    }

    // [EFF-32]
    #[test]
    fn a_replace_that_somebody_else_won_leaves_the_new_value_for_its_owner() {
        let old = three([1, 0, 0], 0);
        let other = three([2, 0, 0], 0);
        let cell = three([old, 0, 0], 0b001);
        share(cell);
        let fresh = three([3, 0, 0], 0);
        assert!(!replace_cell(cell, other, fresh));
        assert_eq!(count(fresh), 1);
        release(fresh);
        release(other);
        release(cell);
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

    // [ARC-18]
    #[test]
    fn a_small_array_of_leaves_frees_them_after_it_in_reverse() {
        if cfg!(miri) || checks::checking() != Checking::No {
            return;
        }
        let first = three([1, 2, 3], 0);
        let held = three([4, 5, 6], 0);
        let last = three([7, 8, 9], 0);
        retain(held);
        let mut own = Own::new(3, Kind::Objects);
        own.set(0, first);
        own.set(1, held);
        own.set(2, last);
        let array = own.done();
        release(array);
        assert_eq!(count(held), 1);
        assert_eq!(allocate(THREE), first);
        assert_eq!(allocate(THREE), last);
        release(held);
    }

    // [ARC-18]
    #[test]
    fn a_long_chain_is_freed_on_a_small_stack() {
        const LENGTH: u64 = if cfg!(miri) { 200 } else { 300_000 };
        let end = three([1, 2, 3], 0);
        retain(end);
        let chain = (0..LENGTH).fold(end, |rest, number| three([number, rest, 0], 0b010));
        thread::scope(|scope| {
            // With one call for each link, this stack would be full after some hundred of them.
            let small = thread::Builder::new().stack_size(64 * 1024);
            small.spawn_scoped(scope, || release(chain)).unwrap();
        });
        assert_eq!(count(end), 1);
        release(end);
    }

    // [ARC-19]
    #[test]
    fn an_array_frees_only_the_elements_that_nobody_else_has() {
        // More than a list on the stack would hold, and one of them twice.
        let elements: Vec<u64> = (0..40).map(|number| three([number, 0, 0], 0)).collect();
        let mut own = Own::new(41, Kind::Objects);
        for (position, element) in (0..).zip(&elements) {
            own.set(position, *element);
        }
        let [first, second, shared] = [0, 1, 2].map(|at| elements[at]);
        retain(first);
        own.set(40, first);
        let array = own.done();
        retain(second);
        retain(shared);
        share(shared);
        release(array);
        assert_eq!([second, shared].map(count), [1, -1]);
        assert_eq!([second, shared].map(number), [1, 2]);
        release(second);
        release(shared);
    }

    // [ARC-18]
    #[test]
    fn an_object_with_many_fields_lets_go_of_those_that_its_later_masks_mark() {
        let fields = 130;
        let object = allocate(allocation_bytes(fields));
        let shape = Shape {
            kind: Kind::Fields,
            tag: 0,
            fields,
        };
        write_header(object, shape, 0);
        for field in 0..fields {
            memory::write(object, field_offset(field), 7);
        }
        let held = [4, 64, 129].map(|field| {
            let inner = three([1, 2, 3], 0);
            retain(inner);
            memory::write(object, field_offset(field), inner);
            set_mark(object, fields, field);
            inner
        });
        share(object);
        assert_eq!(held.map(count), [-2, -2, -2]);
        release(object);
        assert_eq!(held.map(count), [-1, -1, -1]);
        for inner in held {
            release(inner);
        }
    }

    // [ARC-18]
    #[test]
    fn an_object_with_more_fields_than_the_header_has_room_for_keeps_its_shape_before_it() {
        let fields = asterion_abi::MAX_FIELDS + 1;
        let object = allocate(allocation_bytes(fields));
        let shape = Shape {
            kind: Kind::Fields,
            tag: 7,
            fields,
        };
        write_header(object, shape, 0);
        assert_eq!(shape_of(object), Some(shape));
        assert_eq!(kind_of(object), Some(Kind::Fields));
        let first = three([1, 2, 3], 0);
        let last = three([4, 5, 6], 0);
        retain(first);
        retain(last);
        memory::write(object, field_offset(0), first);
        memory::write(object, field_offset(fields - 1), last);
        set_mark(object, fields, 0);
        set_mark(object, fields, fields - 1);
        share(object);
        assert_eq!([first, last].map(count), [-2, -2]);
        release(object);
        assert_eq!([first, last].map(count), [-1, -1]);
        release(first);
        release(last);
    }

    // [ARC-19]
    #[test]
    fn a_count_at_the_largest_number_stays_for_ever() {
        let object = three([0, 0, 0], 0);
        memory::write_count(object, asterion_abi::MOST_REFERENCES);
        retain(object);
        assert_eq!(count(object), asterion_abi::MOST_REFERENCES);
        drop_reference(object);
        assert_eq!(count(object), asterion_abi::MOST_REFERENCES);
        memory::write_count(object, 1);
        release(object);
    }

    // [ARC-19]
    #[test]
    fn retaining_many_adds_all_the_references_with_one_change_of_the_count() {
        let plain = three([0, 0, 0], 0);
        retain_many(plain, 5);
        assert_eq!(count(plain), 6);
        memory::write_count(plain, asterion_abi::MOST_REFERENCES - 2);
        retain_many(plain, 5);
        assert_eq!(count(plain), asterion_abi::MOST_REFERENCES);
        memory::write_count(plain, 1);
        release(plain);

        let shared = three([0, 0, 0], 0);
        share(shared);
        retain_many(shared, 5);
        assert_eq!(count(shared), -6);
        memory::write_count(shared, i64::from(i32::MIN));
        retain_many(shared, 5);
        assert_eq!(count(shared), i64::from(i32::MIN));
        memory::write_count(shared, -1);
        release(shared);

        let fixed = three([0, 0, 0], 0);
        make_static(fixed);
        retain_many(fixed, 5);
        assert_eq!(count(fixed), 0);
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

    // [EFF-32]
    #[test]
    fn a_cell_of_numbers_keeps_every_immediate_value_across_tasks() {
        let plain = three([0, 0, 0], 0);
        assert_eq!(swap_cell_word(plain, 1), 0);
        assert_eq!(read_cell_word(plain), 1);
        assert!(replace_cell_word(plain, 1, u64::MAX));
        assert_eq!(swap_cell_word(plain, 0), u64::MAX);
        release(plain);

        let cell = three([0, 0, 0], 0);
        share(cell);
        assert_eq!(read_cell_word(cell), 0);
        assert_eq!(swap_cell_word(cell, 1), 0);
        assert_eq!(read_cell_word(cell), 1);
        assert_eq!(swap_cell_word(cell, u64::MAX), 1);
        assert_eq!(read_cell_word(cell), u64::MAX);
        assert!(replace_cell_word(cell, u64::MAX, 7));
        assert!(!replace_cell_word(cell, u64::MAX, 9));
        assert!(replace_cell_word(cell, 7, 7));
        assert_eq!(read_cell_word(cell), 7);
        assert_eq!(swap_cell_word(cell, 0), 7);
        release(cell);
    }

    // [ARC-14]
    #[test]
    fn checking_what_an_array_holds_skips_an_absent_zero() {
        check_closes_nothing_in(0);
    }

    // [ARC-19], [EFF-32]
    #[test]
    fn a_shared_object_can_be_read_while_another_task_marks_and_counts_it() {
        const ROUNDS: usize = if cfg!(miri) { 4 } else { 200 };
        for _ in 0..ROUNDS {
            let inner = three([1, 2, 3], 0);
            let object = three([inner, 0, 0], 0b001);
            share(object);
            thread::scope(|scope| {
                let reader = scope.spawn(|| {
                    for _ in 0..8 {
                        let _ = (
                            shape_of(object),
                            kind_of(object),
                            tag_of(object),
                            mask(object),
                            field_count(object),
                        );
                    }
                });
                let changer = scope.spawn(|| {
                    for _ in 0..4 {
                        set_mark_compact(object, 1);
                        retain(object);
                        release(object);
                    }
                });
                reader.join().unwrap();
                changer.join().unwrap();
            });
            release(object);
        }
    }
}
