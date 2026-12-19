//! A small generator of numbers with the same results on every machine.

/// A number generator that depends on nothing but its seed.
pub(crate) struct Random {
    state: u64,
}

impl Random {
    /// Starts from `seed`.
    pub(crate) fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    /// A number from `0` to `bound - 1`, or zero if `bound` is zero.
    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        if bound <= 1 {
            return 0;
        }
        self.next() % bound
    }

    /// A number from `low` to `high`, including both.
    pub(crate) fn range(&mut self, low: i32, high: i32) -> i32 {
        let span = u64::try_from(i64::from(high) - i64::from(low) + 1).unwrap_or(1);
        let offset = i32::try_from(self.below(span)).unwrap_or(0);
        low + offset
    }

    /// A number from `low` to `high` as an `i64`.
    pub(crate) fn range_i64(&mut self, low: i32, high: i32) -> i64 {
        i64::from(self.range(low, high))
    }
}
