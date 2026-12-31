//! The memory that `reuse` hands out in blocks: size classes, one large reserved region cut into
//! slabs that each hold blocks of one class, and the blocks that threads gave back to all of them.
//!
//! The region is reserved once, without memory behind it: only the pages of blocks that were used
//! take memory. Each slab notes its class in `CLASS_OF`, so a freed block finds its class from its
//! address alone, without asking `malloc` for its size. Threads give blocks to each other in
//! batches, under one lock for each class, so a thread that frees what another one made does not
//! take a lock for each block.

use std::ptr;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, Once, PoisonError};

use crate::reuse::watched;
use crate::{checks, dumps, upward};

/// The step between small size classes, which is also the alignment of every block.
const STEP: usize = 16;

/// How many small size classes there are: blocks of up to `STEP * SMALL` bytes.
const SMALL: usize = 16;

/// How many classes each doubling of the size has above the small ones.
const PER_DOUBLING: usize = 4;

/// How many doublings of the size the classes above the small ones cover: up to 32 KiB.
const DOUBLINGS: usize = 7;

/// How many size classes there are.
pub(crate) const CLASSES: usize = SMALL + PER_DOUBLING * DOUBLINGS;

/// The largest block that a class serves.
pub(crate) const LARGEST: usize = (STEP * SMALL) << DOUBLINGS;

/// The size of the largest small class, as a power of two.
const SMALL_POWER: u32 = (STEP * SMALL).ilog2();

/// The bytes of a slab, which is aligned to them. Miri takes long for memory, so it has small ones, in which the
/// largest classes have no place.
const SLAB: usize = if cfg!(miri) { 64 } else { 256 } * 1024;

/// The bytes of the region: address space only, until blocks are used.
const REGION: usize = if cfg!(miri) {
    64 * SLAB
} else {
    64 * 1024 * 1024 * 1024
};

/// What a program says that shall check its objects and gets no region.
const REFUSED: &[u8] = b"error: `ASTERION_CHECK_OBJECTS` is set, but the system does not give this program 64 GiB of \
    addresses, so it cannot check its own memory\n  note: run `ulimit -v unlimited` first; to limit how much memory it \
    uses, write `systemd-run --user --scope -p MemoryMax=8G` before the command\n";

/// How many slabs the region has.
const SLABS: usize = REGION / SLAB;

/// The class of each slab that was handed out, plus one; 0 for one that was not.
static CLASS_OF: [AtomicU8; SLABS] = [const { AtomicU8::new(0) }; SLABS];

/// How many slabs were handed out.
static USED: AtomicUsize = AtomicUsize::new(0);

/// The class that serves a request of `bytes` bytes, if one does.
pub(crate) fn class_for(bytes: usize) -> Option<usize> {
    if bytes <= STEP * SMALL {
        return Some(bytes.max(1).div_ceil(STEP) - 1);
    }
    if bytes > LARGEST {
        return None;
    }
    let power = (bytes - 1).ilog2();
    let base = 1_usize << power;
    let step = base / PER_DOUBLING;
    let within = (bytes - base).div_ceil(step);
    let doubling = usize::try_from(power.checked_sub(SMALL_POWER)?).ok()?;
    Some(SMALL + doubling * PER_DOUBLING + within - 1)
}

/// The same for a request that one of the small classes serves.
#[inline]
pub(crate) fn small_class_for(bytes: usize) -> Option<usize> {
    let last = bytes.wrapping_sub(1);
    (last < STEP * SMALL).then_some(last / STEP)
}

/// The class that serves a request of `bytes` bytes aligned to `align`, a power of two, if one does:
/// slabs are aligned to more than any class, so the blocks of a class whose size is a multiple of
/// `align` are aligned to it.
pub(crate) fn aligned_class(bytes: usize, align: usize) -> Option<usize> {
    let first = class_for(bytes.max(align))?;
    (first..CLASSES).find(|class| size(*class).is_multiple_of(align))
}

/// The bytes of the blocks of a class.
pub(crate) const fn size(class: usize) -> usize {
    match class.checked_sub(SMALL) {
        None => (class + 1) * STEP,
        Some(above) => {
            let base = (STEP * SMALL) << (above / PER_DOUBLING);
            base + (above % PER_DOUBLING + 1) * (base / PER_DOUBLING)
        }
    }
}

/// How many blocks of a class go from one thread to the others at once. A thread keeps up to
/// twice as many.
pub(crate) fn batch(class: usize) -> usize {
    BATCHES.get(class).copied().unwrap_or(2)
}

/// `batch` of each class: as many blocks as fit 16 KiB, from 2 to 64.
static BATCHES: [usize; CLASSES] = {
    let mut batches = [0; CLASSES];
    let mut rest: &mut [usize] = &mut batches;
    let mut class = 0;
    while let [first, after @ ..] = rest {
        let fitting = 16 * 1024 / size(class);
        *first = if fitting < 2 {
            2
        } else if fitting > 64 {
            64
        } else {
            fitting
        };
        rest = after;
        class += 1;
    }
    batches
};

/// The address of the region: 0 before it was reserved, 1 if the system refused it.
static BASE: AtomicUsize = AtomicUsize::new(0);

/// The reserved region: its first byte, or none if the system refused it.
fn region() -> Option<*mut u8> {
    let base = match BASE.load(Ordering::Acquire) {
        0 => reserve(),
        base => base,
    };
    (base > 1).then(|| ptr::with_exposed_provenance_mut(base))
}

/// Reserves the region once, and gives back its address, or 1.
#[cold]
fn reserve() -> usize {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if cfg!(miri) {
            let base = watched::region(REGION, SLAB).expose_provenance();
            BASE.store(base, Ordering::Release);
            return;
        }
        // SAFETY: a new anonymous private mapping, which touches no memory that exists. Without a
        // reservation of memory, its pages take memory only when they are first written.
        let mapped = unsafe {
            libc::mmap(
                ptr::null_mut(),
                REGION + SLAB,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_ANONYMOUS | libc::MAP_PRIVATE | libc::MAP_NORESERVE,
                -1,
                0,
            )
        };
        // The region starts at the first slab boundary inside the mapping.
        let base = if mapped == libc::MAP_FAILED {
            if checks::is_asked_for() {
                // The program would run on `malloc` then, and nobody would know that its own allocator is not tested.
                upward::end(REFUSED);
            }
            1
        } else {
            dumps::leave_out(mapped.cast(), REGION + SLAB);
            mapped.expose_provenance().next_multiple_of(SLAB)
        };
        BASE.store(base, Ordering::Release);
    });
    BASE.load(Ordering::Acquire)
}

/// The class of a block that a slab was cut into, or none for any other block.
///
/// Whoever has the address of a block got it after its slab was noted, so the order of memory needs no
/// care here. Without a region no slab is noted, so its address does not matter then.
#[inline]
pub(crate) fn class_of(block: *mut u8) -> Option<usize> {
    let offset = block.addr().wrapping_sub(BASE.load(Ordering::Relaxed));
    let noted = CLASS_OF.get(offset / SLAB)?.load(Ordering::Relaxed);
    usize::from(noted).checked_sub(1)
}

/// A new slab for a class: its first byte and the byte after it. None when the region is used up
/// or the system refused it.
pub(crate) fn new_slab(class: usize) -> Option<(*mut u8, *mut u8)> {
    let base = region()?;
    let index = USED.fetch_add(1, Ordering::Relaxed);
    let noted = CLASS_OF.get(index)?;
    noted.store(u8::try_from(class + 1).ok()?, Ordering::Release);
    let start = base.wrapping_add(index * SLAB);
    Some((start, start.wrapping_add(SLAB)))
}

/// What all threads share of a class: the batches that threads gave back, and the rest of a slab of
/// a thread that ended.
struct Shared {
    /// The first block of the first batch, or 0. A batch is a list through the first word of its
    /// blocks; the first block of a batch holds the next batch in its second word.
    batches: usize,
    /// The rest of a slab: the address of its next block, and the address after the slab.
    rest: (usize, usize),
}

/// What all threads share, for each class.
static SHARED: [Mutex<Shared>; CLASSES] = [const {
    Mutex::new(Shared {
        batches: 0,
        rest: (0, 0),
    })
}; CLASSES];

/// Does something with what all threads share of a class.
fn shared<R>(class: usize, change: impl FnOnce(&mut Shared) -> R) -> Option<R> {
    let shared = SHARED.get(class)?;
    Some(change(
        &mut shared.lock().unwrap_or_else(PoisonError::into_inner),
    ))
}

/// The second word of a block, which the first block of a batch uses for the next batch. It holds
/// an address, as bytes, so that it needs no alignment.
fn second_word(block: *mut u8) -> *mut [u8; 8] {
    block.wrapping_add(8).cast::<[u8; 8]>()
}

/// Gives a batch of blocks, a list that ends with null, to all threads.
pub(crate) fn give_batch(class: usize, first: *mut u8) {
    if first.is_null() {
        return;
    }
    shared(class, |shared| {
        let next = ptr::with_exposed_provenance_mut::<u8>(shared.batches);
        // SAFETY: `first` is a free block of at least 16 bytes, which nothing else uses: its second
        // word is free to hold the next batch.
        unsafe { second_word(first).write(next.expose_provenance().to_ne_bytes()) };
        shared.batches = first.expose_provenance();
    });
}

/// Takes a batch of blocks that threads gave back: a list that ends with null.
pub(crate) fn take_batch(class: usize) -> Option<*mut u8> {
    shared(class, |shared| {
        let first = ptr::with_exposed_provenance_mut::<u8>(shared.batches);
        if first.is_null() {
            return None;
        }
        // SAFETY: `first` is the first block of a batch, whose second word holds the next batch.
        let next = unsafe { second_word(first).read() };
        shared.batches = usize::from_ne_bytes(next);
        Some(first)
    })
    .flatten()
}

/// Keeps the rest of the slab of a thread that ends, for the next thread that needs one. If one is
/// kept already, the rest is left: address space, without memory behind its pages that were not
/// used.
///
/// Most slabs end with some bytes that are too few for a block. Those are no rest: whoever takes one cuts a block from it
/// without asking again.
pub(crate) fn give_rest(class: usize, next: *mut u8, end: *mut u8) {
    if next.addr() + size(class) > end.addr() {
        return;
    }
    shared(class, |shared| {
        if shared.rest.0 >= shared.rest.1 {
            shared.rest = (next.expose_provenance(), end.expose_provenance());
        }
    });
}

/// The rest of a slab of a thread that ended, if one is kept.
pub(crate) fn take_rest(class: usize) -> Option<(*mut u8, *mut u8)> {
    shared(class, |shared| {
        let (next, end) = shared.rest;
        if next >= end {
            return None;
        }
        shared.rest = (0, 0);
        Some((
            ptr::with_exposed_provenance_mut(next),
            ptr::with_exposed_provenance_mut(end),
        ))
    })
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::{
        CLASSES, LARGEST, aligned_class, batch, class_for, class_of, size, small_class_for,
    };
    use std::ptr;

    // [EFF-32]
    #[test]
    fn a_class_has_room_for_every_request_that_it_serves_and_no_smaller_class_does() {
        for bytes in 1..=LARGEST {
            let class = class_for(bytes).unwrap();
            assert!(size(class) >= bytes, "{bytes}");
            assert!(class == 0 || size(class - 1) < bytes, "{bytes}");
            assert_eq!(size(class) % 16, 0);
            assert_eq!(small_class_for(bytes), (bytes <= 256).then_some(class));
        }
        assert_eq!(small_class_for(0), None);
        assert_eq!(class_for(LARGEST + 1), None);
        assert_eq!(class_for(LARGEST), Some(CLASSES - 1));
        assert_eq!(
            (size(15), size(16), size(19), size(20)),
            (256, 320, 512, 640)
        );
        assert!((0..CLASSES).all(|class| (2..=64).contains(&batch(class))));
        for align in [32, 64, 128, 256, 4096] {
            for bytes in [1, 100, 700, 5000] {
                let class = aligned_class(bytes, align).unwrap();
                assert!(size(class) >= bytes && size(class).is_multiple_of(align));
            }
        }
        assert_eq!(aligned_class(LARGEST, 8192), Some(CLASSES - 1));
    }

    // [EFF-32]
    #[test]
    fn memory_outside_of_the_slabs_has_no_class() {
        let own = Box::new(0_u64);
        let own = (&raw const *own).cast_mut().cast::<u8>();
        for block in [ptr::null_mut(), ptr::dangling_mut(), own] {
            assert_eq!(class_of(block), None);
        }
    }
}
