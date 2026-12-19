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
}

const UPPER_WORDS: [&str; 16] = [
    "Alder", "Birch", "Cedar", "Dune", "Ember", "Frost", "Grove", "Haze", "Iron", "Jade", "Kelp",
    "Larch", "Moss", "Nova", "Opal", "Pine",
];

const LOWER_WORDS: [&str; 16] = [
    "alder", "birch", "cedar", "dune", "ember", "frost", "grove", "haze", "iron", "jade", "kelp",
    "larch", "moss", "nova", "opal", "pine",
];

const TEXT_WORDS: [&str; 10] = [
    "alpha", "beta", "gamma", "delta", "omega", "tea", "pear", "red", "stone", "cloud",
];

/// A capitalized type name that depends on the seed and the declaration position.
pub(crate) fn type_name(rng: &mut Random, position: usize, tag: &str) -> String {
    let word = usize::try_from(rng.below(16)).unwrap_or(0);
    let picked = UPPER_WORDS.get(word).copied().unwrap_or("Alder");
    format!("{picked}{tag}{position}")
}

/// A lower-case function name that depends on the seed and the declaration position.
pub(crate) fn function_name(rng: &mut Random, position: usize) -> String {
    let word = usize::try_from(rng.below(16)).unwrap_or(0);
    let picked = LOWER_WORDS.get(word).copied().unwrap_or("alder");
    format!("{picked}f{position}")
}

/// A short word used in generated text.
pub(crate) fn text_word(rng: &mut Random) -> &'static str {
    let word = usize::try_from(rng.below(10)).unwrap_or(0);
    TEXT_WORDS.get(word).copied().unwrap_or("alpha")
}
