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
//!
//! # The usual case
//! `take` and `put` are the usual case of making and freeing an object, and are only a few
//! instructions (decision 0128). They ask nothing but the list of the thread: `take` whether it has a
//! block, and `put` whether it has room. Whatever is not usual leaves both at zero, and then the
//! caller goes the long way: a new thread, one that ends, and a program whose objects are checked or
//! sampled, which keeps its blocks in other lists (`ASIDE`).

use std::alloc::{GlobalAlloc, Layout};
use std::cell::UnsafeCell;
use std::{mem, ptr};

use crate::checks;
use crate::reuse::large;
use crate::reuse::slabs::{self, CLASSES, SMALL_LIMIT};
use crate::reuse::watched;
use crate::{entries, memory, samples};

/// The blocks that a thread keeps of a class, and the part of its slab that is not cut yet.
#[derive(Clone, Copy)]
struct Kept {
    /// The first free block: a list through the first word of each block, which ends with null.
    first: *mut u8,
    /// How many more blocks the list may get.
    room: usize,
    /// The next block to cut from the slab, and the byte after the slab.
    next: *mut u8,
    end: *mut u8,
}

/// What a thread keeps of every class.
type Lists = [Kept; CLASSES];

/// The size of a `Kept` in bytes, which is the step from one class to the next in a `Lists`.
const KEPT_BYTES: usize = 32;

// A `Kept` is four words: the first block, its room, and the two ends of the rest of the slab.
const _: [(); KEPT_BYTES] = [(); size_of::<Kept>()];

/// The offset in a `Lists` of the small class that serves each count of bytes up to `SMALL_LIMIT`.
/// A count of zero has the offset of the first class, which serves it as well as `allocate` does.
static SMALL_OFFSETS: [u16; SMALL_LIMIT + 1] = {
    let mut offsets = [0u16; SMALL_LIMIT + 1];
    let mut rest: &mut [u16] = &mut offsets;
    let mut bytes = 0u16;
    while let [slot, after @ ..] = rest {
        let class = if bytes <= 16 { 0 } else { (bytes - 9) / 8 };
        *slot = class * 32;
        rest = after;
        bytes += 1;
    }
    offsets
};

/// A class of which a thread keeps nothing, without room before the first block comes.
const EMPTY: Kept = Kept {
    first: ptr::null_mut(),
    room: 0,
    next: ptr::null_mut(),
    end: ptr::null_mut(),
};

thread_local! {
    /// What this thread keeps while nobody checks objects or takes samples of them. It has no destructor,
    /// so finding it asks nothing. Nothing that uses it allocates, so no call of the allocator runs while
    /// another one on the same thread does.
    static QUICK: UnsafeCell<Lists> = const { UnsafeCell::new([EMPTY; CLASSES]) };
    /// What it keeps otherwise, and before that is known.
    static ASIDE: UnsafeCell<Lists> = const { UnsafeCell::new([EMPTY; CLASSES]) };
    /// Gives both back when the thread ends. Whoever puts something into them looks at it first.
    static LEAVING: Leaving = const { Leaving };
}

struct Leaving;

impl Drop for Leaving {
    /// A thread that ends gives its blocks and the rest of its slabs to the others.
    fn drop(&mut self) {
        give_all_back();
    }
}

/// Does something with what this thread keeps of a class in the lists that count now. None after the
/// thread let go of them, as its last destructors run.
fn with_kept<R>(class: usize, work: impl FnOnce(&mut Kept) -> R) -> Option<R> {
    LEAVING
        .try_with(|_| {
            let lists = if checks::is_off() {
                QUICK.with(UnsafeCell::get)
            } else {
                ASIDE.with(UnsafeCell::get)
            };
            // SAFETY: only this thread reaches its lists, and only in calls that do not call each other or
            // allocate: no other reference to them exists while this one does.
            let lists = unsafe { &mut *lists };
            // SAFETY: `class` is below `CLASSES`, the number of places of `lists`.
            let place = unsafe { lists.as_mut_ptr().add(class) };
            // SAFETY: `place` points to one `Kept` of `lists`, which only this thread reaches.
            work(unsafe { &mut *place })
        })
        .ok()
}

/// Gives all that this thread keeps to the others.
pub(crate) fn give_all_back() {
    for lists in [QUICK.with(UnsafeCell::get), ASIDE.with(UnsafeCell::get)] {
        // SAFETY: as in `with_kept`.
        let lists = unsafe { &mut *lists };
        for (class, kept) in lists.iter_mut().enumerate() {
            slabs::give_batch(class, kept.first);
            slabs::give_rest(class, kept.next, kept.end);
            *kept = EMPTY;
        }
    }
}

/// Takes the list of a class from this thread.
pub(super) fn hand_out(class: usize) -> *mut u8 {
    let first = with_kept(class, |kept| {
        kept.room = most(class);
        mem::replace(&mut kept.first, ptr::null_mut())
    });
    first.unwrap_or(ptr::null_mut())
}

/// Puts blocks that this thread had into its list again, or gives them to all if it has others by now.
pub(super) fn take_in(class: usize, first: *mut u8) {
    let is_kept = with_kept(class, |kept| {
        let is_empty = kept.first.is_null();
        if is_empty {
            kept.room = most(class);
            let mut block = first;
            while !block.is_null() {
                kept.room = kept.room.saturating_sub(1);
                block = next_of(block);
            }
            kept.first = first;
        }
        is_empty
    });
    if is_kept != Some(true) {
        slabs::give_batch(class, first);
    }
}

/// The block after `block` in a list. A block holds the address of the next one in its first
/// word, as bytes, so that it needs no alignment.
pub(super) fn next_of(block: *mut u8) -> *mut u8 {
    // SAFETY: `block` is a free block in a list, whose first word holds the next block.
    let next = unsafe { block.cast::<[u8; 8]>().read() };
    ptr::with_exposed_provenance_mut(usize::from_ne_bytes(next))
}

/// Makes `next` the block after `block` in a list.
pub(super) fn set_next(block: *mut u8, next: *mut u8) {
    let bytes = next.expose_provenance().to_ne_bytes();
    // SAFETY: `block` is a free block of at least 16 bytes, which nothing else uses.
    unsafe { block.cast::<[u8; 8]>().write(bytes) }
}

/// The block of a class that this thread freed last, or null if it keeps none, or if this is not the
/// usual case.
///
/// This and `put_in` find the lists of the thread. On arm64 the address of a value of the thread is a
/// word like any other, so if they were part of a function that waits, it could be used again on the
/// thread that goes on after the wait. On x86-64 each use finds it anew.
#[cfg_attr(target_arch = "aarch64", inline(never))]
#[cfg_attr(not(target_arch = "aarch64"), inline)]
fn take_from(class: usize) -> *mut u8 {
    QUICK.with(|lists| {
        // SAFETY: as in `with_kept`.
        let lists = unsafe { &mut *lists.get() };
        // SAFETY: `class` is below `CLASSES`, the number of places of `lists`.
        let place = unsafe { lists.as_mut_ptr().add(class) };
        // SAFETY: `place` points to one `Kept` of `lists`, which only this thread reaches.
        let kept = unsafe { &mut *place };
        let block = kept.first;
        if !block.is_null() {
            kept.first = next_of(block);
            kept.room += 1;
        }
        block
    })
}

/// The block of the class at `offset` in a `Lists` that this thread freed last, or null if it keeps
/// none, or if this is not the usual case. `offset` is one of `SMALL_OFFSETS`.
#[cfg_attr(target_arch = "aarch64", inline(never))]
#[cfg_attr(not(target_arch = "aarch64"), inline)]
fn take_from_offset(offset: usize) -> *mut u8 {
    QUICK.with(|lists| {
        // SAFETY: as in `with_kept`.
        let lists = unsafe { &mut *lists.get() };
        // SAFETY: `offset` is one of `SMALL_OFFSETS`, so it is a place inside of `lists`.
        let place = unsafe { lists.as_mut_ptr().cast::<u8>().add(offset).cast::<Kept>() };
        // SAFETY: `place` points to one `Kept` of `lists`, which only this thread reaches.
        let kept = unsafe { &mut *place };
        let block = kept.first;
        if !block.is_null() {
            kept.first = next_of(block);
            kept.room += 1;
        }
        block
    })
}

/// Puts a block of a class on the list of this thread. False if that has no room, or if this is not the
/// usual case.
#[cfg_attr(target_arch = "aarch64", inline(never))]
#[cfg_attr(not(target_arch = "aarch64"), inline)]
fn put_in(class: usize, block: *mut u8) -> bool {
    QUICK.with(|lists| {
        // SAFETY: as in `with_kept`.
        let lists = unsafe { &mut *lists.get() };
        // SAFETY: `class` is below `CLASSES`, the number of places of `lists`.
        let place = unsafe { lists.as_mut_ptr().add(class) };
        // SAFETY: `place` points to one `Kept` of `lists`, which only this thread reaches.
        let kept = unsafe { &mut *place };
        if kept.room == 0 {
            return false;
        }
        kept.room -= 1;
        set_next(block, kept.first);
        kept.first = block;
        true
    })
}

/// The offset in a `Lists` of the small class that serves `bytes`, or `None` if a small class does not.
#[inline]
fn small_offset(bytes: usize) -> Option<usize> {
    SMALL_OFFSETS.get(bytes).copied().map(usize::from)
}

/// Memory for a small object of `bytes` bytes that this thread has at hand, or null: then `allocate`
/// may still have some.
#[inline]
pub(crate) fn take(bytes: usize) -> *mut u8 {
    match small_offset(bytes) {
        Some(offset) => take_from_offset(offset),
        None => ptr::null_mut(),
    }
}

/// Lets go of memory if this thread has room for it. If not, `free` does it.
#[inline]
pub(crate) fn put(block: *mut u8) -> bool {
    if cfg!(miri) {
        return false;
    }
    let Some(class) = slabs::class_of(block) else {
        return false;
    };
    put_in(class, block)
}

/// Memory for at least `bytes` bytes, aligned to 8. Null if there is none.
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
fn allocate_in(class: usize) -> *mut u8 {
    let block = take_from(class);
    if block.is_null() { more(class) } else { block }
}

/// A block of a class if `take_from` has none.
#[inline(never)]
fn more(class: usize) -> *mut u8 {
    entries::ask_for_room(entries::FOR_BLOCKS);
    let taken = with_kept(class, |kept| {
        let block = kept.first;
        if block.is_null() {
            return refill(class, kept);
        }
        kept.first = next_of(block);
        kept.room += 1;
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

/// Keeps all blocks of a list but the first one, which it gives back.
fn keep_rest(kept: &mut Kept, first: *mut u8) -> *mut u8 {
    kept.first = next_of(first);
    let mut block = kept.first;
    while !block.is_null() {
        kept.room = kept.room.saturating_sub(1);
        block = next_of(block);
    }
    first
}

/// How many blocks of a class a thread keeps at most.
fn most(class: usize) -> usize {
    2 * slabs::batch(class)
}

/// A block for a thread that keeps none of the class: from a batch of the others, else cut from its
/// slab or a new one. Null when the region is used up.
#[cold]
fn refill(class: usize, kept: &mut Kept) -> *mut u8 {
    if let Some(first) = slabs::take_batch(class) {
        // The list has about a batch. Nobody counts it, because none of its blocks is in the cache. A thread that ended
        // may have given fewer or up to twice as many, and then this one keeps so many fewer or more for a while.
        kept.room = most(class) - slabs::batch(class) + 1;
        kept.first = next_of(first);
        return first;
    }
    // The list is empty, so there is room for all.
    kept.room = most(class);
    let size = slabs::size(class);
    if kept.next.addr() + size > kept.end.addr() {
        if let Some(first) = slabs::take_back(class) {
            return keep_rest(kept, first);
        }
        let Some((next, end)) = slabs::take_rest(class).or_else(|| slabs::new_slab(class)) else {
            return ptr::null_mut();
        };
        kept.next = next;
        kept.end = end;
    }
    // Some at once, so that a program whose memory grows does not come here for each object. They are few
    // enough that a thread takes hardly more pages than it needs.
    let fitting = (kept.end.addr() - kept.next.addr()) / size;
    let count = fitting.min(slabs::batch(class) / 4).max(1);
    let first = kept.next;
    let block_at = |number: usize| first.wrapping_add(number * size);
    for number in (1..count).rev() {
        let block = block_at(number);
        set_next(block, kept.first);
        kept.first = block;
        kept.room = kept.room.saturating_sub(1);
    }
    kept.next = block_at(count);
    first
}

/// Lets go of memory from `allocate`.
pub fn free(block: *mut u8) {
    if cfg!(miri) {
        return watched::free(block);
    }
    let Some(class) = slabs::class_of(block) else {
        return large::free(block);
    };
    if !put_in(class, block) {
        make_room(class, block);
    }
}

/// Lets go of a block of a class if `put_in` has no room for it.
#[inline(never)]
fn make_room(class: usize, block: *mut u8) {
    entries::ask_for_room(entries::FOR_BLOCKS);
    let kept = with_kept(class, |kept| {
        if kept.room == 0 {
            if kept.first.is_null() {
                kept.room = most(class);
            } else {
                spill(class, kept);
            }
        }
        set_next(block, kept.first);
        kept.first = block;
        kept.room -= 1;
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
    kept.room += count;
    set_next(last, ptr::null_mut());
    slabs::give_batch(class, first);
}

/// The allocator of the Rust code of the runtime library and of the crates it uses, as Tokio and
/// hyper: the blocks of `allocate` and `free`, and `malloc` for those that no class aligns.
pub struct Allocator;

/// The alignment of every block of `allocate`.
const ALIGN: usize = 8;

/// The least alignment that the global allocator gives. The unwinding of the system uses aligned
/// stores on its exception, and the allocator of the system gives that alignment to every block.
const LEAST_ALIGN: usize = 16;

// SAFETY: every block comes from `allocate_in` or `aligned_alloc` with at least the size and the
// alignment of its layout, and goes back to `free`, which tells the two apart by their address.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size();
        checks::count_block(size);
        let align = layout.align().max(LEAST_ALIGN);
        if align == LEAST_ALIGN && size <= SMALL_LIMIT {
            let class = (size.saturating_sub(1) >> 4) << 1;
            return allocate_in(class);
        }
        if let Some(class) = slabs::aligned_class(size, align) {
            return allocate_in(class);
        }
        if align == LEAST_ALIGN {
            return large::allocate(size);
        }
        // SAFETY: the alignment is a power of two, as `Layout` makes sure.
        unsafe { libc::aligned_alloc(align, size.next_multiple_of(align)) }.cast()
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if layout.align() > LEAST_ALIGN && slabs::class_of(block).is_none() {
            // SAFETY: the block came from `aligned_alloc` with this alignment.
            unsafe { libc::free(block.cast()) };
            return;
        }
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
            if layout.align() > LEAST_ALIGN && class.is_none() {
                // SAFETY: the block came from `aligned_alloc` with this alignment.
                unsafe { libc::free(block.cast()) };
            } else {
                free(block);
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use std::alloc::{GlobalAlloc, Layout};
    use std::collections::BTreeSet;
    use std::sync::mpsc;
    use std::{ptr, slice, thread};

    use super::{
        Allocator, KEPT_BYTES, LEAST_ALIGN, QUICK, allocate, allocate_in, free, make_room, most,
        put, put_in, small_offset, take,
    };
    use crate::checks::{self, Checking};
    use crate::memory;
    use crate::reuse::slabs::{self, CLASSES, SMALL_LIMIT};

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

    /// A block of a class from the lists themselves, also in Miri, where `allocate` takes no block of a slab.
    fn block_of(class: usize) -> *mut u8 {
        allocate_in(class)
    }

    /// Lets go of a block of `block_of`.
    fn let_go(block: *mut u8) {
        let class = slabs::class_of(block).unwrap();
        if !put_in(class, block) {
            make_room(class, block);
        }
    }

    /// The places of the first, second, and last word of a block of a class.
    fn places(class: usize) -> [i32; 3] {
        [0, 8, i32::try_from(slabs::size(class)).unwrap() - 8]
    }

    /// The addresses of `count` new blocks with this number in them.
    fn marked(class: usize, count: usize, number: usize) -> Vec<u64> {
        let blocks = (0..count).map(|_| {
            let block = memory::address(block_of(class));
            for place in places(class) {
                memory::write(block, place, u64::try_from(number).unwrap());
            }
            block
        });
        blocks.collect()
    }

    /// Lets go of blocks, in which nobody else may have written since they got this number.
    fn let_go_of(blocks: &[u64], class: usize, number: usize) {
        for block in blocks {
            for place in places(class) {
                assert_eq!(memory::read(*block, place), u64::try_from(number).unwrap());
            }
            let_go(memory::pointer(*block));
        }
    }

    /// Threads in a ring: each makes blocks, and gives them to the next one, which frees them. So batches go through
    /// the lists of all threads the whole time. If two threads had one block, Miri would see that both write into it.
    // [EFF-32]
    #[test]
    fn blocks_that_threads_pass_on_are_never_with_two_of_them() {
        const THREADS: usize = 3;
        const ROUNDS: usize = if cfg!(miri) { 3 } else { 3000 };
        // A batch of this class has few blocks.
        let class = slabs::class_for(4096).unwrap();
        let at_once = most(class) + 3;
        let _ = checks::checking();
        let (senders, receivers): (Vec<_>, Vec<_>) =
            (0..THREADS).map(|_| mpsc::channel::<Vec<u64>>()).unzip();
        thread::scope(|scope| {
            for (own, receiver) in receivers.into_iter().enumerate() {
                let next = senders[(own + 1) % THREADS].clone();
                let before = (own + THREADS - 1) % THREADS;
                let work = move |round| {
                    let blocks = marked(class, at_once, own * ROUNDS + round);
                    next.send(blocks).unwrap();
                    let_go_of(&receiver.recv().unwrap(), class, before * ROUNDS + round);
                };
                scope.spawn(move || (0..ROUNDS).map(work).count());
            }
        });
        let again: BTreeSet<u64> = marked(class, at_once, 0).into_iter().collect();
        assert_eq!(again.len(), at_once);
    }

    /// At the end of most slabs, some bytes are left that are too few for a block. A thread that ends gave them to the
    /// next one as the rest of its slab, which cut a block from them that went on into the slab of somebody else.
    // [EFF-32]
    #[test]
    #[cfg_attr(
        miri,
        ignore = "it needs many blocks, and slabs for the largest classes"
    )]
    fn no_block_goes_past_the_end_of_its_slab() {
        const SLAB: usize = 256 * 1024;
        let _ = checks::checking();
        for class in 0..CLASSES {
            let size = slabs::size(class);
            let end_of = move || (block_of(class).addr() % SLAB) + size;
            let uses_up_a_slab = move || while end_of() + size <= SLAB {};
            thread::spawn(uses_up_a_slab).join().unwrap();
            let end = thread::spawn(end_of).join().unwrap();
            assert!(end <= SLAB, "a block of {size} bytes ends at {end}");
        }
    }

    // [EFF-32]
    #[test]
    fn a_thread_that_ends_gives_its_blocks_to_the_next_one() {
        // Of a size that no other test has.
        let class = slabs::class_for(3584).unwrap();
        let _ = checks::checking();
        let used = move || {
            let blocks = marked(class, 5, 1);
            let_go_of(&blocks, class, 1);
            blocks.into_iter().collect::<BTreeSet<u64>>()
        };
        let first = thread::spawn(used).join().unwrap();
        let second = thread::spawn(used).join().unwrap();
        assert_eq!(first, second);
    }

    // [EFF-32]
    #[test]
    fn a_thread_keeps_a_few_blocks_at_hand_and_gives_the_rest_to_the_others() {
        // Of a size that no other test has.
        const SIZE: usize = 224;
        let class = slabs::small_class_for(SIZE).unwrap();
        // SAFETY: only this thread has these lists, and nothing changes them meanwhile.
        let room = move || QUICK.with(|lists| unsafe { (*lists.get())[class].room });
        if checks::checking() != Checking::No {
            // Then the blocks are in the other lists.
            return;
        }
        thread::spawn(move || {
            // A new thread has nothing, and no room before it goes the long way once.
            assert_eq!((take(SIZE), room()), (ptr::null_mut(), 0));
            let blocks: Vec<*mut u8> = (0..1000).map(|_| allocate(SIZE)).collect();
            assert!(room() <= most(class));
            for block in blocks {
                if !put(block) {
                    free(block);
                }
                assert!(room() < most(class));
            }
            let mut kept = 0;
            while !take(SIZE).is_null() {
                kept += 1;
            }
            assert!((most(class) / 2..=most(class)).contains(&kept), "{kept}");
            assert_eq!(room(), most(class));
        })
        .join()
        .unwrap();
    }

    // [EFF-32]
    #[test]
    fn a_small_offset_matches_the_class_of_its_size() {
        assert_eq!(small_offset(0), Some(0));
        for bytes in 1..=SMALL_LIMIT {
            let expected = slabs::small_class_for(bytes).map(|class| class * KEPT_BYTES);
            assert_eq!(small_offset(bytes), expected, "{bytes}");
        }
        assert_eq!(small_offset(SMALL_LIMIT + 1), None);
    }

    // [EFF-32]
    #[test]
    fn a_small_aligned_allocation_keeps_the_class_and_alignment_of_the_shared_path() {
        for size in 0..=SMALL_LIMIT {
            for align in [8, LEAST_ALIGN] {
                let layout = Layout::from_size_align(size, align).unwrap();
                // SAFETY: the layout is valid, and zero size is allowed by this allocator.
                let block = unsafe { Allocator.alloc(layout) };
                assert_eq!(block.addr() % LEAST_ALIGN, 0, "{size} {align}");
                assert_eq!(
                    slabs::class_of(block),
                    slabs::aligned_class(size, LEAST_ALIGN),
                    "{size} {align}"
                );
                // SAFETY: the block came from `alloc` with this layout.
                unsafe { Allocator.dealloc(block, layout) };
            }
        }
    }

    // [EFF-32]
    #[test]
    fn a_large_allocation_reuses_the_block_that_the_global_allocator_freed() {
        let layout = Layout::from_size_align(3_000_000, 8).unwrap();
        // SAFETY: the layout is valid and not empty.
        let first = unsafe { Allocator.alloc(layout) };
        assert!(!first.is_null());
        assert_eq!(first.addr() % LEAST_ALIGN, 0);
        // SAFETY: the block came from `alloc` with this layout.
        unsafe { Allocator.dealloc(first, layout) };
        // SAFETY: the layout is valid and not empty.
        let again = unsafe { Allocator.alloc(layout) };
        assert_eq!(again, first);
        // SAFETY: the block came from `alloc` with this layout.
        unsafe { Allocator.dealloc(again, layout) };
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
        let large_aligned = Layout::from_size_align(40_000, 64).unwrap();
        // SAFETY: the layout is valid and not empty.
        let block = unsafe { Allocator.alloc(large_aligned) };
        assert_eq!(block.addr() % 64, 0);
        // SAFETY: the block came from the allocator with `large_aligned`.
        unsafe { Allocator.dealloc(block, large_aligned) };
    }
}
