//! Small blocks of memory that a thread let go of, kept for the next blocks it needs.
//!
//! The `malloc` of musl has one lock for the whole process, so threads that make and free many
//! small objects, as tasks that pass values do, wait for each other on it. Each thread keeps up to
//! `KEPT` freed blocks of objects for each size up to 256 bytes, in steps of 16, and takes a new
//! block from there first.
//!
//! A block of a size class has room for at least the bytes of the class, and all blocks come from
//! `malloc`, so any of them can serve any request of its class and be given back to `free`. A block
//! can be freed on another thread than the one that made it: then it is kept there.

use std::cell::RefCell;
use std::ptr;

/// The step between size classes, which is also the alignment of every block.
const STEP: usize = 16;

/// How many size classes there are: blocks of up to `STEP * CLASSES` bytes are kept.
const CLASSES: usize = 16;

/// How many blocks a thread keeps for each size class.
const KEPT: usize = 64;

/// The blocks that a thread keeps.
struct Kept {
    counts: [usize; CLASSES],
    blocks: [[*mut u8; KEPT]; CLASSES],
}

thread_local! {
    static BLOCKS: RefCell<Kept> = const {
        RefCell::new(Kept {
            counts: [0; CLASSES],
            blocks: [[ptr::null_mut(); KEPT]; CLASSES],
        })
    };
}

/// The size class that serves a request of `bytes` bytes, if blocks of its size are kept: the one
/// whose size is the first that is not smaller.
fn class_for(bytes: usize) -> Option<usize> {
    let class = bytes.max(1).div_ceil(STEP) - 1;
    (class < CLASSES).then_some(class)
}

/// The size class of a block with room for `bytes` bytes: the last one whose size is not larger.
fn class_of_room(bytes: usize) -> Option<usize> {
    let class = (bytes / STEP).checked_sub(1)?;
    (class < CLASSES).then_some(class)
}

/// The number of bytes of the blocks of a size class.
fn size(class: usize) -> usize {
    (class + 1) * STEP
}

/// A kept block of the class, if the thread has one.
#[inline(never)]
fn take(class: usize) -> Option<*mut u8> {
    BLOCKS.with_borrow_mut(|kept| {
        let count = kept.counts.get_mut(class)?;
        *count = count.checked_sub(1)?;
        kept.blocks.get(class)?.get(*count).copied()
    })
}

/// Keeps a block of the class, if the thread has room for it. Gives back whether it did.
#[inline(never)]
fn keep(class: usize, block: *mut u8) -> bool {
    BLOCKS.with_borrow_mut(|kept| {
        let Some(count) = kept.counts.get_mut(class) else {
            return false;
        };
        let Some(place) = kept
            .blocks
            .get_mut(class)
            .and_then(|blocks| blocks.get_mut(*count))
        else {
            return false;
        };
        *place = block;
        *count += 1;
        true
    })
}

/// Memory for an object of at least `bytes` bytes, from `malloc` or kept. Null if there is none.
pub(crate) fn allocate(bytes: usize) -> *mut u8 {
    if let Some(class) = class_for(bytes) {
        if let Some(block) = take(class) {
            return block;
        }
        // SAFETY: `malloc` has no requirements; the caller handles a null result.
        return unsafe { libc::malloc(size(class)) }.cast();
    }
    // SAFETY: as above.
    unsafe { libc::malloc(bytes) }.cast()
}

/// Lets go of the memory of an object from `allocate`: keeps it, or gives it back to `free`.
pub(crate) fn free(block: *mut u8) {
    // SAFETY: `block` came from `malloc`, through `allocate`, and is still allocated.
    let room = unsafe { libc::malloc_usable_size(block.cast()) };
    if class_of_room(room).is_some_and(|class| keep(class, block)) {
        return;
    }
    // SAFETY: as above; nothing uses the block after this.
    unsafe { libc::free(block.cast()) }
}

#[cfg(test)]
mod tests {
    use super::{class_for, class_of_room, size};

    // [EFF-32]
    #[test]
    fn a_kept_block_has_room_for_every_request_of_its_class() {
        for bytes in 1..=256 {
            let class = class_for(bytes).unwrap();
            assert!(size(class) >= bytes);
            assert_eq!(class_of_room(size(class)), Some(class));
        }
        assert_eq!(class_for(257), None);
        assert_eq!(class_of_room(15), None);
        assert_eq!(class_of_room(31), Some(0));
    }
}
