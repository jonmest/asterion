//! A stable sort that ends for every function, also for one whose orders do not fit together.

/// Sorts words, or pairs of them, from the smallest to the largest.
pub(super) fn sort<T: Copy>(words: &mut [T], is_greater: &mut impl FnMut(T, T) -> bool) {
    let length = words.len();
    let mut scratch = words.to_vec();
    let mut width = 1usize;
    let mut in_words = true;
    while width < length {
        if in_words {
            merge_pass(words, &mut scratch, width, is_greater);
        } else {
            merge_pass(&scratch, words, width, is_greater);
        }
        in_words = !in_words;
        width = width.saturating_mul(2);
    }
    if !in_words {
        words.copy_from_slice(&scratch);
    }
}

/// Merges each two runs of `width` words that are next to each other into `dest`, taking the left one
/// first when two are equal.
fn merge_pass<T: Copy>(
    source: &[T],
    dest: &mut [T],
    width: usize,
    is_greater: &mut impl FnMut(T, T) -> bool,
) {
    let length = source.len();
    let mut start = 0usize;
    let mut out = dest.iter_mut();
    while start < length {
        let middle = start.saturating_add(width).min(length);
        let end = middle.saturating_add(width).min(length);
        let run = |from, to| source.get(from..to).unwrap_or_default().iter().copied();
        let mut left = run(start, middle).peekable();
        let mut right = run(middle, end).peekable();
        while let (Some(first), Some(second)) = (left.peek().copied(), right.peek().copied()) {
            let chosen = if is_greater(first, second) {
                right.next()
            } else {
                left.next()
            };
            if let (Some(slot), Some(chosen)) = (out.next(), chosen) {
                *slot = chosen;
            }
        }
        for (item, slot) in left.chain(right).zip(&mut out) {
            *slot = item;
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::sort;

    // [TYP-60]
    #[test]
    fn equal_words_keep_their_order_and_a_wrong_order_ends() {
        let mut words: Vec<u64> = vec![31, 12, 30, 11, 20, 10, 32];
        sort(&mut words, &mut |left, right| left / 10 > right / 10);
        assert_eq!(words, [12, 11, 10, 20, 31, 30, 32]);
        sort(&mut words, &mut |_, _| true);
        words.sort_unstable();
        assert_eq!(words, [10, 11, 12, 20, 30, 31, 32]);
    }
}
