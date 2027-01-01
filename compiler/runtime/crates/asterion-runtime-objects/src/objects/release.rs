//! Freeing objects, and changing the counts that decide when an object is freed.

use std::mem::MaybeUninit;
use std::sync::atomic::Ordering;

use asterion_abi::{HEADER, Kind, LENGTH, MOST_REFERENCES};

use crate::checks::{self, Checking};
use crate::left::{self, Left};
use crate::objects::{arrays, header};
use crate::{entries, memory, reuse, upward};

use super::base::free;
use super::freeing::{let_go_of_held, release_unchecked_last};
use super::{array_holds_nothing, check};

/// The smallest count of an object that tasks share, as a number of the count. A count there
/// stays for ever, as one at [`MOST_REFERENCES`] does.
pub(super) const LEAST_SHARED: i64 = -2_147_483_648;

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
    if object == 0 {
        return;
    }
    let word = memory::atomic_header(object).load(Ordering::Relaxed);
    if asterion_abi::header_count(word) == 1 {
        if left::holds_nothing_with(object, word) {
            let block = if asterion_abi::header_kind(word) == 7 {
                object.wrapping_sub(8)
            } else {
                object
            };
            if reuse::put(memory::pointer(block)) {
                return;
            }
        } else if asterion_abi::header_kind(word) == Kind::Objects.code()
            && release_array_of_leaves(object)
        {
            return;
        } else if checks::is_off() {
            return release_unchecked_last(object, word, reuse::free);
        }
    }
    release_any(object);
}

/// The objects that became last and are leaves, while their parent is not freed yet.
pub(super) struct Children<const COUNT: usize> {
    places: MaybeUninit<[u64; COUNT]>,
    len: usize,
}

impl<const COUNT: usize> Children<COUNT> {
    pub(super) const fn new() -> Children<COUNT> {
        Children {
            places: MaybeUninit::uninit(),
            len: 0,
        }
    }

    #[inline]
    pub(super) fn push(&mut self, child: u64) {
        let slot = self
            .places
            .as_mut_ptr()
            .cast::<u64>()
            .wrapping_add(self.len);
        // SAFETY: the caller never pushes more than `COUNT` children.
        unsafe { slot.write(child) };
        self.len += 1;
    }

    #[inline]
    pub(super) fn pop(&mut self) -> Option<u64> {
        self.len = self.len.checked_sub(1)?;
        let slot = self.places.as_ptr().cast::<u64>().wrapping_add(self.len);
        // SAFETY: each place below `len` was written by `push` and is read once.
        Some(unsafe { slot.read() })
    }
}

/// Lets go of an array of objects that are static or leaves, in the order of `release_any`, and
/// gives back whether it did. Only the usual case without a check.
#[inline(never)]
fn release_array_of_leaves(object: u64) -> bool {
    let shape = arrays::shape(object);
    if shape & (arrays::SECRET | arrays::PART | arrays::TAKEN) != 0
        || shape & 0xff != Kind::Objects.code()
    {
        return false;
    }
    let used = arrays::used(object);
    if used > 16 {
        return false;
    }
    let elements = arrays::elements(object);
    let mut children = Children::<16>::new();
    for position in 0..used {
        let child = memory::read(elements.wrapping_add(position.wrapping_mul(8)), 0);
        if child == 0 {
            continue;
        }
        let child_header = memory::read_header(child);
        let child_count = asterion_abi::header_count(child_header);
        if child_count == 0 {
            continue;
        }
        if child_count != 1 || !leaf_from_header(child, child_header) {
            return false;
        }
        children.push(child);
    }
    if !reuse::put(memory::pointer(object)) {
        return false;
    }
    while let Some(child) = children.pop() {
        if !reuse::put(memory::pointer(child)) {
            release_any(child);
        }
    }
    true
}

/// `release` for all objects, also while they are checked.
#[inline(never)]
fn release_any(object: u64) {
    if object == 0 {
        return;
    }
    match checks::checking() {
        Checking::No => {
            let header = take_last(object);
            if header != 0 {
                release_unchecked_last(object, header, reuse::free);
            }
            return;
        }
        Checking::Sampled => {
            let header = take_last(object);
            if header != 0 {
                release_unchecked_last(object, header, reuse::free_sampled);
            }
            return;
        }
        Checking::Counted | Checking::Marked => {}
    }
    let mut left = Left::new();
    let mut next = Some(object);
    while let Some(object) = next {
        check(object);
        if is_last(object) {
            if let Some(shape) = header::shape(object)
                && shape.kind == Kind::Text
            {
                checks::count_text(memory::read(object, LENGTH));
            }
            let_go_of_held(object, |inner| left.push(inner));
            free(object);
        }
        next = left.pop();
    }
}

/// The header word with its count changed by `amount`.
#[inline]
pub(super) fn step_count(word: u64, amount: i32) -> u64 {
    word.wrapping_add_signed(i64::from(amount) << 32)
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
    let word = memory::atomic_header(object).load(Ordering::Relaxed);
    let count = asterion_abi::header_count(word);
    if count > 1 {
        if count != MOST_REFERENCES {
            memory::write(object, HEADER, step_count(word, -1));
        }
    } else if count != 0 {
        release(object);
    }
}

/// Changes the count of an object that tasks share by `change`, keeping it between
/// [`LEAST_SHARED`] and [`MOST_REFERENCES`], and gives back the count before and the header word
/// that the change was made from.
pub(super) fn change_shared(object: u64, change: i32) -> (i64, u64) {
    let header = memory::atomic_header(object);
    let mut word = header.load(Ordering::Relaxed);
    loop {
        let old = asterion_abi::header_count(word);
        if old == LEAST_SHARED || old == MOST_REFERENCES {
            return (old, word);
        }
        match header.compare_exchange_weak(
            word,
            step_count(word, change),
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return (old, word),
            Err(other) => word = other,
        }
    }
}

/// Lowers the count of `object`, and says whether that was its last reference.
fn is_last(object: u64) -> bool {
    take_last(object) != 0
}

/// Lowers the count of `object`, and gives back its header word if that was its last reference, or
/// zero otherwise.
#[inline]
pub(super) fn take_last(object: u64) -> u64 {
    let word = memory::atomic_header(object).load(Ordering::Relaxed);
    let half = 1_u64 << 32;
    if word >= 1_u64 << 63 {
        let (old, changed) = change_shared(object, 1);
        return if old == -1 { changed } else { 0 };
    }
    if word < half {
        return 0;
    }
    if word < 2 * half {
        return word;
    }
    if word < MOST_REFERENCES.cast_unsigned() << 32 {
        memory::write(object, HEADER, word.wrapping_sub(half));
    }
    0
}

/// Whether the object with this header word holds nothing.
#[inline]
pub(super) fn leaf_from_header(object: u64, header: u64) -> bool {
    match header & 7 {
        1 | 2 => {
            let fields = u32::try_from((header >> 19) & 0x1ff).unwrap_or(0);
            if fields <= 4 {
                let bits = u32::try_from((header >> 28) & 0xf).unwrap_or(0);
                bits & ((1_u32 << fields) - 1) == 0
            } else {
                !header::is_marked_any_with(object, header, fields)
            }
        }
        3 => true,
        4 | 5 => array_holds_nothing(object),
        _ => false,
    }
}

/// Tells the tasks that nobody has the object of one of their values any more, which takes their locks.
pub(super) fn native_freed(object: u64) {
    entries::ask_for_room(entries::TO_LET_GO);
    upward::native_freed(object);
}
