//! The freed objects that are kept for a while when objects are marked, so that a count that is one too
//! low is found.

use std::collections::VecDeque;

/// How many are kept before the memory of the oldest is reused.
const MOST: usize = 1 << 18;

/// How many bytes they have together at most, except for a last one that is larger: a test that works with
/// large arrays would otherwise keep all that it ever made.
const MOST_BYTES: u64 = 64 << 20;

/// The freed objects that are kept, the oldest first.
#[derive(Debug)]
pub(crate) struct Freed {
    blocks: VecDeque<Block>,
    bytes: u64,
}

#[derive(Debug)]
struct Block {
    start: u64,
    bytes: u64,
}

impl Freed {
    pub(crate) const fn new() -> Self {
        Freed {
            blocks: VecDeque::new(),
            bytes: 0,
        }
    }

    /// Keeps the block of a freed object.
    pub(crate) fn keep(&mut self, start: u64, bytes: u64) {
        self.blocks.push_back(Block { start, bytes });
        self.bytes = self.bytes.saturating_add(bytes);
    }

    /// Takes out the oldest block if there are too many, or if they are too large. The last one stays.
    pub(crate) fn next_to_reuse(&mut self) -> Option<u64> {
        let is_full = self.blocks.len() > MOST || self.bytes > MOST_BYTES;
        if !is_full || self.blocks.len() == 1 {
            return None;
        }
        let oldest = self.blocks.pop_front()?;
        self.bytes = self.bytes.saturating_sub(oldest.bytes);
        Some(oldest.start)
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::{Freed, MOST, MOST_BYTES};

    /// The blocks whose memory is reused after each of these sizes was freed, by their numbers.
    fn reused(sizes: &[u64]) -> Vec<Vec<u64>> {
        let mut freed = Freed::new();
        let mut all = Vec::new();
        for (number, bytes) in (0..).zip(sizes) {
            freed.keep(number, *bytes);
            all.push(iter::from_fn(|| freed.next_to_reuse()).collect());
        }
        all
    }

    // [ARC-19]
    #[test]
    fn large_blocks_are_reused_early_and_the_last_one_is_kept() {
        let half = MOST_BYTES / 2;
        let found = reused(&[half, half, 8, MOST_BYTES * 3, 8, 8]);
        assert_eq!(
            found,
            [vec![], vec![], vec![0], vec![1, 2], vec![3], vec![]]
        );
    }

    // [ARC-19]
    #[test]
    fn many_small_blocks_are_kept() {
        let mut freed = Freed::new();
        for number in 0..MOST {
            freed.keep(u64::try_from(number).unwrap(), 64);
            assert_eq!(freed.next_to_reuse(), None);
        }
        freed.keep(0, 64);
        assert_eq!(freed.next_to_reuse(), Some(0));
        assert_eq!(freed.next_to_reuse(), None);
    }
}
