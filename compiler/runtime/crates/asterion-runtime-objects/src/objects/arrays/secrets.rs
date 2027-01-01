//! Arrays of numbers whose memory is overwritten when they are freed.

use asterion_abi::{Kind, SHAPE};

use crate::{memory, objects};

use super::{Own, PART, SECRET, WHOLE, WIDE, length, own_elements, shape};

/// Makes an array of numbers a secret and gives back a reference to it: the array itself if only
/// the caller can reach it, or else a copy.
#[must_use]
pub fn hidden(array: u64) -> u64 {
    let secret = if let Some(own) = Own::of(array) {
        objects::retain(array);
        own
    } else {
        let length = length(array);
        let wide = shape(array) & WIDE != 0;
        let mut copy = if wide {
            Own::new_words(length, Kind::Numbers, 2)
        } else {
            Own::new(length, Kind::Numbers)
        };
        if wide {
            copy.copy_from_wide(0, array, 0, length);
        } else {
            copy.copy_from(0, array, 0, length);
        }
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
        let stride = if shape & WIDE == 0 { 1 } else { 2 };
        let words = (shape >> 32).saturating_mul(stride);
        memory::wipe(own_elements(array), 0, words);
    }
}
