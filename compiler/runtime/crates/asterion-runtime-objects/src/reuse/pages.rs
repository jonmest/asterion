//! Which pages of the slabs the system has back.
//!
//! One block that is still used keeps its slab, but not the pages of the others. A free block is out of all lists
//! exactly if a page that it touches is gone. So which blocks those are needs no list of its own, which would lie in
//! the pages that are gone, and a block across two pages needs no case of its own.
//!
//! The pages of a slab change only under the lock of its class, or by the look that keeps all others from them
//! meanwhile (`slabs::take_idle`).

use std::ops::Range;
use std::ptr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crate::reuse::blocks;
use crate::reuse::slabs::{self, SLAB, SLABS, Slab};

/// How many pages a slab has at most, each with a bit.
pub(super) const PAGES: usize = 64;

/// The pages of each slab that the system has, a bit for each.
static GONE: [AtomicU64; SLABS] = [const { AtomicU64::new(0) }; SLABS];

/// The bytes of a page. Linux on arm64 can have larger ones than on x86-64.
fn page() -> usize {
    static PAGE: AtomicUsize = AtomicUsize::new(0);
    let known = PAGE.load(Ordering::Relaxed);
    if known != 0 {
        return known;
    }
    // SAFETY: it only reads a number.
    let asked = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    let page = usize::try_from(asked)
        .unwrap_or(SLAB)
        .clamp(SLAB / PAGES, SLAB);
    PAGE.store(page, Ordering::Relaxed);
    page
}

/// How the slabs of a class are cut into blocks.
#[derive(Clone, Copy)]
pub(super) struct Cut {
    size: usize,
    blocks: usize,
    page: usize,
}

impl Cut {
    pub(super) fn of(class: usize) -> Self {
        Self {
            size: slabs::size(class),
            blocks: slabs::blocks_in_one(class),
            page: page(),
        }
    }

    /// The pages that a block touches.
    fn pages_of(self, block: usize) -> Range<usize> {
        let start = block * self.size;
        start / self.page..(start + self.size - 1) / self.page + 1
    }

    /// The blocks that touch a page.
    fn blocks_on(self, page: usize) -> Range<usize> {
        let first = page * self.page / self.size;
        let end = ((page + 1) * self.page).div_ceil(self.size);
        first.min(self.blocks)..end.min(self.blocks)
    }

    /// Whether a block touches one of these pages.
    fn touches(self, block: usize, pages: u64) -> bool {
        bits(self.pages_of(block)) & pages != 0
    }

    /// The number of a block in its slab.
    fn number_of(self, block: *mut u8) -> usize {
        block.addr() % SLAB / self.size
    }

    /// The pages of a slab that hold any block.
    fn all(self) -> u64 {
        bits(0..(self.blocks * self.size).div_ceil(self.page))
    }
}

fn bits(pages: Range<usize>) -> u64 {
    let below = |end: usize| {
        u32::try_from(end)
            .ok()
            .and_then(|end| 1_u64.checked_shl(end))
            .map_or(u64::MAX, |bit| bit - 1)
    };
    below(pages.end) & !below(pages.start)
}

/// The idle blocks of a slab: how many touch each page, and all of them as a list.
pub(super) struct Idle {
    counts: [u16; PAGES],
    first: *mut u8,
}

impl Idle {
    /// Adds an idle block, which is in no other list any more.
    pub(super) fn add(&mut self, cut: Cut, block: *mut u8) {
        let pages = cut.pages_of(cut.number_of(block));
        for count in self.counts.get_mut(pages).into_iter().flatten() {
            *count += 1;
        }
        blocks::set_next(block, self.first);
        self.first = block;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.first.is_null()
    }

    /// Takes all blocks out, those of one page after those of another.
    pub(super) fn by_page(&mut self, cut: Cut, mut take: impl FnMut(*mut u8)) {
        let mut of_page = [ptr::null_mut(); PAGES];
        while !self.first.is_null() {
            let block = self.first;
            self.first = blocks::next_of(block);
            let page = cut.pages_of(cut.number_of(block)).start;
            if let Some(first) = of_page.get_mut(page) {
                blocks::set_next(block, *first);
                *first = block;
            }
        }
        for mut block in of_page.into_iter().rev() {
            while !block.is_null() {
                let next = blocks::next_of(block);
                take(block);
                block = next;
            }
        }
    }

    /// The pages of a slab that nobody needs: those that are gone, and those whose blocks are all idle or out of
    /// the lists already.
    fn not_needed(&self, cut: Cut, slab: Slab) -> u64 {
        let gone = gone(slab);
        let mut found = gone;
        for (page, count) in self.counts.iter().enumerate() {
            let on = cut.blocks_on(page);
            // Of the blocks on a page that is not gone, only the first and the last can touch one that is.
            let second = on.start + 1;
            let ends = on
                .clone()
                .take(1)
                .chain(second.max(on.end.saturating_sub(1))..on.end);
            let out = ends.filter(|block| cut.touches(*block, gone));
            if !on.is_empty() && usize::from(*count) + out.count() == on.len() {
                found |= bits(page..page + 1);
            }
        }
        found
    }
}

fn gone(slab: Slab) -> u64 {
    GONE.get(slab.0)
        .map_or(0, |gone| gone.load(Ordering::Relaxed))
}

/// Notes the pages of a slab that go, before they do: whoever calls this puts the blocks that touch them into no list.
/// The result is how many bytes that are.
pub(super) fn note(cut: Cut, slab: Slab, idle: &Idle) -> Option<Going> {
    let before = gone(slab);
    let pages = idle.not_needed(cut, slab);
    if pages == before {
        return None;
    }
    GONE.get(slab.0)?.store(pages, Ordering::Relaxed);
    Some(Going {
        slab,
        pages: pages & !before,
        is_whole: pages & cut.all() == cut.all(),
        page: cut.page,
    })
}

/// Whether a block touches a page that is gone or goes.
pub(super) fn is_out(cut: Cut, slab: Slab, block: *mut u8) -> bool {
    cut.touches(cut.number_of(block), gone(slab))
}

/// Pages of a slab that go.
pub(super) struct Going {
    slab: Slab,
    pages: u64,
    is_whole: bool,
    page: usize,
}

impl Going {
    /// Gives the pages to the system. The result is how many bytes they have.
    pub(super) fn give(self) -> usize {
        let bytes = self.page * usize::try_from(self.pages.count_ones()).unwrap_or(0);
        let mut left = self.pages;
        while left != 0 {
            let first = left.trailing_zeros();
            let count = (left >> first).trailing_ones();
            let run =
                usize::try_from(first).unwrap_or(0)..usize::try_from(first + count).unwrap_or(0);
            left &= !bits(run.clone());
            slabs::give_bytes(self.slab, run.start * self.page..run.end * self.page);
        }
        if self.is_whole {
            if let Some(gone) = GONE.get(self.slab.0) {
                gone.store(0, Ordering::Relaxed);
            }
            slabs::give_slab(self.slab);
        }
        bytes
    }
}

/// Takes back pages of the first slab from `from` on that is of `class` and has some that are gone: the blocks that
/// touch them and are free now, as a list that ends with null, and the number of the slab. Only as many pages as about
/// `count` blocks need. The caller has the lock of the class.
pub(super) fn take_back(class: usize, from: Slab, count: usize) -> Option<(*mut u8, Slab)> {
    let mut slabs = (from.0..slabs::used()).map(Slab);
    let is_hollow = |slab: &Slab| gone(*slab) != 0 && slabs::is_of(*slab, class);
    let slab = slabs.find(is_hollow)?;
    let cut = Cut::of(class);
    let before = gone(slab);
    let first = cut
        .blocks_on(usize::try_from(before.trailing_zeros()).ok()?)
        .find(|block| cut.touches(*block, before))?;
    let last = (first..cut.blocks)
        .take(count.max(1))
        .take_while(|block| cut.touches(*block, before))
        .last()?;
    let end = cut.pages_of(last).end;
    let after = before & !bits(0..end);
    GONE.get(slab.0)?.store(after, Ordering::Relaxed);
    let start = slabs::start_of(slab)?;
    let mut blocks_back = ptr::null_mut();
    let free = (first..cut.blocks_on(end - 1).end).rev();
    let come_back = free.filter(|block| cut.touches(*block, before) && !cut.touches(*block, after));
    for block in come_back {
        let block = start.wrapping_add(block * cut.size);
        blocks::set_next(block, blocks_back);
        blocks_back = block;
    }
    Some((blocks_back, slab))
}
