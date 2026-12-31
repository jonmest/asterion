//! Blocks of size classes, which each thread keeps when it frees them and takes again first.
//!
//! The `malloc` of musl has one lock for the whole process, and finding the size of a block it
//! made costs about as much as making one, so a web server spent a fifth of its time there. Blocks
//! of up to 32 KiB come from slabs of a region of our own instead (`slabs`): a freed block finds its
//! class from its address, and goes to a list of its thread. A thread that keeps twice a batch of
//! a class gives a batch to all threads, and one that has none takes a batch back, or cuts new
//! blocks from a slab of its own. So a thread that frees what another one made, as the threads of
//! a web server do with requests and answers, takes a lock once for each batch, not for each block.
//!
//! Larger blocks, blocks with an alignment that no class has, and all blocks when the system
//! refuses the region, come from `malloc`, and `large` keeps a few of them. A thread keeps at most
//! about 64 KiB of each class.

use std::alloc::{GlobalAlloc, Layout};
use std::cell::UnsafeCell;
use std::ptr;

use crate::reuse::large;
use crate::reuse::slabs::{self, CLASSES};
use crate::reuse::watched;
use crate::{checks, memory, samples};

/// The blocks that a thread keeps of a class, and the part of its slab that is not cut yet.
#[derive(Clone, Copy)]
struct Kept {
    /// The first free block: a list through the first word of each block, which ends with null.
    first: *mut u8,
    /// How many blocks the list has.
    count: usize,
    /// The next block to cut from the slab, and the byte after the slab.
    next: *mut u8,
    end: *mut u8,
}

/// What a thread keeps of every class.
struct Cache([Kept; CLASSES]);

impl Drop for Cache {
    /// A thread that ends gives its blocks and the rest of its slabs to the others.
    fn drop(&mut self) {
        for (class, kept) in self.0.iter_mut().enumerate() {
            slabs::give_batch(class, kept.first);
            slabs::give_rest(class, kept.next, kept.end);
            *kept = EMPTY;
        }
    }
}

/// A class of which a thread keeps nothing.
const EMPTY: Kept = Kept {
    first: ptr::null_mut(),
    count: 0,
    next: ptr::null_mut(),
    end: ptr::null_mut(),
};

thread_local! {
    /// What this thread keeps. Nothing in here allocates, so no call of the allocator runs while
    /// another one on the same thread uses it.
    static CACHE: UnsafeCell<Cache> = const { UnsafeCell::new(Cache([EMPTY; CLASSES])) };
}

/// Does something with what this thread keeps of a class. None after the thread let go of it, as
/// its last destructors run.
fn with_kept<R>(class: usize, work: impl FnOnce(&mut Kept) -> R) -> Option<R> {
    CACHE
        .try_with(|cache| {
            // SAFETY: only this thread reaches its cache, and only here, in calls that do not call
            // each other or allocate: no other reference to it exists while this one does.
            let cache = unsafe { &mut *cache.get() };
            cache.0.get_mut(class).map(work)
        })
        .ok()
        .flatten()
}

/// The block after `block` in a list. A block holds the address of the next one in its first
/// word, as bytes, so that it needs no alignment.
fn next_of(block: *mut u8) -> *mut u8 {
    // SAFETY: `block` is a free block in a list, whose first word holds the next block.
    let next = unsafe { block.cast::<[u8; 8]>().read() };
    ptr::with_exposed_provenance_mut(usize::from_ne_bytes(next))
}

/// Makes `next` the block after `block` in a list.
fn set_next(block: *mut u8, next: *mut u8) {
    let bytes = next.expose_provenance().to_ne_bytes();
    // SAFETY: `block` is a free block of at least 16 bytes, which nothing else uses.
    unsafe { block.cast::<[u8; 8]>().write(bytes) }
}

/// Memory for at least `bytes` bytes, aligned to 16. Null if there is none.
#[must_use]
pub fn allocate(bytes: usize) -> *mut u8 {
    if cfg!(miri) {
        return watched::allocate(bytes);
    }
    let Some(class) = slabs::class_for(bytes) else {
        return large::allocate(bytes);
    };
    allocate_in(class)
}

/// A block of a class: one that the thread keeps, else a new one. Null if there is none.
///
/// This and `free` are the places that find `CACHE`. On arm64 the address of a value of the thread
/// is a word like any other, so if they were part of a function that waits, it could be used again
/// on the thread that goes on after the wait. On x86-64 each use finds it anew.
#[cfg_attr(target_arch = "aarch64", inline(never))]
fn allocate_in(class: usize) -> *mut u8 {
    let taken = with_kept(class, |kept| {
        let block = kept.first;
        if block.is_null() {
            return refill(class, kept);
        }
        kept.first = next_of(block);
        kept.count -= 1;
        block
    });
    match taken {
        Some(block) if !block.is_null() => block,
        Some(_) | None => outside(class),
    }
}

/// A block of a class from `malloc`, for when the region is used up or the thread is ending, with
/// the alignment of the blocks of the class: the largest power of two that divides their size.
#[cold]
fn outside(class: usize) -> *mut u8 {
    let size = slabs::size(class);
    let align = 1_usize << size.trailing_zeros();
    // SAFETY: the alignment is a power of two, and the size is a multiple of it.
    unsafe { libc::aligned_alloc(align, size) }.cast()
}

/// A block for a thread that keeps none of the class: from a batch of the others, else cut from its
/// slab or a new one. Null when the region is used up.
#[cold]
fn refill(class: usize, kept: &mut Kept) -> *mut u8 {
    if let Some(first) = slabs::take_batch(class) {
        let rest = next_of(first);
        let mut count = 0;
        let mut block = rest;
        while !block.is_null() {
            count += 1;
            block = next_of(block);
        }
        kept.first = rest;
        kept.count = count;
        return first;
    }
    let size = slabs::size(class);
    if kept.next.addr() + size > kept.end.addr() {
        let Some((next, end)) = slabs::take_rest(class).or_else(|| slabs::new_slab(class)) else {
            return ptr::null_mut();
        };
        kept.next = next;
        kept.end = end;
    }
    let block = kept.next;
    kept.next = block.wrapping_add(size);
    block
}

/// Lets go of memory from `allocate`. Not part of its callers on arm64, as `allocate_in`.
#[cfg_attr(target_arch = "aarch64", inline(never))]
pub fn free(block: *mut u8) {
    if cfg!(miri) {
        return watched::free(block);
    }
    let Some(class) = slabs::class_of(block) else {
        return large::free(block);
    };
    let kept = with_kept(class, |kept| {
        set_next(block, kept.first);
        kept.first = block;
        kept.count += 1;
        if kept.count >= 2 * slabs::batch(class) {
            spill(class, kept);
        }
    });
    if kept.is_none() {
        set_next(block, ptr::null_mut());
        slabs::give_batch(class, block);
    }
}

/// `free` for an object while some of them are samples, whose memory comes from `malloc`.
pub(crate) fn free_sampled(object: *mut u8) {
    if slabs::class_of(object).is_none() {
        samples::freed(memory::address(object));
    }
    free(object);
}

/// Gives a batch of the blocks that a thread keeps of a class to the others.
#[cold]
fn spill(class: usize, kept: &mut Kept) {
    let count = slabs::batch(class);
    let first = kept.first;
    let mut last = first;
    for _ in 1..count {
        last = next_of(last);
    }
    kept.first = next_of(last);
    kept.count -= count;
    set_next(last, ptr::null_mut());
    slabs::give_batch(class, first);
}

/// The allocator of the Rust code of the runtime library and of the crates it uses, as Tokio and
/// hyper: the blocks of `allocate` and `free`, and `malloc` for those that no class aligns.
pub struct Allocator;

/// The alignment of every block of `allocate`.
const ALIGN: usize = 16;

// SAFETY: every block comes from `allocate` or `aligned_alloc` with at least the size and the
// alignment of its layout, and goes back to `free`, which tells the two apart by their address.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        checks::count_block(layout.size());
        if layout.align() <= ALIGN {
            return allocate(layout.size());
        }
        // Tokio aligns its tasks to 128 bytes, and makes one for each task that it runs.
        if let Some(class) = slabs::aligned_class(layout.size(), layout.align()) {
            return allocate_in(class);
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
        let class = slabs::class_of(block);
        if let Some(class) = class
            && size <= slabs::size(class)
        {
            return block;
        }
        if class.is_none() && layout.align() <= ALIGN && slabs::class_for(size).is_none() {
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
    use std::collections::BTreeSet;
    use std::{ptr, slice, thread};

    use super::{Allocator, allocate, free};
    use crate::reuse::slabs;

    // [EFF-32]
    #[test]
    fn a_freed_block_is_used_again_by_its_thread() {
        let first = allocate(100);
        free(first);
        assert_eq!(allocate(100), first);
        free(first);
        let large = allocate(slabs::LARGEST + 1);
        assert_eq!(slabs::class_of(large), None);
        free(large);
    }

    // [EFF-32]
    #[test]
    fn blocks_that_another_thread_freed_come_back_in_batches_and_never_twice() {
        // Other tests run at the same time, and take batches of the sizes that objects have.
        const SIZE: usize = 640;
        let made: Vec<usize> = (0..1000)
            .map(|_| allocate(SIZE).expose_provenance())
            .collect();
        let freeing = made.clone();
        thread::spawn(move || {
            for block in freeing {
                free(ptr::with_exposed_provenance_mut(block));
            }
        })
        .join()
        .unwrap();
        let again: BTreeSet<usize> = (0..1000)
            .map(|_| allocate(SIZE).expose_provenance())
            .collect();
        assert_eq!(again.len(), 1000);
        assert!(again.intersection(&made.iter().copied().collect()).count() > 900);
        for block in again {
            free(ptr::with_exposed_provenance_mut(block));
        }
    }

    // [EFF-32]
    #[test]
    fn the_allocator_keeps_the_bytes_of_a_block_that_grows_and_aligns_as_asked() {
        let small = Layout::from_size_align(24, 8).unwrap();
        let aligned = Layout::from_size_align(100, 64).unwrap();
        let bytes: Vec<u8> = (0..24).collect();
        for grown_to in [32, 200, 40_000] {
            // SAFETY: the layout is valid and not empty.
            let block = unsafe { Allocator.alloc(small) };
            // SAFETY: the block has room for 24 bytes, and nothing else uses it.
            unsafe { block.copy_from_nonoverlapping(bytes.as_ptr(), 24) };
            // SAFETY: the block came from the allocator with `small`, and the size is not zero.
            let grown = unsafe { Allocator.realloc(block, small, grown_to) };
            // SAFETY: the grown block has room for its size, of which the first 24 were written.
            let kept = unsafe { slice::from_raw_parts(grown, 24) };
            assert_eq!(kept, bytes.as_slice());
            let layout = Layout::from_size_align(grown_to, 8).unwrap();
            // SAFETY: the block came from the allocator, and now has `grown_to` bytes.
            unsafe { Allocator.dealloc(grown, layout) };
        }
        // SAFETY: the layout is valid and not empty.
        let block = unsafe { Allocator.alloc(aligned) };
        assert_eq!(block.addr() % 64, 0);
        // SAFETY: the block came from the allocator with `aligned`.
        unsafe { Allocator.dealloc(block, aligned) };
    }
}
