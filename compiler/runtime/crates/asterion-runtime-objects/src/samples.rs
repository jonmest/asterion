//! Which objects live, and where the program made them (PRG-57), known for a few of them that
//! stand for all: about one for each `EVERY` bytes that the program takes for objects.
//!
//! Only a program that can ask for this pays for it. `objects` counts the bytes of each new object
//! down, and hands the one at which the count ends to `take`. Its memory comes from `malloc` and
//! not from a slab, so freeing any other object costs nothing more: `freed` is only called for
//! memory outside of the slabs. Large objects are there as well, and are looked up in vain.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_abi::{HEADER, Shape};

use crate::{memory, objects, upward};

/// How many bytes of objects a sample stands for on average.
pub const EVERY: u32 = 512 * 1024;

/// The most calls that a sample has.
const MOST_CALLS: usize = 128;

/// A sampled object that lives.
#[derive(Debug, Clone)]
pub struct Sample {
    /// Its size.
    pub bytes: u64,
    /// The word with its shape, or 0 if the code that makes it has not written it yet.
    pub shape: u64,
    /// The addresses that the calls that made it come back to, the innermost first.
    pub calls: Vec<u64>,
    /// Where its header is, for a wide object that begins after the word before it.
    pub(crate) object: u64,
}

/// The sampled objects that live, by their addresses. While it is locked, none of them is freed.
static LIVING: Mutex<BTreeMap<u64, Sample>> = Mutex::new(BTreeMap::new());

thread_local! {
    /// How many bytes this thread takes until the next sample.
    static LEFT: Cell<i64> = const { Cell::new(0) };
    /// The state of the random numbers of this thread, or 0 before the first.
    static RANDOM: Cell<u64> = const { Cell::new(0) };
}

fn living() -> MutexGuard<'static, BTreeMap<u64, Sample>> {
    LIVING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts a new object of `bytes` bytes, and gives back whether it is a sample. Never inlined: the
/// code of a task can go on on another thread after it waited.
#[inline(never)]
pub(crate) fn is_next(bytes: usize) -> bool {
    let left = LEFT.get() - i64::try_from(bytes).unwrap_or(i64::MAX);
    LEFT.set(left);
    if left > 0 {
        return false;
    }
    let is_first = RANDOM.get() == 0;
    LEFT.set(distance(random()));
    // The count of a thread starts at 0, which says nothing about its first object.
    !is_first
}

/// The next random number of this thread, from the simple generator xorshift.
fn random() -> u64 {
    let mut state = RANDOM.get();
    if state == 0 {
        // Another start for each thread: the address of its state.
        let address = RANDOM.with(|state| (&raw const *state).addr());
        state = u64::try_from(address).unwrap_or(1).max(1);
        state = state.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    RANDOM.set(state);
    state
}

/// How many bytes to the next sample, for a random number: such that each byte is as likely as any
/// other to be the one that makes its object a sample, whatever pattern the program has.
fn distance(random: u64) -> i64 {
    // The highest 32 bits as a number above 0 and up to 1.
    let high = u32::try_from(random >> 32).unwrap_or_default();
    let part = (f64::from(high) + 1.0) / (f64::from(u32::MAX) + 1.0);
    // At most 23 times `EVERY`.
    i64::from(whole(-part.ln() * f64::from(EVERY)))
}

/// The whole number nearest to one that is not negative and below 1000 million.
fn whole(number: f64) -> u32 {
    // `Duration` is the way of the standard library from an `f64` to a whole number that says what
    // happens to numbers that do not fit.
    let nanos = Duration::try_from_secs_f64(number / 1e9);
    nanos.unwrap_or_default().subsec_nanos()
}

/// Memory for a sampled object, or 0 if there is none.
#[cold]
pub(crate) fn take(bytes: usize, prefix: u64) -> u64 {
    // SAFETY: `malloc` has no requirements; the caller handles a result of 0.
    let base = memory::address(unsafe { libc::malloc(bytes) });
    if base == 0 {
        return 0;
    }
    let object = base.wrapping_add(prefix);
    memory::write(object, HEADER, 0);
    let mut calls = [0; MOST_CALLS];
    let count = upward::calls(&mut calls);
    let sample = Sample {
        bytes: u64::try_from(bytes).unwrap_or_default(),
        shape: 0,
        calls: calls.get(..count).unwrap_or_default().to_vec(),
        object,
    };
    living().insert(base, sample);
    object
}

/// Notes that an object whose memory is outside of the slabs is freed, before it is.
pub(crate) fn freed(object: u64) {
    let sample = living().remove(&object);
    drop(sample);
}

/// The sampled objects that live now.
#[must_use]
pub fn all() -> Vec<Sample> {
    let living = living();
    let samples = living.values().map(|sample| Sample {
        shape: objects::shape_of(sample.object).map_or(0, Shape::legacy_word),
        ..sample.clone()
    });
    samples.collect()
}

#[cfg(test)]
mod tests {
    use super::{EVERY, distance, random, whole};

    // [PRG-57]
    #[test]
    fn samples_are_as_far_apart_as_they_should_be_on_average() {
        let count = 20_000;
        let sum: i64 = (0..count).map(|_| distance(random())).sum();
        let average = sum / count;
        let wanted = i64::from(EVERY);
        assert!((average - wanted).abs() < wanted / 20, "{average}");
        assert_eq!((whole(0.2), whole(700.9)), (0, 701));
        assert_eq!(distance(u64::MAX), 0);
        assert!(distance(0) < 24 * wanted);
    }
}
