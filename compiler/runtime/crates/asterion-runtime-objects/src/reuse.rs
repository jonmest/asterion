//! Small blocks of memory that a thread let go of, kept for the next blocks it needs.
//!
//! The `malloc` of musl has one lock for the whole process, so threads that make and free many
//! small objects, as tasks that pass values do, wait for each other on it. Each thread keeps up to
//! `KEPT` freed blocks for each size up to 256 bytes, in steps of 16, and up to `KEPT_LARGE` for
//! each size of 512 bytes to 8 KiB, each twice the one before, and takes a new block from there
//! first. A web server makes and frees blocks of those sizes for each request: the headers and the
//! buffer that hyper reads into.
//!
//! A block of a size class has room for at least the bytes of the class, and all blocks come from
//! `malloc`, so any of them can serve any request of its class and be given back to `free`. A block
//! can be freed on another thread than the one that made it: then it is kept there.
//!
//! So a thread keeps at most 64 blocks of each small class, which is 139 KiB, and 4 of each large
//! one, which is 62 KiB, or twice that for blocks that `realloc` made larger than their class.
//!
//! `Allocator` does the same for the memory of the Rust code and of the crates that the library
//! uses, as Tokio and hyper, which made and freed many small blocks for each request of a web
//! server: on four threads, they waited for the lock of `malloc` about half of the time.

use std::alloc::{GlobalAlloc, Layout};
use std::cell::RefCell;
use std::ptr;

/// The step between small size classes, which is also the alignment of every block.
const STEP: usize = 16;

/// How many small size classes there are: blocks of up to `STEP * SMALL` bytes.
const SMALL: usize = 16;

/// The size of the first large size class, after which each is twice the one before.
const FIRST_LARGE: usize = 512;

/// How many size classes there are: the large ones have blocks of up to 8 KiB.
const CLASSES: usize = SMALL + 5;

/// How many blocks a thread keeps for each small size class.
const KEPT: usize = 64;

/// How many blocks a thread keeps for each large size class.
const KEPT_LARGE: usize = 4;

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
    if bytes <= STEP * SMALL {
        return Some(bytes.max(1).div_ceil(STEP) - 1);
    }
    large(bytes.checked_next_power_of_two()?)
}

/// The size class of a block with room for `bytes` bytes: the last one whose size is not larger.
/// A large block whose room is twice the size of its class is not kept.
fn class_of_room(bytes: usize) -> Option<usize> {
    if bytes < FIRST_LARGE {
        let class = (bytes / STEP).checked_sub(1)?;
        return (class < SMALL).then_some(class);
    }
    let power = 1_usize.checked_shl(bytes.ilog2())?;
    large(power)
}

/// The large size class whose blocks have `power` bytes, a power of two.
fn large(power: usize) -> Option<usize> {
    let steps = power.ilog2().checked_sub(FIRST_LARGE.ilog2())?;
    let class = SMALL + usize::try_from(steps).ok()?;
    (class < CLASSES).then_some(class)
}

/// The number of bytes of the blocks of a size class.
fn size(class: usize) -> usize {
    match class.checked_sub(SMALL) {
        None => (class + 1) * STEP,
        Some(steps) => FIRST_LARGE << steps,
    }
}

/// How many blocks of a size class a thread keeps.
fn most(class: usize) -> usize {
    if class < SMALL { KEPT } else { KEPT_LARGE }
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
        if *count >= most(class) {
            return false;
        }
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
#[must_use]
pub fn allocate(bytes: usize) -> *mut u8 {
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
pub fn free(block: *mut u8) {
    // SAFETY: `block` came from `malloc`, through `allocate`, and is still allocated.
    let room = unsafe { libc::malloc_usable_size(block.cast()) };
    if class_of_room(room).is_some_and(|class| keep(class, block)) {
        return;
    }
    // SAFETY: as above; nothing uses the block after this.
    unsafe { libc::free(block.cast()) }
}

/// The allocator of the Rust code of the runtime library and of the crates it uses: the blocks
/// that `allocate` and `free` keep, and `malloc` for the rest.
pub struct Allocator;

/// The alignment that `malloc` gives every block.
const MALLOC_ALIGN: usize = 16;

// SAFETY: every block comes from `malloc` or `aligned_alloc` with at least the size and alignment
// of its layout, and goes back to `free` or is kept for a request that it has room for.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= MALLOC_ALIGN {
            return allocate(layout.size());
        }
        // SAFETY: the alignment is a power of two, as `Layout` makes sure.
        unsafe {
            libc::aligned_alloc(
                layout.align(),
                layout.size().next_multiple_of(layout.align()),
            )
        }
        .cast()
    }

    unsafe fn dealloc(&self, block: *mut u8, _: Layout) {
        free(block);
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if layout.align() <= MALLOC_ALIGN && class_for(layout.size().max(size)).is_none() {
            // SAFETY: `block` came from `malloc`, and is still allocated.
            return unsafe { libc::realloc(block.cast(), size) }.cast();
        }
        // SAFETY: the new layout has the alignment of the old one, which is valid.
        let wanted = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        // SAFETY: `wanted` is a valid layout whose size is not zero, as the caller makes sure.
        let new = unsafe { self.alloc(wanted) };
        if !new.is_null() {
            // SAFETY: both blocks have room for the smaller size, and they do not overlap.
            unsafe { ptr::copy_nonoverlapping(block, new, layout.size().min(size)) };
            free(block);
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use std::alloc::{GlobalAlloc, Layout};
    use std::slice;

    use super::{Allocator, class_for, class_of_room, size};

    // [EFF-32]
    #[test]
    fn a_kept_block_has_room_for_every_request_of_its_class() {
        for bytes in 1..=8192 {
            let class = class_for(bytes).unwrap();
            assert!(size(class) >= bytes);
            assert_eq!(class_of_room(size(class)), Some(class));
        }
        assert_eq!(class_for(8193), None);
        assert_eq!(class_of_room(15), None);
        assert_eq!(class_of_room(31), Some(0));
    }

    // [EFF-32]
    #[test]
    fn a_large_block_is_kept_only_while_its_room_is_less_than_twice_its_class() {
        assert_eq!(class_for(257).map(size), Some(512));
        assert_eq!(class_for(4097).map(size), Some(8192));
        assert_eq!(class_of_room(300), None);
        assert_eq!(class_of_room(1023).map(size), Some(512));
        assert_eq!(class_of_room(16383).map(size), Some(8192));
        assert_eq!(class_of_room(16384), None);
    }

    // [EFF-32]
    #[test]
    fn the_allocator_keeps_the_bytes_of_a_block_that_grows_and_aligns_as_asked() {
        let small = Layout::from_size_align(24, 8).unwrap();
        let aligned = Layout::from_size_align(100, 64).unwrap();
        let bytes: Vec<u8> = (0..24).collect();
        // SAFETY: the layout is valid and not empty.
        let block = unsafe { Allocator.alloc(small) };
        // SAFETY: the block has room for 24 bytes, and nothing else uses it.
        unsafe { block.copy_from_nonoverlapping(bytes.as_ptr(), 24) };
        // SAFETY: the block came from the allocator with `small`, and 200 is not zero.
        let grown = unsafe { Allocator.realloc(block, small, 200) };
        // SAFETY: the grown block has room for 200 bytes, of which the first 24 were written.
        let kept = unsafe { slice::from_raw_parts(grown, 24) };
        assert_eq!(kept, bytes.as_slice());
        // SAFETY: the block came from the allocator, and now has 200 bytes.
        unsafe { Allocator.dealloc(grown, Layout::from_size_align(200, 8).unwrap()) };
        // SAFETY: the layout is valid and not empty.
        let block = unsafe { Allocator.alloc(aligned) };
        assert_eq!(block.addr() % 64, 0);
        // SAFETY: the block came from the allocator with `aligned`.
        unsafe { Allocator.dealloc(block, aligned) };
    }
}
