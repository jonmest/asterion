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

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, MASKED, SHAPE, STATIC, Shape, WORD};

use crate::checks::{self, Checking};
use crate::left::{self, Gone, Left, share};
use crate::objects::{arrays, parts};
use crate::reuse::Freed;
use crate::{entries, memory, reuse, samples, upward};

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
    // The usual case of a small object on a thread that keeps blocks and checks nothing.
    if checks::is_off() {
        let size = usize::try_from(bytes.max(8)).ok()?;
        let block = reuse::take(size);
        if !block.is_null() {
            return Some(memory::address(block));
        }
    }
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
#[inline(never)]
pub fn allocate(bytes: u64) -> u64 {
    allocate_here(bytes)
}

/// `allocate` as a part of its caller. Only the function that compiled code calls has it: a function that
/// allocates now and then would only get longer, and its other ways slower.
#[must_use]
#[inline]
pub fn allocate_here(bytes: u64) -> u64 {
    let block = reuse::take(usize::try_from(bytes).unwrap_or(usize::MAX));
    if block.is_null() {
        allocate_another(bytes)
    } else {
        memory::address(block)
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

/// Stops the program if objects are marked and `object` does not have the mark of one that is
/// alive. Static objects have no mark.
pub(crate) fn check(object: u64) {
    if object == 0 || !checks::marked() || count(object) == STATIC {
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

/// Stops the program if objects are marked and something in `object` is closed when nobody has it any more, although the
/// compiler said that nothing is. It would be closed too late (`parts::Behind`).
pub(super) fn check_closes_nothing(object: u64) {
    if !checks::marked() {
        return;
    }
    let mut left = Left::new();
    left.push(object);
    let mut looks = 0..MOST_LOOKS;
    while let (Some(object), Some(_)) = (left.pop(), looks.next()) {
        let shape = memory::read(object, SHAPE);
        if shape & 0xff == Kind::Native.code() {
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

/// Lets go of a reference whose count is not above one.
#[inline(never)]
pub fn release(object: u64) {
    if object != 0 {
        release_here(object);
    }
}

/// `release` as a part of its caller, as `allocate_here`.
#[inline]
pub fn release_here(object: u64) {
    if count(object) != 1 {
        release_any(object);
        return;
    }
    if left::holds_nothing(object) {
        if reuse::put(memory::pointer(object)) {
            return;
        }
        release_any(object);
    } else {
        release_after(object);
    }
}

/// Lets go of an object that is no text or record with nothing inside: a plain array, or any other
/// object.
#[inline(never)]
fn release_after(object: u64) {
    if release_plain_array(object) {
        return;
    }
    release_any(object);
}

/// Lets go of a plain array and its elements when the caller has the last reference to it, and
/// says whether it did. A plain array has no room behind it and is no secret, and its elements
/// can be let go of without a list.
fn release_plain_array(object: u64) -> bool {
    if checks::checking() != Checking::No {
        return false;
    }
    let shape = memory::read(object, SHAPE);
    if shape & 0xfffb_0000 != 0 {
        return false;
    }
    match Kind::from_code(shape & 0xff) {
        Some(Kind::Numbers) => {
            reuse::free(memory::pointer(object));
            true
        }
        Some(Kind::Objects) => {
            let Ok(length) = usize::try_from(arrays::length(object)) else {
                return false;
            };
            let words = memory::words(arrays::elements(object), length);
            for &element in words {
                let count = count(element);
                if count == 0 || count > 1 {
                    continue;
                }
                if count == 1 && left::holds_nothing(element) {
                    continue;
                }
                return false;
            }
            for &element in words {
                let count = count(element);
                if count > 1 {
                    memory::write(element, COUNT, (count - 1).cast_unsigned());
                } else if count == 1 {
                    release_here(element);
                }
            }
            reuse::free(memory::pointer(object));
            true
        }
        _ => false,
    }
}

/// `release` for all objects, also while they are checked.
#[inline(never)]
fn release_any(object: u64) {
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
            if let Some(Kind::Text) = Kind::from_code(memory::read(object, SHAPE) & 0xff) {
                checks::count_text(memory::read(object, LENGTH));
            }
            let_go_of_held(object, |inner| left.push(inner));
            free(object);
        }
        next = left.pop();
    }
}

/// `release` while objects are not checked: the same objects are freed, in the same order, but
/// what is checked or counted for the check is left out, and only the fields that hold objects are
/// visited.
fn release_unchecked(object: u64, free: impl Fn(*mut u8)) {
    let mut gone = Gone::new();
    gone.let_go(object);
    while let Some(object) = gone.next() {
        let_go_of_held(object, |inner| gone.let_go(inner));
        free(memory::pointer(object));
    }
}

/// What happens to an object before its memory is freed. `let_go` gets each object that it has a reference to.
#[inline]
fn let_go_of_held(object: u64, mut let_go: impl FnMut(u64)) {
    let shape = memory::read(object, SHAPE);
    let kind = Kind::from_code(shape & 0xff);
    if let Some(Kind::Numbers | Kind::Objects) = kind {
        // While the part still has its reference to the array with the elements.
        parts::part_is_gone(object, &mut let_go);
    }
    left::visit_objects(object, shape, let_go);
    match kind {
        Some(Kind::Native) => native_freed(object),
        Some(Kind::Numbers) => arrays::wipe_secret(object),
        Some(Kind::Fields | Kind::Closure | Kind::Text | Kind::Objects) | None => {}
    }
}

/// Lets go of one reference to any object, as compiled code does inline: a count above one goes
/// down by one, a count of one or a shared object goes through `release`, and a static object
/// stays. Compiled code calls this on the paths that are rarely taken, where the inline code
/// would only make the program longer.
pub fn drop_reference(object: u64) {
    if object == 0 {
        return;
    }
    check(object);
    let count = count(object);
    if count > 1 {
        memory::write(object, COUNT, (count - 1).cast_unsigned());
    } else if count != STATIC {
        release(object);
    }
}

/// Lowers the count of `object`, and says whether that was its last reference.
pub(crate) fn is_last(object: u64) -> bool {
    let count = count(object);
    if count < 0 {
        return memory::atomic_count(object).fetch_add(1, Ordering::AcqRel) == -1;
    }
    if count > 1 {
        memory::write(object, COUNT, (count - 1).cast_unsigned());
    }
    count == 1
}

/// Tells the tasks that nobody has the object of one of their values any more, which takes their locks.
fn native_freed(object: u64) {
    entries::ask_for_room(entries::TO_LET_GO);
    upward::native_freed(object);
}

/// Adds a reference to any object.
pub fn retain(object: u64) {
    if object == 0 {
        return;
    }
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
    if object == 0 {
        return;
    }
    check(object);
    memory::atomic_count(object).fetch_sub(1, Ordering::Relaxed);
}

/// Says that a new object is not one of the program yet, only of Rust code that holds it. So whoever ends the program
/// meanwhile did not forget it, while objects are checked.
pub fn set_aside(object: u64) {
    check(object);
    checks::uncount(0);
    checks::count_alive(-1);
}

/// Says that an object from [`set_aside`] is one of the program now, or that it is let go of.
pub fn take_up(object: u64) {
    check(object);
    checks::count_alive(1);
}

/// The reference count of an object: negative while tasks share it. Read as an atomic number,
/// because other threads may change the count of a shared object at the same time; for one that is
/// not shared, it is the same plain read.
#[must_use]
pub fn count(object: u64) -> i64 {
    if object == 0 {
        return STATIC;
    }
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
    entries::ask_for_room(entries::TO_LET_GO);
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

    use super::{read_cell, replace_cell, retain, swap_cell};
    use crate::checks::{self, Checking};
    use crate::memory;
    use crate::objects::{MOST_ELEMENTS, Own, array_bytes, element, field, field_offset, is_only};
    use crate::objects::{
        alive, allocate, count, drop_reference, hidden, make_static, new_array, release, share,
    };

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
        let bytes = u64::from(asterion_abi::words_of(fields)) * 8 + 24;
        let object = allocate(bytes);
        let shape = Shape {
            kind: Kind::Fields,
            tag: 0,
            fields,
        };
        memory::write(object, COUNT, 1);
        memory::write(object, SHAPE, shape.word());
        for field in 0..fields {
            memory::write(object, field_offset(field), 7);
        }
        let held = [64, 129].map(|field| {
            let inner = three([1, 2, 3], 0);
            retain(inner);
            memory::write(object, field_offset(field), inner);
            inner
        });
        // The first mask marks nothing, and each of the others its first or second field.
        for (field, mask) in [(0, 0), (64, 1), (128, 2)] {
            let place = asterion_abi::mask_offset(fields, field).unwrap();
            memory::write(object, place, mask);
        }
        share(object);
        assert_eq!(held.map(count), [-2, -2]);
        release(object);
        assert_eq!(held.map(count), [-1, -1]);
        for inner in held {
            release(inner);
        }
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
