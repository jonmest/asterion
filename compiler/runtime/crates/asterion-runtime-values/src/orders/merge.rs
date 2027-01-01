//! A stable sort that ends for every function, also for one whose orders do not fit together.

/// Runs shorter than this are made in place before the merge passes begin.
const SMALL: usize = 24;

/// Sorts words, or pairs of them, from the smallest to the largest.
pub(super) fn sort<T: Copy>(words: &mut [T], is_greater: &mut impl FnMut(T, T) -> bool) {
    let length = words.len();
    if length < 2 {
        return;
    }
    if length <= SMALL {
        insertion_sort(words, is_greater);
        return;
    }
    let mut start = 0usize;
    while start < length {
        let end = start.saturating_add(SMALL).min(length);
        if let Some(run) = words.get_mut(start..end) {
            insertion_sort(run, is_greater);
        }
        start = end;
    }
    let mut scratch = words.to_vec();
    let mut width = SMALL;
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

/// Moves each element left while the one before it is greater, keeping equal ones in their order.
fn insertion_sort<T: Copy>(words: &mut [T], is_greater: &mut impl FnMut(T, T) -> bool) {
    for at in 1..words.len() {
        let Some(value) = words.get(at).copied() else {
            break;
        };
        let mut place = at;
        while place > 0 {
            let Some(previous) = words.get(place - 1).copied() else {
                break;
            };
            if !is_greater(previous, value) {
                break;
            }
            if let Some(slot) = words.get_mut(place) {
                *slot = previous;
            }
            place -= 1;
        }
        if let Some(slot) = words.get_mut(place) {
            *slot = value;
        }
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
    while start < length {
        let middle = start.saturating_add(width).min(length);
        let end = middle.saturating_add(width).min(length);
        let mut left = start;
        let mut right = middle;
        let mut out = start;
        while left < middle && right < end {
            let (Some(first), Some(second)) = (source.get(left), source.get(right)) else {
                break;
            };
            let (chosen, from_left) = if is_greater(*first, *second) {
                (*second, false)
            } else {
                (*first, true)
            };
            if let Some(slot) = dest.get_mut(out) {
                *slot = chosen;
            }
            if from_left {
                left += 1;
            } else {
                right += 1;
            }
            out += 1;
        }
        for at in left..middle {
            if let (Some(item), Some(slot)) = (source.get(at), dest.get_mut(out)) {
                *slot = *item;
            }
            out += 1;
        }
        for at in right..end {
            if let (Some(item), Some(slot)) = (source.get(at), dest.get_mut(out)) {
                *slot = *item;
            }
            out += 1;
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
        assert!(words.len() == 7);
    }

    // [TYP-60]
    #[test]
    fn long_and_short_runs_keep_equal_elements_in_their_order() {
        for length in [0usize, 1, 2, 23, 24, 25, 200] {
            let mut words: Vec<(u64, u64)> = (0..length)
                .map(|at| {
                    let key = u64::try_from((at * 37 + 11) % 13).unwrap_or(0);
                    (key, u64::try_from(at).unwrap_or(0))
                })
                .collect();
            sort(&mut words, &mut |left, right| left.0 > right.0);
            for pair in words.windows(2) {
                if let [left, right] = pair {
                    assert!(left.0 <= right.0);
                    if left.0 == right.0 {
                        assert!(left.1 < right.1);
                    }
                }
            }
        }
    }
}
