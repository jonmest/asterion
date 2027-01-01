//! The fields of cells that hold numbers, which do not have references to count.

use std::sync::atomic::Ordering;

use crate::memory;

use super::base::{count, field, field_offset};

/// The number in a cell now, while other tasks may change it.
#[must_use]
pub fn read_cell_word(cell: u64) -> u64 {
    if count(cell) > 0 {
        return field(cell, 0);
    }
    memory::atomic_word(cell, field_offset(0)).load(Ordering::Acquire)
}

/// Puts a number into a cell, and gives back the number that was there.
#[must_use]
pub fn swap_cell_word(cell: u64, value: u64) -> u64 {
    if count(cell) > 0 {
        let before = field(cell, 0);
        memory::write(cell, field_offset(0), value);
        return before;
    }
    memory::atomic_word(cell, field_offset(0)).swap(value, Ordering::AcqRel)
}

/// Puts `after` into a cell of numbers if `before` is still there, and gives back whether it was.
#[must_use]
pub fn replace_cell_word(cell: u64, before: u64, after: u64) -> bool {
    if count(cell) > 0 {
        if field(cell, 0) != before {
            return false;
        }
        if before != after {
            memory::write(cell, field_offset(0), after);
        }
        return true;
    }
    memory::atomic_word(cell, field_offset(0))
        .compare_exchange(before, after, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}
