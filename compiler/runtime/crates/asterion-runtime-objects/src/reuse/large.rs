//! Blocks that are too large for the size classes. They come from `malloc`, but a few that were freed
//! last wait here for the next request of about their size.
//!
//! The `malloc` of musl gives such a block back to the system at once when it is freed, and the system
//! fills each page of the next one with zeros when it is first written. A copy of an array of 20,000
//! elements took ten times as long as moving its bytes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{mem, ptr};

use crate::entries;
use crate::reuse::{idle, slabs};

/// How many blocks wait at most.
const PLACES: usize = 8;

/// The largest block that waits, so that all of them together have at most 32 MiB.
const LARGEST: usize = 4 * 1024 * 1024;

/// A block from `malloc` that nobody uses: its address and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Block {
    address: usize,
    size: usize,
}

/// An empty place. `libc::free` does nothing for its address.
const NONE: Block = Block {
    address: 0,
    size: 0,
};

/// The blocks that wait, the one freed last first. A block that was taken leaves an empty place.
struct Waiting([Block; PLACES]);

static WAITING: Mutex<Waiting> = Mutex::new(Waiting([NONE; PLACES]));

/// Whether a block may wait, so that an allocation can skip the lock while none does.
static WAITING_ANY: AtomicBool = AtomicBool::new(false);

impl Waiting {
    /// Whether no block waits.
    fn is_empty(&self) -> bool {
        self.0.iter().all(|block| *block == NONE)
    }

    /// Takes a block for `bytes` bytes. None of more than twice the size: most of it would be wasted.
    fn take(&mut self, bytes: usize) -> Option<Block> {
        let fits = |block: &&mut Block| block.size >= bytes && block.size / 2 <= bytes;
        let place = self.0.iter_mut().find(fits)?;
        Some(mem::replace(place, NONE))
    }

    /// Puts a block before all others, and gives back the oldest one if there is no place for it.
    fn put(&mut self, block: Block) -> Block {
        let mut next = block;
        for place in &mut self.0 {
            mem::swap(place, &mut next);
            if next == NONE {
                break;
            }
        }
        next
    }
}

fn waiting() -> MutexGuard<'static, Waiting> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The addresses of the blocks that waited at the last look.
static SEEN: Mutex<[usize; PLACES]> = Mutex::new([0; PLACES]);

/// Whether blocks wait.
pub(super) fn is_waiting() -> bool {
    waiting().0.iter().any(|block| *block != NONE)
}

/// Gives back the blocks that waited at the last look already (`idle.rs`), and how many bytes they have.
pub(super) fn give_idle() -> usize {
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut idle = [NONE; PLACES];
    let mut all = waiting();
    for ((place, before), slot) in all.0.iter_mut().zip(*seen).zip(&mut idle) {
        if before != 0 && seen.contains(&place.address) {
            *slot = mem::replace(place, NONE);
        }
    }
    *seen = all.0.map(|block| block.address);
    WAITING_ANY.store(!all.is_empty(), Ordering::Relaxed);
    drop(all);
    for block in idle {
        // SAFETY: the block came from `malloc`, and does not wait any more; or it is null.
        unsafe { libc::free(ptr::with_exposed_provenance_mut(block.address)) };
    }
    idle.iter().map(|block| block.size).sum()
}

/// Memory for `bytes` bytes, aligned to 16. Null if there is none.
pub(crate) fn allocate(bytes: usize) -> *mut u8 {
    entries::ask_for_room(entries::FOR_BLOCKS);
    if WAITING_ANY.load(Ordering::Relaxed) {
        let mut all = waiting();
        let found = all.take(bytes);
        if found.is_some() {
            WAITING_ANY.store(!all.is_empty(), Ordering::Relaxed);
        }
        drop(all);
        if let Some(block) = found {
            return ptr::with_exposed_provenance_mut(block.address);
        }
    }
    // SAFETY: `malloc` has no requirements; the caller handles a null result.
    unsafe { libc::malloc(bytes) }.cast()
}

/// Lets go of a block that came from `malloc`.
pub(crate) fn free(block: *mut u8) {
    entries::ask_for_room(entries::FOR_BLOCKS);
    // SAFETY: the block came from `malloc` and is still allocated.
    let size = unsafe { libc::malloc_usable_size(block.cast()) };
    let address = block.expose_provenance();
    let mut gone = Block { address, size };
    if size > slabs::LARGEST && size <= LARGEST {
        gone = waiting().put(gone);
        WAITING_ANY.store(true, Ordering::Relaxed);
        idle::wake();
    }
    // SAFETY: the block came from `malloc`, is still allocated, and does not wait; or it is null.
    unsafe { libc::free(ptr::with_exposed_provenance_mut(gone.address)) }
}

#[cfg(test)]
mod tests {
    use super::{Block, NONE, PLACES, Waiting};

    fn block(address: usize, size: usize) -> Block {
        Block { address, size }
    }

    // [TYP-30]
    #[test]
    fn the_block_that_was_freed_last_goes_to_the_next_request_of_about_its_size() {
        let mut waiting = Waiting([NONE; PLACES]);
        for number in 1..=3 {
            assert_eq!(waiting.put(block(number, number * 100_000)), NONE);
        }
        assert_eq!(waiting.take(300_001), None);
        assert_eq!(waiting.take(49_999), None);
        assert_eq!(waiting.take(150_000), Some(block(3, 300_000)));
        assert_eq!(waiting.take(150_000), Some(block(2, 200_000)));
        assert_eq!(waiting.take(150_000), None);
    }

    // [TYP-30]
    #[test]
    fn only_a_few_blocks_wait_and_the_oldest_one_goes() {
        let mut waiting = Waiting([NONE; PLACES]);
        for address in 1..=PLACES {
            assert_eq!(waiting.put(block(address, 100_000)), NONE);
        }
        assert_eq!(waiting.put(block(100, 100_000)), block(1, 100_000));
        // A place in the middle that got empty is used before one goes.
        waiting.0[3] = NONE;
        assert_eq!(waiting.put(block(101, 100_000)), NONE);
        assert_eq!(waiting.put(block(102, 100_000)), block(2, 100_000));
        assert_eq!(waiting.take(100_000), Some(block(102, 100_000)));
    }
}
