//! Room for the samples of one thread. The signal handler of the thread puts them in, and the code
//! that collects a profile takes them out at the same time. Neither waits for the other, and
//! nothing takes memory: a sample that has no room is counted and left out.

use std::iter;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// How many words a ring has: more than two seconds of samples with the longest lists of calls.
const WORDS: usize = 1 << 15;

/// Samples on their way out of a thread: for each one a word with its length, and then its words.
#[derive(Debug)]
pub(crate) struct Ring {
    words: Box<[AtomicU64]>,
    /// How many words were ever put in. Only the signal handler changes it.
    put: AtomicUsize,
    /// How many words were ever taken out. Only the code that collects changes it.
    taken: AtomicUsize,
    /// How many samples had no room.
    lost: AtomicU64,
}

impl Ring {
    pub(crate) fn new() -> Ring {
        Ring {
            words: iter::repeat_with(AtomicU64::default).take(WORDS).collect(),
            put: AtomicUsize::new(0),
            taken: AtomicUsize::new(0),
            lost: AtomicU64::new(0),
        }
    }

    fn word(&self, position: usize) -> Option<&AtomicU64> {
        self.words.get(position % WORDS)
    }

    /// Puts a sample in, if there is room. For the signal handler of the thread.
    pub(crate) fn put(&self, sample: &[u64]) {
        let start = self.put.load(Ordering::Relaxed);
        let used = start.wrapping_sub(self.taken.load(Ordering::Acquire));
        if used + sample.len() + 1 > WORDS {
            self.lost.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let length = u64::try_from(sample.len()).unwrap_or_default();
        let words = iter::once(length).chain(sample.iter().copied());
        for (position, word) in words.enumerate() {
            if let Some(place) = self.word(start.wrapping_add(position)) {
                place.store(word, Ordering::Relaxed);
            }
        }
        let end = start.wrapping_add(sample.len() + 1);
        self.put.store(end, Ordering::Release);
    }

    /// Takes every sample out. Only one thread at a time calls it.
    pub(crate) fn take(&self, mut see: impl FnMut(Vec<u64>)) {
        let end = self.put.load(Ordering::Acquire);
        let mut at = self.taken.load(Ordering::Relaxed);
        let read = |position| {
            let word = self.word(position);
            word.map_or(0, |word| word.load(Ordering::Relaxed))
        };
        while at != end {
            let length = usize::try_from(read(at)).unwrap_or_default();
            see((1..=length)
                .map(|word| read(at.wrapping_add(word)))
                .collect());
            at = at.wrapping_add(length + 1);
        }
        self.taken.store(at, Ordering::Release);
    }

    /// How many samples had no room since the last call.
    pub(crate) fn lost(&self) -> u64 {
        self.lost.swap(0, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::{Ring, WORDS};

    fn taken(ring: &Ring) -> Vec<Vec<u64>> {
        let mut all = Vec::new();
        ring.take(|sample| all.push(sample));
        all
    }

    // [PRG-56]
    #[test]
    fn samples_come_out_as_they_went_in_also_around_the_end() {
        let ring = Ring::new();
        for round in 0..3_000 {
            let sample: Vec<u64> = (0..round % 60).collect();
            ring.put(&sample);
            ring.put(&[]);
            assert_eq!(taken(&ring), [sample, Vec::new()]);
        }
        assert_eq!(ring.lost(), 0);
    }

    // [PRG-56]
    #[test]
    fn a_sample_without_room_is_left_out_and_counted() {
        let ring = Ring::new();
        let half = vec![7; WORDS / 2 - 1];
        for _ in 0..3 {
            ring.put(&half);
        }
        assert_eq!(taken(&ring).len(), 2);
        assert_eq!((ring.lost(), ring.lost()), (1, 0));
        ring.put(&[1]);
        assert_eq!(taken(&ring), [[1]]);
    }
}
