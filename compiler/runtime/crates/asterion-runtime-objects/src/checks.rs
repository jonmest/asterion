//! What `ASTERION_CHECK_OBJECTS` asks for, and how many objects there are while it is set.

use std::env;
use std::ffi::CStr;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicI64, AtomicU8, AtomicU64, Ordering};

use crate::reuse;

/// How many objects are alive: made, and not freed or made static. Only counted while objects are
/// checked: every thread that makes or frees an object would change these words.
static ALIVE: AtomicI64 = AtomicI64::new(0);

/// How many objects were made, while objects are checked.
static MADE: AtomicI64 = AtomicI64::new(0);

/// How many bytes the objects have that were made, while objects are checked.
static BYTES: AtomicU64 = AtomicU64::new(0);

/// How many blocks of memory the code of the runtime library took for itself, and how many bytes it asked for, while
/// objects are checked. Nearly every copy that it makes ends in such a block or in an object.
static BLOCKS: AtomicU64 = AtomicU64::new(0);
static BLOCK_BYTES: AtomicU64 = AtomicU64::new(0);

/// The number of blocks that the runtime library took for itself, and their bytes, while objects are checked.
#[must_use]
pub fn blocks_made() -> (u64, u64) {
    let of = |count: &AtomicU64| count.load(Ordering::Relaxed);
    (of(&BLOCKS), of(&BLOCK_BYTES))
}

/// Counts a block for the runtime library itself, while objects are checked. It does not read the variable: that takes
/// memory, and this is called for all memory. So it counts from the first object on.
pub(crate) fn count_block(bytes: usize) {
    /// The smallest code of `CHECKING` that counts, and the largest.
    const COUNTS: RangeInclusive<u8> = 2..=3;
    if COUNTS.contains(&CHECKING.load(Ordering::Relaxed)) {
        BLOCKS.fetch_add(1, Ordering::Relaxed);
        BLOCK_BYTES.fetch_add(u64::try_from(bytes).unwrap_or(u64::MAX), Ordering::Relaxed);
    }
}

/// How many texts were freed while objects are checked, by their length: those with at most as many bytes as
/// [`TEXT_LENGTHS`] says, each counted once, and then the longer ones.
static TEXTS: [AtomicU64; TEXT_LENGTHS.len() + 1] =
    [const { AtomicU64::new(0) }; TEXT_LENGTHS.len() + 1];

/// The lengths by which texts are counted: what fits into a word beside its length, what a part of a longer text would
/// take as well, and twice that.
const TEXT_LENGTHS: [u64; 3] = [7, 16, 32];

/// The number of objects that are alive, and the number that were made, while objects are checked.
pub fn alive() -> (i64, i64) {
    (ALIVE.load(Ordering::Relaxed), MADE.load(Ordering::Relaxed))
}

/// How many bytes all objects have together that were made, while objects are checked. Code that copies
/// what it has at each step shows here, however fast the machine is.
pub fn bytes_made() -> u64 {
    BYTES.load(Ordering::Relaxed)
}

/// How many texts of the program were freed, by their length: at most 7 bytes, 8 to 16, 17 to 32, and more. Only while
/// objects are checked. What the program is written with is never freed.
pub fn texts() -> [u64; 4] {
    TEXTS.each_ref().map(|count| count.load(Ordering::Relaxed))
}

/// Counts a text that is freed, while objects are checked.
pub(crate) fn count_text(length: u64) {
    let place = TEXT_LENGTHS.partition_point(|most| *most < length);
    if let Some(count) = TEXTS.get(place) {
        count.fetch_add(1, Ordering::Relaxed);
    }
}

/// What `ASTERION_CHECK_OBJECTS` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Checking {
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

pub(crate) fn checking() -> Checking {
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

/// Whether nothing is done with objects. Unlike `checking`, it never reads the environment, which
/// allocates: before somebody did, the answer is no.
#[inline]
pub(crate) fn is_off() -> bool {
    CHECKING.load(Ordering::Relaxed) == 1
}

/// Whether `ASTERION_CHECK_OBJECTS` asks for a check, for the allocator: it cannot make a `String` for that.
pub(crate) fn is_asked_for() -> bool {
    // SAFETY: the name ends with a zero byte. What is found stays as it is while it is read: nothing in a program changes
    // its environment.
    let value = unsafe { libc::getenv(c"ASTERION_CHECK_OBJECTS".as_ptr()) };
    // SAFETY: a variable that is found is a text that ends with a zero byte.
    !value.is_null() && unsafe { CStr::from_ptr(value) } != c"0"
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
/// is where its marks are. No other thread may run yet: it would keep what it has for the usual case.
pub fn sample() {
    if checking() == Checking::No {
        set_checking(Checking::Sampled);
        reuse::give_all_back();
    }
}

/// Counts objects that became alive or stopped being alive, while objects are checked.
pub(crate) fn count_alive(change: i64) {
    if matches!(checking(), Checking::No | Checking::Sampled) {
        return;
    }
    ALIVE.fetch_add(change, Ordering::Relaxed);
    if change > 0 {
        MADE.fetch_add(change, Ordering::Relaxed);
    }
}

/// Counts the bytes of a new object, while objects are checked.
pub(crate) fn count_bytes(bytes: u64) {
    BYTES.fetch_add(bytes, Ordering::Relaxed);
}

/// Takes back that an object of this many bytes was made, while objects are checked.
pub(crate) fn uncount(bytes: u64) {
    if matches!(checking(), Checking::No | Checking::Sampled) {
        return;
    }
    MADE.fetch_sub(1, Ordering::Relaxed);
    BYTES.fetch_sub(bytes, Ordering::Relaxed);
}

/// Whether objects are marked: `ASTERION_CHECK_OBJECTS=2`.
pub(crate) fn marked() -> bool {
    checking() == Checking::Marked
}
