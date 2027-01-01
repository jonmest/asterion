//! Sorting numbers by their bytes, without a comparison.

use std::mem;

use crate::orders::Keyed;

/// The number of the values of a byte.
const VALUES: usize = 256;
/// Fewer than this are sorted faster by comparing them.
const FEW: usize = 200;
/// From this many on, ten bits at a time with 1,024 places is faster than eight with 256.
const MORE: usize = 2_048;

/// Sorts pairs by a number that `place` makes of the key of each, from the smallest to the largest.
///
/// It goes through all pairs once for each byte in which the numbers differ, from the lowest on, and puts each
/// pair behind those with a smaller byte. The order of the bytes before stays among equal ones.
pub(super) fn sort(pairs: &mut [Keyed], place: impl Fn(u64) -> u64) {
    if pairs.is_sorted_by_key(|pair| place(pair.key)) {
        return;
    }
    if pairs.len() < FEW {
        pairs.sort_unstable_by_key(|pair| place(pair.key));
        return;
    }
    let first = pairs.first().map_or(0, |pair| place(pair.key));
    let differs = pairs
        .iter()
        .fold(0, |bits, pair| bits | place(pair.key) ^ first);
    let mut others = pairs.to_vec();
    let mut is_in_others = false;
    for shift in (0..u64::BITS).step_by(8) {
        if (differs >> shift).trailing_zeros() >= 8 {
            continue;
        }
        let byte = |pair: &Keyed| usize::try_from(place(pair.key) >> shift & 0xff).unwrap_or(0);
        if is_in_others {
            pass(&others, pairs, byte);
        } else {
            pass(pairs, &mut others, byte);
        }
        is_in_others = !is_in_others;
    }
    if is_in_others {
        pairs.copy_from_slice(&others);
    }
}

/// Sorts pairs as [`sort`], whose numbers are not far from each other and whose second words are small, as the keys of
/// most maps with their places are. Both fit into one word then, which is half as much to move. `key` makes the key
/// from the number again.
pub(super) fn sort_near(pairs: &mut [Keyed], place: impl Fn(u64) -> u64, key: impl Fn(u64) -> u64) {
    let (mut least, mut most, mut second) = (u64::MAX, 0, 0);
    for pair in pairs.iter() {
        let number = place(pair.key);
        (least, most) = (least.min(number), most.max(number));
        second |= pair.value;
    }
    let of_second = u64::BITS - second.leading_zeros();
    let of_first = u64::BITS - most.saturating_sub(least).leading_zeros();
    if of_first + of_second > u64::BITS || of_second == u64::BITS {
        return sort(pairs, place);
    }
    let words = pairs
        .iter()
        .map(|pair| (place(pair.key) - least) << of_second | pair.value);
    let mut words: Vec<u64> = words.collect();
    if words.is_sorted() {
        return;
    }
    if words.len() < FEW {
        words.sort_unstable();
    } else {
        words = sorted_from(words, of_second, of_first + of_second);
    }
    for (pair, word) in pairs.iter_mut().zip(words) {
        *pair = Keyed {
            key: key((word >> of_second) + least),
            value: word & ((1 << of_second) - 1),
        };
    }
}

/// The words in the order of their bits from `first` up to `end`.
fn sorted_from(words: Vec<u64>, first: u32, end: u32) -> Vec<u64> {
    let mut from = words;
    let mut to = vec![0; from.len()];
    if from.len() >= MORE {
        for shift in (first..end).step_by(10) {
            pass_wide(&from, &mut to, shift);
            mem::swap(&mut from, &mut to);
        }
        return from;
    }
    for shift in (first..end).step_by(8) {
        let byte = |word: &u64| usize::try_from(word >> shift & 0xff).unwrap_or(0);
        pass(&from, &mut to, byte);
        mem::swap(&mut from, &mut to);
    }
    from
}

/// Puts the words into `to` in the order of ten bits of each, from `shift` on.
fn pass_wide(from: &[u64], to: &mut [u64], shift: u32) {
    let mut ends = [0_usize; 1_024];
    for word in from {
        let at = usize::try_from(word >> shift & 0x3ff).unwrap_or(0);
        if let Some(end) = ends.get_mut(at) {
            *end += 1;
        }
    }
    let mut before = 0;
    for end in &mut ends {
        before += *end;
        *end = before - *end;
    }
    for word in from {
        let at = usize::try_from(word >> shift & 0x3ff).unwrap_or(0);
        if let Some(next) = ends.get_mut(at)
            && let Some(slot) = to.get_mut(*next)
        {
            *slot = *word;
            *next += 1;
        }
    }
}

/// Puts the pairs into `to` in the order of one byte of each.
fn pass<T: Copy>(from: &[T], to: &mut [T], byte: impl Fn(&T) -> usize) {
    let mut ends = [0_usize; VALUES];
    for pair in from {
        if let Some(end) = ends.get_mut(byte(pair)) {
            *end += 1;
        }
    }
    let mut before = 0;
    for end in &mut ends {
        before += *end;
        *end = before - *end;
    }
    for pair in from {
        if let Some(next) = ends.get_mut(byte(pair))
            && let Some(slot) = to.get_mut(*next)
        {
            *slot = *pair;
            *next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{sort, sort_near};
    use crate::orders::Keyed;

    // [TYP-91]
    #[test]
    fn numbers_of_every_size_are_sorted_with_what_goes_with_them() {
        let mut seed = 5_u64;
        for (count, most) in [
            (3, 9),
            (500, 7),
            (500, 70_000),
            (3_000, u64::MAX),
            (999, 1 << 40),
        ] {
            let mut pairs = Vec::new();
            for at in 0..count {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                pairs.push(Keyed {
                    key: (seed ^ seed >> 29) % most,
                    value: at,
                });
            }
            let mut right = pairs.clone();
            right.sort_by_key(|pair| pair.key.cast_signed());
            let mut near = pairs.clone();
            sort_near(&mut near, |word| word ^ 1 << 63, |number| number ^ 1 << 63);
            sort(&mut pairs, |word| word ^ 1 << 63);
            assert!(near.is_sorted_by_key(|pair| pair.key.cast_signed()));
            for pair in &near {
                assert!(right.contains(pair));
            }
            let keys = |pairs: &[Keyed]| pairs.iter().map(|pair| pair.key).collect::<Vec<_>>();
            assert_eq!(keys(&pairs), keys(&right));
            for all in [&mut pairs, &mut right] {
                all.sort_unstable_by_key(|pair| pair.value);
            }
            assert_eq!(pairs, right);
        }
    }

    // [TYP-91]
    #[test]
    fn thousands_of_near_numbers_are_sorted_with_what_goes_with_them() {
        for count in [2_047, 2_048, 2_500, 4_000] {
            let mut pairs: Vec<Keyed> = (0..count)
                .map(|at| Keyed {
                    key: (at as u64 * 7_919) % 1_000_003,
                    value: at as u64,
                })
                .collect();
            let mut right = pairs.clone();
            right.sort_unstable_by_key(|pair| pair.key);
            sort_near(&mut pairs, |word| word, |number| number);
            assert_eq!(pairs, right);
        }
    }
}
