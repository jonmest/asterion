//! The memory of arrays, and who may write into it (EXP-07, decision 0121).

use asterion_abi::{COUNT, ELEMENTS, Kind, LENGTH, OWN_ELEMENTS, SHAPE, Shape};

use crate::{memory, objects, upward};

/// The most elements of an array: the place of each one is a number of bytes that fits into an `i32`.
pub const MOST_ELEMENTS: u64 = 268_435_452;

/// The tag of an array of numbers that is a secret, so that its memory is overwritten when it is
/// freed.
const SECRET: u16 = 1;

/// An array whose elements nobody else sees, so that they may change.
///
/// Everything that writes into an array needs one of these, and there are two ways to get it: a new array
/// ([`Own::new`]), and the question whether an array that is there may change ([`Own::of`]). So no other place can
/// decide this. It says nothing about references: who has one keeps it.
#[derive(Debug)]
pub struct Own(u64);

impl Own {
    /// A new array of `length` elements, which the caller fills in. Panics if they are too many (TYP-60).
    #[must_use]
    pub fn new(length: u64, kind: Kind) -> Own {
        if length > MOST_ELEMENTS {
            upward::panic("the array is too large");
        }
        let object = objects::allocate(array_bytes(length));
        let shape = Shape {
            kind,
            tag: 0,
            fields: u32::try_from(length).unwrap_or(u32::MAX),
        };
        memory::write(object, COUNT, 1);
        memory::write(object, SHAPE, shape.word());
        memory::write(object, LENGTH, length);
        let first = object + u64::from(OWN_ELEMENTS.unsigned_abs());
        memory::write(object, ELEMENTS, first);
        Own(object)
    }

    /// The array, if it may change: the caller has the only reference to it. This is the one place that answers
    /// that question.
    #[must_use]
    #[inline]
    pub fn of(array: u64) -> Option<Own> {
        objects::is_only(array).then_some(Own(array))
    }

    /// The array while it can still change.
    #[must_use]
    #[inline]
    pub fn array(&self) -> u64 {
        self.0
    }

    /// The array, for somebody who can show it to others.
    #[must_use]
    #[inline]
    pub fn done(self) -> u64 {
        self.0
    }

    /// How many elements it has room for.
    #[must_use]
    #[inline]
    pub fn room(&self) -> u64 {
        memory::read(self.0, SHAPE) >> 32
    }

    /// Writes the element at a position that it has room for.
    #[inline]
    pub fn set(&mut self, position: u64, word: u64) {
        memory::write(place(self.0, position), 0, word);
    }

    /// The words of all elements.
    #[inline]
    pub fn words(&mut self) -> &mut [u64] {
        let length = usize::try_from(length(self.0)).unwrap_or(0);
        memory::words_mut(elements(self.0), length)
    }

    /// Copies `count` elements of another array to a position that it has room for, without references of its own
    /// to them.
    #[inline]
    pub fn copy_from(&mut self, position: u64, source: u64, from: u64, count: u64) {
        if count != 0 {
            let bytes = usize::try_from(count).unwrap_or(0).saturating_mul(8);
            let words = memory::bytes(place(source, from), 0, bytes);
            memory::copy(place(self.0, position), 0, words);
        }
    }

    /// Moves `count` elements to another place in it, which has room for them.
    pub fn move_within(&mut self, from: u64, to: u64, count: u64) {
        let bytes = |count: u64| usize::try_from(count.saturating_mul(8)).unwrap_or(0);
        memory::copy_within(elements(self.0), bytes(from), bytes(to), bytes(count));
    }

    /// Changes how many of its elements count.
    #[inline]
    pub fn set_length(&mut self, length: u64) {
        memory::write(self.0, LENGTH, length);
    }

    /// Changes whether its elements are objects, before the first one that is.
    #[inline]
    pub fn set_kind(&mut self, kind: Kind) {
        let shape = memory::read(self.0, SHAPE);
        if shape & 0xff != kind.code() {
            memory::write(self.0, SHAPE, shape & !0xff | kind.code());
        }
    }

    fn make_secret(&mut self) {
        let shape = memory::read(self.0, SHAPE);
        memory::write(self.0, SHAPE, shape | (u64::from(SECRET) << 16));
    }
}

/// A new array of `length` elements that somebody else fills in: compiled code, or nobody if it has none.
#[must_use]
pub fn new_array(length: u64, kind: Kind) -> u64 {
    Own::new(length, kind).done()
}

/// The size of a new array of `length` elements, in bytes.
pub(crate) fn array_bytes(length: u64) -> u64 {
    let start = u64::from(OWN_ELEMENTS.unsigned_abs());
    length.saturating_mul(8).saturating_add(start)
}

/// The number of elements.
#[must_use]
#[inline]
pub fn length(array: u64) -> u64 {
    memory::read(array, LENGTH)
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
    memory::read(place(array, position), 0)
}

#[inline]
fn place(array: u64, position: u64) -> u64 {
    elements(array).wrapping_add(position.wrapping_mul(8))
}

/// Makes an array of numbers a secret and gives back a reference to it: the array itself if only
/// the caller can reach it, or else a copy.
#[must_use]
pub fn hidden(array: u64) -> u64 {
    let mut secret = if let Some(own) = Own::of(array) {
        objects::retain(array);
        own
    } else {
        let length = length(array);
        let mut copy = Own::new(length, Kind::Numbers);
        copy.copy_from(0, array, 0, length);
        copy
    };
    secret.make_secret();
    secret.done()
}

/// Overwrites the elements of an array with this shape that is freed, if it is a secret.
pub(super) fn wipe_secret(array: u64, shape: u64) {
    if Shape::tag_of(shape) == u64::from(SECRET) {
        memory::wipe(elements(array), 0, shape >> 32);
    }
}
