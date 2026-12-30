//! Sorting numbers by their bytes, without a comparison.

use crate::orders::Keyed;

/// The number of the values of a byte.
const VALUES: usize = 256;
/// Fewer than this are sorted faster by comparing them.
const FEW: usize = 200;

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
        let byte = |word: u64| usize::try_from(place(word) >> shift & 0xff).unwrap_or(0);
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

/// Puts the pairs into `to` in the order of one byte of each.
fn pass(from: &[Keyed], to: &mut [Keyed], byte: impl Fn(u64) -> usize) {
    let mut ends = [0_usize; VALUES];
    for pair in from {
        if let Some(end) = ends.get_mut(byte(pair.key)) {
            *end += 1;
        }
    }
    let mut before = 0;
    for end in &mut ends {
        before += *end;
        *end = before - *end;
    }
    for pair in from {
        if let Some(next) = ends.get_mut(byte(pair.key))
            && let Some(slot) = to.get_mut(*next)
        {
            *slot = *pair;
            *next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sort;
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
            sort(&mut pairs, |word| word ^ 1 << 63);
            let keys = |pairs: &[Keyed]| pairs.iter().map(|pair| pair.key).collect::<Vec<_>>();
            assert_eq!(keys(&pairs), keys(&right));
            for all in [&mut pairs, &mut right] {
                all.sort_unstable_by_key(|pair| pair.value);
            }
            assert_eq!(pairs, right);
        }
    }
}
