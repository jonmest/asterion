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

use std::collections::VecDeque;
use std::env;
use std::sync::atomic::{self, AtomicI64, AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, MASK, SHAPE, STATIC, Shape, WORD};

use crate::{memory, reuse, samples, upward};

/// How many objects are alive: made, and not freed or made static. Only counted while objects are
/// checked: every thread that makes or frees an object would change these words.
static ALIVE: AtomicI64 = AtomicI64::new(0);

/// How many objects were made, while objects are checked.
static MADE: AtomicI64 = AtomicI64::new(0);

/// The number of objects that are alive, and the number that were made, while objects are checked.
pub fn alive() -> (i64, i64) {
    (ALIVE.load(Ordering::Relaxed), MADE.load(Ordering::Relaxed))
}

/// What `ASTERION_CHECK_OBJECTS` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Checking {
    /// Unset or `0`: nothing.
    No,
    /// Nothing, but some objects are samples, for a list of those that live (`samples`).
    Sampled,
    /// The objects that are alive are counted.
    Counted,
    /// `2`: they are counted and marked.
    Marked,
}

/// What is done with every object. Every object that is made or freed asks, so the answer is one
/// atomic byte: 0 before `ASTERION_CHECK_OBJECTS` was read.
static CHECKING: AtomicU8 = AtomicU8::new(0);

fn checking() -> Checking {
    match CHECKING.load(Ordering::Relaxed) {
        1 => Checking::No,
        2 => Checking::Counted,
        3 => Checking::Marked,
        4 => Checking::Sampled,
        _ => {
            let read = match env::var_os("ASTERION_CHECK_OBJECTS") {
                None => Checking::No,
                Some(value) if value == "0" => Checking::No,
                Some(value) if value == "2" => Checking::Marked,
                Some(_) => Checking::Counted,
            };
            set_checking(read);
            read
        }
    }
}

fn set_checking(checking: Checking) {
    let code = match checking {
        Checking::No => 1,
        Checking::Counted => 2,
        Checking::Marked => 3,
        Checking::Sampled => 4,
    };
    CHECKING.store(code, Ordering::Relaxed);
}

/// Takes samples of the objects from now on (`samples`), unless they are checked: a checked object
/// is where its marks are.
pub fn sample() {
    if checking() == Checking::No {
        set_checking(Checking::Sampled);
    }
}

/// Counts objects that became alive or stopped being alive, while objects are checked.
fn count_alive(change: i64) {
    if matches!(checking(), Checking::No | Checking::Sampled) {
        return;
    }
    ALIVE.fetch_add(change, Ordering::Relaxed);
    if change > 0 {
        MADE.fetch_add(change, Ordering::Relaxed);
    }
}

/// The words before an object while objects are marked: the mark, and the size of the object.
const MARKS: u64 = 16;

/// The mark of an object that is alive.
const ALIVE_MARK: u64 = u64::from_le_bytes(*b"ASTALIVE");

/// The mark of an object that was freed.
const FREED_MARK: u64 = u64::from_le_bytes(*b"ASTFREED");

/// The byte that overwrites a freed object. Its words are negative, so that compiled code calls
/// this library for any change of the count.
const POISON: u8 = 0xdb;

/// How many freed objects are kept before their memory is reused.
const KEPT: usize = 1 << 18;

/// The freed objects that are kept, the oldest first.
static FREED: Mutex<VecDeque<u64>> = Mutex::new(VecDeque::new());

/// Whether objects are marked: `ASTERION_CHECK_OBJECTS=2`.
fn marked() -> bool {
    checking() == Checking::Marked
}

/// Reserves memory for an object of `bytes` bytes, or gives `None` when there is none.
#[must_use]
pub fn try_allocate(bytes: u64) -> Option<u64> {
    let checking = checking();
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
    count_alive(1);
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
    if !marked() || count(object) == STATIC {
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

/// A new array of `length` elements, which the caller fills in.
#[must_use]
pub fn new_array(length: u64, kind: Kind) -> u64 {
    let capacity = u32::try_from(length).unwrap_or(u32::MAX);
    let object = allocate(length.saturating_mul(8).saturating_add(24));
    let shape = Shape {
        kind,
        tag: 0,
        fields: capacity,
    };
    memory::write(object, COUNT, 1);
    memory::write(object, SHAPE, shape.word());
    memory::write(object, LENGTH, length);
    object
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
        for element in 0..u32::try_from(length).unwrap_or(0) {
            let place = field_offset(element);
            memory::write(copy, place, memory::read(array, place));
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
        memory::wipe(array, FIELDS, shape >> 32);
    }
}

/// Lets go of a reference whose count is not above one.
pub fn release(object: u64) {
    match checking() {
        Checking::No => return release_unchecked(object, reuse::free),
        Checking::Sampled => return release_unchecked(object, reuse::free_sampled),
        Checking::Counted | Checking::Marked => {}
    }
    let mut left = Left::new();
    let mut next = Some(object);
    while let Some(object) = next {
        check(object);
        if is_last(object) {
            push_objects(object, &mut left);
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
            }
            Some(Kind::Objects) => {
                let length = memory::read(next, LENGTH);
                for element in 0..u32::try_from(length).unwrap_or(0) {
                    left.get_or_insert_with(Left::new)
                        .push(memory::read(next, field_offset(element)));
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

/// The bits of a mask of fields that stand for the first `fields` fields, of at most 64.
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
pub fn field(object: u64, field: u32) -> u64 {
    memory::read(object, field_offset(field))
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
        push_objects(object, &mut left);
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
        count_alive(-1);
        push_objects(object, &mut left);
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

/// How many objects `Left` keeps on the stack before it needs memory of its own.
const NEAR: usize = 16;

/// The objects that are left to visit, the last one first. The first `NEAR` are on the stack, so
/// that letting go of or sharing an ordinary object needs no memory.
struct Left {
    near: [u64; NEAR],
    /// How many of `near` are used.
    used: usize,
    /// The objects that came while `near` was full, after those in it.
    far: Vec<u64>,
}

impl Left {
    const fn new() -> Left {
        Left {
            near: [0; NEAR],
            used: 0,
            far: Vec::new(),
        }
    }

    fn push(&mut self, object: u64) {
        if self.far.is_empty()
            && let Some(slot) = self.near.get_mut(self.used)
        {
            *slot = object;
            self.used += 1;
            return;
        }
        self.far.push(object);
    }

    fn pop(&mut self) -> Option<u64> {
        if let Some(object) = self.far.pop() {
            return Some(object);
        }
        self.used = self.used.checked_sub(1)?;
        self.near.get(self.used).copied()
    }
}

/// Adds the objects that `object` holds to `left`.
fn push_objects(object: u64, left: &mut Left) {
    let Some(shape) = Shape::from_word(memory::read(object, SHAPE)) else {
        return;
    };
    match shape.kind {
        Kind::Fields | Kind::Closure => {
            let mask = memory::read(object, MASK);
            for field in 0..shape.fields.min(64) {
                if mask & (1 << field) != 0 {
                    left.push(memory::read(object, field_offset(field)));
                }
            }
        }
        Kind::Objects => {
            let length = memory::read(object, LENGTH);
            for element in 0..u32::try_from(length).unwrap_or(0) {
                left.push(memory::read(object, field_offset(element)));
            }
        }
        Kind::Text | Kind::Numbers | Kind::Native => {}
    }
}

/// Where field `field` is.
#[must_use]
pub fn field_offset(field: u32) -> i32 {
    let field = i32::try_from(field).unwrap_or(i32::MAX / WORD - 3);
    FIELDS + field * WORD
}

fn free(object: u64) {
    count_alive(-1);
    if !marked() {
        reuse::free(memory::pointer(object));
        return;
    }
    let size = memory::read(object, -8);
    memory::write(object, -16, FREED_MARK);
    memory::fill(object, usize::try_from(size).unwrap_or(0), POISON);
    let mut freed = FREED.lock().unwrap_or_else(PoisonError::into_inner);
    freed.push_back(object - MARKS);
    if freed.len() > KEPT
        && let Some(oldest) = freed.pop_front()
    {
        reuse::free(memory::pointer(oldest));
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};

    use super::{Checking, checking, field_offset};
    use super::{alive, allocate, count, drop_reference, hidden, make_static, new_array, release};
    use super::{retain, share};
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

    // [PRG-36]
    #[test]
    fn the_memory_of_a_secret_is_overwritten_when_it_is_freed() {
        if checking() != Checking::No {
            // The check overwrites every freed object itself.
            return;
        }
        let array = new_array(4, Kind::Numbers);
        for field in 0..4 {
            memory::write(array, field_offset(field), 7);
        }
        let shown = hidden(array);
        assert_eq!(shown, array);
        let copy = hidden(array);
        assert_ne!(copy, array);
        assert_eq!(memory::read(copy, field_offset(3)), 7);
        release(copy);
        // A thread takes back the block that it freed last, whose first word links free blocks.
        let again = allocate(24 + 4 * 8);
        assert_eq!(again, copy);
        for field in 0..4 {
            assert_eq!(memory::read(again, field_offset(field)), 0);
        }
        drop_reference(shown);
        drop_reference(array);
    }

    /// The bytes of an object of three fields.
    const THREE: u64 = 48;

    // [ARC-18]
    #[test]
    fn freeing_without_the_check_frees_the_same_objects_in_the_same_order() {
        if checking() != Checking::No {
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
