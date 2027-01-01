//! Arrays of numbers whose memory is overwritten when they are freed.

use asterion_abi::{Kind, SHAPE};

use crate::{memory, objects};

use super::{Own, PART, SECRET, WHOLE, length, own_elements, shape};

/// Makes an array of numbers a secret and gives back a reference to it: the array itself if only
/// the caller can reach it, or else a copy.
#[must_use]
pub fn hidden(array: u64) -> u64 {
    let secret = if let Some(own) = Own::of(array) {
        objects::retain(array);
        own
    } else {
        let length = length(array);
        let mut copy = Own::new(length, Kind::Numbers);
        copy.copy_from(0, array, 0, length);
        copy
    };
    memory::write(secret.whole, SHAPE, shape(secret.whole) | SECRET);
    secret.done()
}

/// Whether the memory of an array is overwritten when it is freed.
#[must_use]
#[inline]
pub fn is_secret(array: u64) -> bool {
    let word = shape(array);
    if word & PART == 0 {
        word & SECRET != 0
    } else {
        shape(memory::read(array, WHOLE)) & SECRET != 0
    }
}

/// Overwrites the elements of an array that is freed, if it is a secret.
pub(crate) fn wipe_secret(array: u64) {
    let shape = shape(array);
    if shape & SECRET != 0 {
        memory::wipe(own_elements(array), 0, shape >> 32);
    }
}
