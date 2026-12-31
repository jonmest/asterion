//! What an object finds out about itself once and keeps, also while tasks share it.

use std::sync::atomic::Ordering;

use asterion_abi::{COUNT, LENGTH, MASK, STATIC};

use crate::{checks, memory, objects};

/// What was kept in a field before, or `None`.
#[must_use]
#[inline]
pub fn known(object: u64, field: u32) -> Option<u64> {
    let place = memory::atomic_word(object, objects::field_offset(field));
    let known = place.load(Ordering::Acquire);
    (known != 0).then_some(known)
}

/// Keeps a new array of numbers in a field that has been 0 and that no mask says to be an object, and gives
/// what the field has then. If tasks share the object, two of them can find out the same at the same time. The
/// first one keeps its array, and that of the other one is gone as if it had never been made, so a program
/// makes the same number of objects each time.
#[must_use]
pub fn keep(object: u64, field: u32, made: u64) -> u64 {
    let count = objects::count(object);
    if count > 0 {
        objects::set_field(object, field, made);
        let mask = memory::read(object, MASK);
        memory::write(object, MASK, mask | 1 << field);
        return made;
    }
    if count == STATIC {
        objects::make_static(made);
    } else {
        objects::share(made);
    }
    let place = memory::atomic_word(object, objects::field_offset(field));
    match place.compare_exchange(0, made, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => {
            // Only what frees the object reads the mask, and that is after this task let go of it.
            memory::atomic_word(object, MASK).fetch_or(1 << field, Ordering::Release);
            made
        }
        Err(first) => {
            unmake(made);
            first
        }
    }
}

/// Frees an array of numbers that nobody else has seen.
fn unmake(array: u64) {
    if objects::count(array) == STATIC {
        checks::count_alive(1);
        checks::uncount(0);
    }
    memory::write(array, COUNT, 1);
    checks::uncount(objects::array_bytes(memory::read(array, LENGTH)));
    objects::release(array);
}
