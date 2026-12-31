//! Gives memory back to the system that nobody has used for a while.
//!
//! Blocks that a program freed wait for the next objects of their size, which is what makes those cheap. After a
//! moment with much work, most of them wait in vain. So somebody looks every some seconds: what lay in the lists of all
//! threads since the last look is idle, and a page whose blocks are all idle goes back to the system (`pages.rs`). If
//! all pages of a slab are gone, it can become one of any size. A program that needs as much again and again uses its
//! blocks between two looks, and pays nothing.
//!
//! The usual case knows nothing of this: only batches are counted, when they are given and taken. Nobody looks while
//! nothing was freed since the last look, so a program that rests is never woken for it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use std::{ptr, slice};

use crate::reuse::pages::{self, Cut, Idle};
use crate::reuse::slabs::{self, CLASSES, Slab};
use crate::reuse::{aside, blocks, large};

/// How long memory lies unused at least before the system gets it back, and at most about twice that.
const IDLE: Duration = Duration::from_secs(10);

/// How much longer than a look the pause after it is at least, so that looks take less than a hundredth of a core.
const PAUSES: u32 = 100;

/// Whether the thread that looks sleeps until something is freed.
static ASLEEP: AtomicBool = AtomicBool::new(false);
static THREAD: OnceLock<Thread> = OnceLock::new();

/// Notes that something was freed which may lie idle. The one who sleeps notes that before it looks for such memory a
/// last time, under the same locks as those who free, so one of the two sees the other.
pub(super) fn wake() {
    if ASLEEP.load(Ordering::SeqCst)
        && ASLEEP.swap(false, Ordering::SeqCst)
        && let Some(thread) = THREAD.get()
    {
        thread.unpark();
    }
}

/// Gives back what nobody uses, on this thread, until `has_ended`. Whoever sets that wakes this thread.
pub fn give_back_until(has_ended: &AtomicBool) {
    THREAD.get_or_init(thread::current);
    let mut pause = IDLE;
    while !has_ended.load(Ordering::Acquire) {
        if is_worth_a_look() {
            let next = Instant::now() + pause;
            while !has_ended.load(Ordering::Acquire) {
                let left = next.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    let began = Instant::now();
                    let _bytes = give_back();
                    pause = IDLE.max(began.elapsed() * PAUSES);
                    break;
                }
                thread::park_timeout(left);
            }
        } else {
            ASLEEP.store(true, Ordering::SeqCst);
            while ASLEEP.load(Ordering::SeqCst)
                && !is_worth_a_look()
                && !has_ended.load(Ordering::Acquire)
            {
                thread::park();
            }
            ASLEEP.store(false, Ordering::SeqCst);
        }
    }
}

/// Whether enough lies idle, and some of it came since the last look.
fn is_worth_a_look() -> bool {
    (0..CLASSES).any(slabs::has_idle) || large::is_waiting()
}

/// Gives back what nobody used since the last time that this ran, and how many bytes that was.
fn give_back() -> usize {
    aside::give_all();
    large::give_idle() + (0..CLASSES).map(give_class).sum::<usize>()
}

fn give_class(class: usize) -> usize {
    let Some((idle, hollow)) = slabs::take_idle(class) else {
        return 0;
    };
    let mut batches = Batches::of(class);
    let Some(mut table) = Table::new(slabs::used()) else {
        for block in Blocks::from(idle) {
            batches.put(block);
        }
        drop(batches);
        slabs::end_look(class, hollow);
        return 0;
    };
    let cut = Cut::of(class);
    let slabs = table.all();
    for block in Blocks::from(idle) {
        if let Some(idle) = slabs::slab_of(block).and_then(|slab| slabs.get_mut(slab.0)) {
            idle.add(cut, block);
        }
    }
    let mut bytes = 0;
    let mut first = hollow;
    // The first slab comes last, so its blocks are used first: what is needed later gathers at the start.
    for (number, idle) in slabs.iter_mut().enumerate().rev() {
        let slab = Slab(number);
        if idle.is_empty() {
            continue;
        }
        let going = pages::note(cut, slab, idle);
        idle.by_page(cut, |block| {
            if !pages::is_out(cut, slab, block) {
                batches.put(block);
            }
        });
        if let Some(going) = going {
            bytes += going.give();
            first = first.min(slab);
        }
    }
    drop(batches);
    slabs::end_look(class, first);
    bytes
}

/// Puts idle blocks back into the lists of all threads, in batches.
struct Batches {
    class: usize,
    first: *mut u8,
    count: usize,
}

impl Batches {
    fn of(class: usize) -> Self {
        Self {
            class,
            first: ptr::null_mut(),
            count: 0,
        }
    }

    fn put(&mut self, block: *mut u8) {
        blocks::set_next(block, self.first);
        self.first = block;
        self.count += 1;
        if self.count == slabs::batch(self.class) {
            slabs::put_idle(self.class, self.first);
            (self.first, self.count) = (ptr::null_mut(), 0);
        }
    }
}

impl Drop for Batches {
    fn drop(&mut self) {
        slabs::put_idle(self.class, self.first);
    }
}

/// The idle blocks of each slab. Their memory comes from `malloc` and goes back at once: as a block of ours it would lie
/// idle itself, and be a reason for the next look.
struct Table(*mut Idle, usize);

impl Table {
    fn new(slabs: usize) -> Option<Self> {
        // SAFETY: `calloc` has no requirements.
        let start = unsafe { libc::calloc(slabs.max(1), size_of::<Idle>()) };
        (!start.is_null()).then_some(Self(start.cast(), slabs))
    }

    fn all(&mut self) -> &mut [Idle] {
        // SAFETY: the memory has room for as many, is aligned for all numbers, and zero is a slab without any.
        unsafe { slice::from_raw_parts_mut(self.0, self.1) }
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        // SAFETY: it came from `calloc`, and nobody has it any more.
        unsafe { libc::free(self.0.cast()) };
    }
}

/// All blocks of some batches, one after the other. Each may be changed as soon as the next one was asked for.
struct Blocks {
    /// The next block of this batch, and the first one of the next batch.
    block: *mut u8,
    batch: *mut u8,
}

impl Blocks {
    fn from(first: *mut u8) -> Self {
        Self {
            block: ptr::null_mut(),
            batch: first,
        }
    }
}

impl Iterator for Blocks {
    type Item = *mut u8;

    fn next(&mut self) -> Option<*mut u8> {
        if self.block.is_null() {
            self.block = self.batch;
            if self.block.is_null() {
                return None;
            }
            self.batch = slabs::batch_after(self.block);
        }
        let block = self.block;
        self.block = blocks::next_of(block);
        Some(block)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::give_class;
    use crate::memory;
    use crate::reuse::blocks::{allocate, free, give_all_back};
    use crate::reuse::slabs::{self, SLAB};

    /// Makes `count` blocks of `size` bytes with a number in each.
    fn made(size: usize, count: usize) -> Vec<*mut u8> {
        let blocks: Vec<*mut u8> = (0..count).map(|_| allocate(size)).collect();
        for block in &blocks {
            memory::write(memory::address(*block), 0, 7);
        }
        blocks
    }

    /// Writes the address of a block into some of its words.
    fn mark(block: u64, places: [i32; 4]) {
        for place in places {
            memory::write(block, place, block);
        }
    }

    fn free_all(blocks: Vec<*mut u8>) {
        for block in blocks {
            free(block);
        }
        give_all_back();
    }

    // Each test has a size of its own, since all threads share the lists.
    #[test]
    #[cfg_attr(miri, ignore = "its blocks come from no slab")]
    fn slabs_that_nobody_used_between_two_looks_go_back() {
        const SIZE: usize = 1792;
        let class = slabs::class_for(SIZE).unwrap();
        let count = 4 * slabs::blocks_in_one(class);
        free_all(made(SIZE, count));
        assert_eq!(give_class(class), 0, "they were used since the last look");
        // The test about the ends of slabs uses blocks of all sizes, which can keep a page or two of this one.
        let bytes = give_class(class);
        assert!(
            bytes <= 4 * SLAB && bytes + 2 * 4096.max(SLAB / 64) >= 4 * SLAB,
            "{bytes}"
        );
        assert_eq!(give_class(class), 0, "nothing is left");
        // They can be used again, each only once.
        let again = made(SIZE, count);
        let places: BTreeSet<usize> = again.iter().map(|block| block.addr()).collect();
        assert_eq!(places.len(), count);
        free_all(again);
    }

    #[test]
    #[cfg_attr(miri, ignore = "its blocks come from no slab")]
    fn a_slab_with_one_block_in_use_keeps_only_its_pages() {
        const SIZE: usize = 1536;
        let class = slabs::class_for(SIZE).unwrap();
        let all = slabs::blocks_in_one(class);
        let mut blocks = made(SIZE, 3 * all);
        let kept = blocks.swap_remove(all + 5);
        free_all(blocks);
        assert_eq!(give_class(class), 0);
        let bytes = give_class(class);
        assert!(
            bytes < 3 * SLAB && bytes >= 3 * SLAB - 3 * 4096.max(SLAB / 64),
            "{bytes}"
        );
        assert_eq!(memory::read(memory::address(kept), 0), 7);
        // The others can be used again, each only once, and the one that was used is not among them.
        let again = made(SIZE, 3 * all - 1);
        let places: BTreeSet<usize> = again.iter().map(|block| block.addr()).collect();
        assert_eq!(places.len(), 3 * all - 1);
        assert!(!places.contains(&kept.addr()));
        free_all(again);
        free(kept);
    }

    /// Blocks of several sizes, of which some stay in use while the pages of the others go and come back.
    #[test]
    #[cfg_attr(miri, ignore = "its blocks come from no slab")]
    fn no_block_is_given_twice_and_none_in_use_changes() {
        // One that fits a page exactly, some across two pages, and one over several.
        for size in [48, 240, 2048, 2560, 7168, 28 * 1024] {
            let class = slabs::class_for(size).unwrap();
            let words = i32::try_from(slabs::size(class) / 8).unwrap();
            let places = [0, 1, words / 2, words - 1].map(|word| word * 8);
            let mut random = 1_u64;
            let mut used: BTreeSet<u64> = BTreeSet::new();
            for round in 0..12 {
                let count = slabs::blocks_in_one(class) * (1 + round % 3);
                for _ in 0..count {
                    let block = memory::address(allocate(size));
                    assert!(used.insert(block), "{size}: a block was given twice");
                    mark(block, places);
                }
                let (keep, go): (Vec<u64>, Vec<u64>) = used.iter().partition(|_| {
                    random ^= random << 13;
                    random ^= random >> 7;
                    random ^= random << 17;
                    random.is_multiple_of(9)
                });
                used = keep.into_iter().collect();
                free_all(go.into_iter().map(memory::pointer).collect());
                for _ in 0..round % 4 {
                    give_class(class);
                }
                for block in &used {
                    assert_eq!(places.map(|place| memory::read(*block, place)), [*block; 4]);
                }
            }
            free_all(used.into_iter().map(memory::pointer).collect());
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "its blocks come from no slab")]
    fn blocks_that_are_used_again_and_again_stay() {
        const SIZE: usize = 1280;
        let class = slabs::class_for(SIZE).unwrap();
        let count = 3 * slabs::blocks_in_one(class);
        for _ in 0..5 {
            free_all(made(SIZE, count));
            assert_eq!(give_class(class), 0);
        }
    }
}
