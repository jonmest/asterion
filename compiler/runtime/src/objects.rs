//! Objects: making them, counting their references, and freeing them.
//!
//! Compiled code changes the count of an object that one task owns itself. It calls this library
//! when the count is not above one, or when tasks share the object.

use std::sync::atomic::{AtomicI64, Ordering};

use asterion_abi::{COUNT, FIELDS, Kind, LENGTH, MASK, SHAPE, STATIC, Shape, WORD};

use crate::{failure, memory};

/// How many objects are alive: made, and not freed or made static.
static ALIVE: AtomicI64 = AtomicI64::new(0);

/// How many objects were made.
static MADE: AtomicI64 = AtomicI64::new(0);

/// The number of objects that are alive, and the number that were made.
pub(crate) fn alive() -> (i64, i64) {
    (ALIVE.load(Ordering::Relaxed), MADE.load(Ordering::Relaxed))
}

/// Reserves memory for an object of `bytes` bytes.
pub(crate) fn allocate(bytes: u64) -> u64 {
    let size = usize::try_from(bytes.max(8)).unwrap_or(usize::MAX);
    // SAFETY: `malloc` has no requirements; a null result is handled below.
    let pointer = unsafe { libc::malloc(size) };
    if pointer.is_null() {
        failure::panic("there is no memory left");
    }
    ALIVE.fetch_add(1, Ordering::Relaxed);
    MADE.fetch_add(1, Ordering::Relaxed);
    memory::address(pointer)
}

/// A new array of `length` elements, which the caller fills in.
pub(crate) fn new_array(length: u64, kind: Kind) -> u64 {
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

/// Lets go of a reference whose count is not above one.
pub(crate) fn release(object: u64) {
    let mut left = Vec::new();
    let mut next = Some(object);
    while let Some(object) = next {
        if is_last(object) {
            push_objects(object, &mut left);
            free(object);
        }
        next = left.pop();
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
pub(crate) fn retain(object: u64) {
    let count = count(object);
    if count > 0 {
        memory::write(object, COUNT, (count + 1).cast_unsigned());
    } else if count < 0 {
        retain_shared(object);
    }
}

/// The field at a position of an object with fields.
pub(crate) fn field(object: u64, field: u32) -> u64 {
    memory::read(object, field_offset(field))
}

/// The number of fields of an object with fields.
pub(crate) fn field_count(object: u64) -> u32 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.fields)
}

/// Adds a reference to an object that tasks share.
pub(crate) fn retain_shared(object: u64) {
    memory::atomic_count(object).fetch_sub(1, Ordering::Relaxed);
}

/// Makes an object and everything that it holds static.
pub(crate) fn make_static(object: u64) {
    let mut left = vec![object];
    while let Some(object) = left.pop() {
        if count(object) == STATIC {
            continue;
        }
        memory::write(object, COUNT, STATIC.cast_unsigned());
        ALIVE.fetch_sub(1, Ordering::Relaxed);
        push_objects(object, &mut left);
    }
}

fn count(object: u64) -> i64 {
    memory::read(object, COUNT).cast_signed()
}

/// Adds the objects that `object` holds to `left`.
fn push_objects(object: u64, left: &mut Vec<u64>) {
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
        Kind::Text | Kind::Numbers => {}
    }
}

/// Where field `field` is.
pub(crate) fn field_offset(field: u32) -> i32 {
    let field = i32::try_from(field).unwrap_or(i32::MAX / WORD - 3);
    FIELDS + field * WORD
}

fn free(object: u64) {
    ALIVE.fetch_sub(1, Ordering::Relaxed);
    // SAFETY: `object` came from `malloc` in `allocate`, and this was its last reference.
    unsafe { libc::free(memory::pointer(object)) }
}
