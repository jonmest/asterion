//! The memory of arrays, and who may write into it (EXP-07, decision 0121).
//!
//! An array has its elements itself, or it is a **part** of an array that has: an object with an address, a length, and
//! a reference to the one with the elements, which is called the **whole** here. A whole that has grown has free room
//! behind its elements. Whoever pushes to an array that others have too takes the next free places, if nobody was
//! faster, and gets a part that is longer. The others do not see that: they have their own lengths.
//!
//! `parts.rs` has the parts, and says who gets the free places.

use std::sync::atomic::Ordering;

use asterion_abi::{ELEMENTS, Kind, LENGTH, OWN_ELEMENTS, SHAPE};

use crate::objects::header;
use crate::{memory, objects, upward};

/// The most elements of an array: the place of each one is a number of bytes that fits into an `i32`.
pub const MOST_ELEMENTS: u64 = 268_435_452;

/// The bits of the tag of an array. The first is that of a secret, whose memory is overwritten when it is freed.
pub(super) const SECRET: u64 = 1 << 16;
/// The array is a part of another one.
pub(super) const PART: u64 = 1 << 17;
/// The array has the word that counts the places behind its elements.
pub(super) const GROWN: u64 = 1 << 18;
/// Somebody took places there.
pub(super) const TAKEN: u64 = 1 << 19;
/// The array of numbers has elements of two words each.
pub(super) const WIDE: u64 = 1 << 20;

/// In the word behind the places of a grown whole, one part. The places that were taken are in the bits below. There
/// are never as many parts as bits above, because each one is an object.
pub(super) const ONE_PART: u64 = 1 << 32;
/// In the same word: the last part is gone, and what is in the places is being let go of. There are never as many places
/// as this bit says ([`MOST_ELEMENTS`]).
pub(super) const EMPTYING: u64 = 1 << 31;

/// Where a part has the address of the whole.
pub(super) const WHOLE: i32 = OWN_ELEMENTS;

/// An array whose elements nobody else sees, so that they may change.
///
/// Everything that writes into an array needs one of these, and there are two ways to get it: a new array
/// ([`Own::new`]), and the question whether an array that is there may change ([`Own::of`]). So no other place can
/// decide this. It says nothing about references: who has one keeps it.
#[derive(Debug)]
pub struct Own {
    array: u64,
    /// The array that has the elements, which is the same if it is no part.
    whole: u64,
}

impl Own {
    /// A new array of `length` elements, which the caller fills in. Panics if they are too many (TYP-60).
    #[must_use]
    pub fn new(length: u64, kind: Kind) -> Own {
        whole(length, array_bytes(length), kind.code())
    }

    /// A new array with room for more elements than the `length` that it has now.
    #[must_use]
    pub fn with_room(room: u64, length: u64, kind: Kind) -> Own {
        let mut own = whole(
            room,
            array_bytes(room.saturating_add(1)),
            kind.code() | GROWN,
        );
        memory::write(place(own.array, room), 0, 0);
        own.set_length(length);
        own
    }

    /// The array, if it may change: the caller has the only reference to it, and to the array that has its elements.
    /// This is the one place that answers that question.
    #[must_use]
    #[inline]
    pub fn of(array: u64) -> Option<Own> {
        let own = Own::at_once(array);
        if own.is_some() {
            return own;
        }
        let whole = whole_if_alone(array);
        (whole != 0).then_some(Own { array, whole })
    }

    /// The first half of [`Own::of`], which finds the usual case with two comparisons: an array of one task with
    /// elements of its own, behind which nobody took places. After `None`, [`Own::of`] has the answer. A function that
    /// is called for each element asks this first, and does everything else in a function of its own.
    #[must_use]
    #[inline]
    pub fn at_once(array: u64) -> Option<Own> {
        // Nobody else can change the shape if there is one reference, so it is read as any other word.
        let is_usual =
            objects::count(array) == 1 && memory::read(array, SHAPE) & (PART | TAKEN) == 0;
        is_usual.then_some(Own {
            array,
            whole: array,
        })
    }

    /// Whether its elements are objects.
    #[must_use]
    #[inline]
    pub fn kind(&self) -> Kind {
        kind_of(memory::read(self.array, SHAPE))
    }

    /// The array while it can still change.
    #[must_use]
    #[inline]
    pub fn array(&self) -> u64 {
        self.array
    }

    /// The array, for somebody who can show it to others.
    #[must_use]
    #[inline]
    pub fn done(self) -> u64 {
        self.array
    }

    /// How many elements it has room for.
    #[must_use]
    #[inline]
    pub fn room(&self) -> u64 {
        let room = memory::read(self.whole, SHAPE) >> 32;
        if self.whole == self.array {
            room
        } else {
            room - self.start()
        }
    }

    /// How many elements the whole has before the first one of the array.
    #[inline]
    fn start(&self) -> u64 {
        start_in(self.whole, self.array)
    }

    /// Writes the element at a position that it has room for.
    #[inline]
    pub fn set(&mut self, position: u64, word: u64) {
        memory::write(place(self.array, position), 0, word);
    }

    /// The words of all elements.
    #[inline]
    pub fn words(&mut self) -> &mut [u64] {
        let length = usize::try_from(length(self.array)).unwrap_or(0);
        memory::words_mut(elements(self.array), length)
    }

    /// Copies `count` elements of another array to a position that it has room for, without references of its own
    /// to them. What was a secret stays one.
    #[inline]
    pub fn copy_from(&mut self, position: u64, source: u64, from: u64, count: u64) {
        copy(place(self.array, position), source, from, count);
        self.keep_secret(source);
    }

    /// Makes the array a secret if `source`, whose elements it gets, is one.
    #[inline]
    pub fn keep_secret(&mut self, source: u64) {
        if is_secret(source) {
            memory::write(self.whole, SHAPE, shape(self.whole) | SECRET);
        }
    }

    /// Moves `count` elements to another place in it, which has room for them.
    pub fn move_within(&mut self, from: u64, to: u64, count: u64) {
        let bytes = |count: u64| usize::try_from(count.saturating_mul(8)).unwrap_or(0);
        memory::copy_within(elements(self.array), bytes(from), bytes(to), bytes(count));
    }

    /// Changes how many of its elements count.
    #[inline]
    pub fn set_length(&mut self, length: u64) {
        memory::write(self.array, LENGTH, length);
        if self.whole != self.array {
            memory::write(self.whole, LENGTH, self.start() + length);
        }
    }

    /// Changes whether its elements are objects, before the first one that is.
    #[inline]
    pub fn set_kind(&mut self, kind: Kind) {
        for array in [self.array, self.whole] {
            let shape = shape(array);
            if shape & 0xff != kind.code() {
                memory::write(array, SHAPE, shape & !0xff | kind.code());
                header::set_kind(array, kind);
            }
        }
    }
}

/// A new object with elements of its own.
fn whole(room: u64, bytes: u64, shape: u64) -> Own {
    if room > MOST_ELEMENTS {
        upward::panic("the array is too large");
    }
    let array = objects::allocate(bytes);
    let kind = if shape & 0xff == Kind::Objects.code() {
        Kind::Objects
    } else {
        Kind::Numbers
    };
    header::write_plain_header(array, kind, 1);
    memory::write(array, SHAPE, shape | room << 32);
    memory::write(array, LENGTH, room);
    memory::write(array, ELEMENTS, own_elements(array));
    Own {
        array,
        whole: array,
    }
}

/// The whole of an array if only the caller has both, or 0. Whatever is behind the array in the whole was somebody's who
/// is gone.
#[cold]
#[inline(never)]
fn whole_if_alone(array: u64) -> u64 {
    if !objects::is_only(array) {
        return 0;
    }
    let whole = whole_of(array);
    if whole != array && !objects::is_only(whole) {
        return 0;
    }
    let end = start_in(whole, array) + length(array);
    let used = used(whole);
    memory::write(whole, LENGTH, end);
    let shape = shape(whole);
    if shape & TAKEN != 0 {
        let parts = memory::read(taken_place(whole), 0) & !(ONE_PART - 1);
        memory::write(taken_place(whole), 0, parts);
        memory::write(whole, SHAPE, shape & !TAKEN);
    }
    if shape & 0xff == Kind::Objects.code() {
        for position in end..used {
            objects::release(memory::read(own_elements(whole) + position * 8, 0));
        }
    }
    whole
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

/// The size of a new array of `length` elements of `words` words each.
pub(crate) fn array_bytes_words(length: u64, words: u64) -> u64 {
    array_bytes(length).saturating_add(length.saturating_mul(words.saturating_sub(1) * 8))
}

/// How many words each element of an array takes.
#[must_use]
#[inline]
pub fn width(array: u64) -> u64 {
    if shape(array) & WIDE == 0 { 1 } else { 2 }
}

/// Where the first word of an element of a wide array is.
#[inline]
pub(super) fn place_wide(array: u64, position: u64) -> u64 {
    elements(array).wrapping_add(position.wrapping_mul(16))
}

/// How many elements a wide whole has before the first one of an array in it.
#[inline]
pub(super) fn start_in_wide(whole: u64, array: u64) -> u64 {
    (elements(array) - own_elements(whole)) / 16
}

/// Where a grown wide whole counts the places that others took.
pub(super) fn taken_place_wide(whole: u64) -> u64 {
    own_elements(whole) + (shape(whole) >> 32) * 16
}

/// A new array of `length` elements of two words each, which compiled code fills in.
#[must_use]
pub fn new_array_wide(length: u64) -> u64 {
    Own::new_words(length, Kind::Numbers, 2).done()
}

impl Own {
    /// A new array of `length` elements of `words` words each.
    #[must_use]
    pub fn new_words(length: u64, kind: Kind, words: u64) -> Own {
        if words == 1 {
            return Self::new(length, kind);
        }
        whole(length, array_bytes_words(length, words), kind.code() | WIDE)
    }

    /// A new wide array with room for more elements than the `length` it has now.
    #[must_use]
    pub fn with_room_words(room: u64, length: u64, kind: Kind, words: u64) -> Own {
        if words == 1 {
            return Self::with_room(room, length, kind);
        }
        let mut own = whole(
            room,
            array_bytes_words(room.saturating_add(1), words),
            kind.code() | GROWN | WIDE,
        );
        memory::write(place_wide(own.array, room), 0, 0);
        own.set_length(length);
        own
    }

    /// How many words each element takes.
    #[must_use]
    #[inline]
    pub fn width(&self) -> u64 {
        width(self.array)
    }

    /// Writes all words of a wide element at a position that it has room for.
    #[inline]
    pub fn set_words(&mut self, position: u64, words: &[u64]) {
        let place = place_wide(self.array, position);
        for (index, word) in words.iter().enumerate() {
            if let Ok(offset) = i32::try_from(index.saturating_mul(8)) {
                memory::write(place, offset, *word);
            }
        }
    }

    /// The words of all elements of a wide array.
    #[inline]
    pub fn words_wide(&mut self) -> &mut [u64] {
        let length = length(self.array);
        memory::words_mut(
            elements(self.array),
            usize::try_from(length.saturating_mul(2)).unwrap_or(0),
        )
    }

    /// Copies `count` elements of another wide array, without references of its own to them.
    pub fn copy_from_wide(&mut self, position: u64, source: u64, from: u64, count: u64) {
        if count != 0 {
            let bytes = usize::try_from(count).unwrap_or(0).saturating_mul(16);
            let source_place = place_wide(source, from);
            let to = place_wide(self.array, position);
            if to == source_place {
                self.keep_secret(source);
                return;
            }
            memory::copy(to, 0, memory::bytes(source_place, 0, bytes));
        }
        self.keep_secret(source);
    }
}

/// The kind, the bits of the tag, and the room. Tasks can set a bit of it at the same time.
#[inline]
pub(super) fn shape(array: u64) -> u64 {
    memory::atomic_word(array, SHAPE).load(Ordering::Relaxed)
}

/// Whether the elements are objects.
#[must_use]
#[inline]
pub fn kind(array: u64) -> Kind {
    kind_of(shape(array))
}

#[inline]
fn kind_of(shape: u64) -> Kind {
    if shape & 0xff == Kind::Objects.code() {
        Kind::Objects
    } else {
        Kind::Numbers
    }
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
pub(super) fn place(array: u64, position: u64) -> u64 {
    elements(array).wrapping_add(position.wrapping_mul(8))
}

fn copy(to: u64, source: u64, from: u64, count: u64) {
    if count != 0 {
        let bytes = usize::try_from(count).unwrap_or(0).saturating_mul(8);
        memory::copy(to, 0, memory::bytes(place(source, from), 0, bytes));
    }
}

/// Where a whole has its elements.
#[inline]
pub(super) fn own_elements(whole: u64) -> u64 {
    whole + u64::from(OWN_ELEMENTS.unsigned_abs())
}

/// The array that has the elements of an array.
#[inline]
pub(super) fn whole_of(array: u64) -> u64 {
    if shape(array) & PART == 0 {
        array
    } else {
        memory::read(array, WHOLE)
    }
}

/// How many elements a whole has before the first one of an array in it.
#[inline]
pub(super) fn start_in(whole: u64, array: u64) -> u64 {
    (elements(array) - own_elements(whole)) / 8
}

/// Where a grown whole counts the places that others took.
pub(super) fn taken_place(whole: u64) -> u64 {
    own_elements(whole) + (shape(whole) >> 32) * 8
}

/// How many elements a whole has: its own, and those that others put behind them.
pub(super) fn used(whole: u64) -> u64 {
    let taken = if shape(whole) & TAKEN == 0 {
        0
    } else {
        memory::atomic_word(taken_place(whole), 0).load(Ordering::Acquire) % EMPTYING
    };
    length(whole) + taken
}

/// Gives each object that an array has a reference to: its elements, or the whole of a part.
pub(crate) fn each_held(array: u64, mut each: impl FnMut(u64)) {
    let shape = shape(array);
    if shape & PART != 0 {
        each(memory::read(array, WHOLE));
    } else if shape & 0xff == Kind::Objects.code() {
        for position in 0..used(array) {
            let element = memory::read(own_elements(array) + position * 8, 0);
            if element != 0 {
                each(element);
            }
        }
    }
}

/// Whether an array holds no object and has nothing to wipe before it is freed.
#[must_use]
pub(crate) fn holds_nothing(array: u64) -> bool {
    let shape = shape(array);
    if shape & (SECRET | PART | TAKEN) != 0 {
        return false;
    }
    kind_of(shape) == Kind::Numbers || length(array) == 0
}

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
    shape(whole_of(array)) & SECRET != 0
}

/// Overwrites the elements of an array that is freed, if it is a secret.
pub(super) fn wipe_secret(array: u64) {
    let shape = shape(array);
    if shape & SECRET != 0 {
        memory::wipe(own_elements(array), 0, shape >> 32);
    }
}

/// How many bytes an object is, if it is an array without free room.
pub(crate) fn bytes_of(array: u64) -> u64 {
    array_bytes(length(array))
}
