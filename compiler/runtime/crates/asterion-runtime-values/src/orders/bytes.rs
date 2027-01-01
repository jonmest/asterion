//! Sorting numbers by their bytes, without a comparison.

use std::mem;

use crate::orders::{Direction, Keyed};

/// The number of the values of a byte.
const VALUES: usize = 256;
/// Fewer than this are sorted faster by comparing them.
const FEW: usize = 200;
/// From this many on, ten bits at a time with 1,024 places is faster than eight with 256.
const MORE: usize = 2_048;
/// Shorter runs of one word are sorted in place before a radix sort.
const RADIX_FEW: usize = 64;
/// Near pairs up to this many are kept on the stack while they are sorted.
const NEAR_FEW: usize = 64;

/// Sorts words from the smallest to the largest by a number that `key` makes of each. Equal keys keep
/// their order, and with `descending` they keep it too.
pub(super) fn stable<T: Copy>(items: &mut [T], key: &impl Fn(T) -> u64, direction: Direction) {
    let length = items.len();
    if length < 2 {
        return;
    }
    if length < RADIX_FEW {
        insertion(items, key, direction);
        return;
    }
    let first = items.first().map_or(0, |item| key(*item));
    let mut differs = 0u64;
    let mut in_order = true;
    let mut before = first;
    let descending = direction == Direction::Descending;
    for item in items.iter().skip(1) {
        let current = key(*item);
        differs |= current ^ first;
        let wrong = if descending {
            current > before
        } else {
            current < before
        };
        if wrong {
            in_order = false;
        }
        before = current;
    }
    if in_order || differs == 0 {
        return;
    }
    let mut others = items.to_vec();
    let mut in_others = false;
    for shift in (0..u64::BITS).step_by(8) {
        if (differs >> shift).trailing_zeros() >= 8 {
            continue;
        }
        let byte = |item: &T| -> usize {
            let byte = usize::try_from(key(*item) >> shift & 0xff).unwrap_or(0);
            if descending { 255 - byte } else { byte }
        };
        if in_others {
            pass(&others, items, byte);
        } else {
            pass(items, &mut others, byte);
        }
        in_others = !in_others;
    }
    if in_others {
        items.copy_from_slice(&others);
    }
}

/// Sorts a short run in place, moving only past keys that are strictly ahead of it.
fn insertion<T: Copy>(items: &mut [T], key: &impl Fn(T) -> u64, direction: Direction) {
    let descending = direction == Direction::Descending;
    for at in 1..items.len() {
        let Some(value) = items.get(at).copied() else {
            break;
        };
        let value_key = key(value);
        let mut place = at;
        while place > 0 {
            let Some(previous) = items.get(place - 1).copied() else {
                break;
            };
            let previous_key = key(previous);
            let after = if descending {
                previous_key < value_key
            } else {
                previous_key > value_key
            };
            if !after {
                break;
            }
            if let Some(slot) = items.get_mut(place) {
                *slot = previous;
            }
            place -= 1;
        }
        if let Some(slot) = items.get_mut(place) {
            *slot = value;
        }
    }
}

/// Sorts the places of `keys` into `places`, from the smallest key to the largest, or the other way
/// round with `direction`. Equal keys keep the order of their places.
pub(super) fn sort_places(
    keys: &[u64],
    places: &mut [u64],
    key: &impl Fn(u64) -> u64,
    direction: Direction,
) {
    if places.len() >= RADIX_FEW
        && keys.len() == places.len()
        && sort_places_near(keys, places, key, direction)
    {
        return;
    }
    for (at, slot) in places.iter_mut().enumerate() {
        *slot = u64::try_from(at).unwrap_or(0);
    }
    sort_places_ready(keys, places, key, direction);
}

/// Sorts the places in place by packing each key next to its place when both fit into one word.
/// Gives back whether it could, and leaves `places` alone if not.
fn sort_places_near(
    keys: &[u64],
    places: &mut [u64],
    key: &impl Fn(u64) -> u64,
    direction: Direction,
) -> bool {
    let Some((of_first, of_second, least, most)) = place_range(keys, key) else {
        return false;
    };
    if of_first == 0 {
        for (at, slot) in places.iter_mut().enumerate() {
            *slot = u64::try_from(at).unwrap_or(0);
        }
        return true;
    }
    if of_first + of_second > u64::BITS {
        return false;
    }
    let descending = direction == Direction::Descending;
    for at in 0..places.len() {
        let Some(word) = keys.get(at) else {
            return false;
        };
        let number = key(*word);
        let offset = if descending {
            most - number
        } else {
            number - least
        };
        let place = u64::try_from(at).unwrap_or(0);
        if let Some(slot) = places.get_mut(at) {
            *slot = offset << of_second | place;
        }
    }
    if places.len() < FEW {
        places.sort_unstable();
    } else {
        sorted_words(places, of_second, of_first + of_second);
    }
    let mask = (1_u64 << of_second) - 1;
    for slot in places.iter_mut() {
        *slot &= mask;
    }
    true
}

/// How many bits the keys span and the places need, and the smallest and largest key.
fn place_range(keys: &[u64], key: &impl Fn(u64) -> u64) -> Option<(u32, u32, u64, u64)> {
    let last_place = keys
        .len()
        .checked_sub(1)
        .and_then(|last| u64::try_from(last).ok())?;
    let of_second = u64::BITS - last_place.leading_zeros();
    if of_second == 0 || of_second >= u64::BITS {
        return None;
    }
    let (mut least, mut most) = (u64::MAX, 0);
    for word in keys {
        let number = key(*word);
        least = least.min(number);
        most = most.max(number);
    }
    let of_first = u64::BITS - (most - least).leading_zeros();
    Some((of_first, of_second, least, most))
}

/// Sorts words in place by their bits from `first` up to `end`, keeping equal ones in their order.
fn sorted_words(words: &mut [u64], first: u32, end: u32) {
    if first >= end {
        return;
    }
    let mut to = vec![0; words.len()];
    let mut in_words = true;
    let wide = words.len() >= MORE;
    let step = if wide { 10 } else { 8 };
    for shift in (first..end).step_by(step) {
        if wide {
            if in_words {
                pass_wide(words, &mut to, shift);
            } else {
                pass_wide(&to, words, shift);
            }
        } else if in_words {
            let byte = |word: &u64| usize::try_from(word >> shift & 0xff).unwrap_or(0);
            pass(words, &mut to, byte);
        } else {
            let byte = |word: &u64| usize::try_from(word >> shift & 0xff).unwrap_or(0);
            pass(&to, words, byte);
        }
        in_words = !in_words;
    }
    if !in_words {
        words.copy_from_slice(&to);
    }
}

/// As [`sort_places`], with the places already filled in.
fn sort_places_ready(
    keys: &[u64],
    places: &mut [u64],
    key: &impl Fn(u64) -> u64,
    direction: Direction,
) {
    let key_of = |place: u64| -> u64 {
        usize::try_from(place)
            .ok()
            .and_then(|at| keys.get(at))
            .map_or(0, |word| key(*word))
    };
    stable(places, &key_of, direction);
}

/// Puts each item at the place that `places` gives it, where `new[at]` is `old[places[at]]`. It
/// marks the places that it used with `u64::MAX`.
pub(crate) fn permute<T: Copy>(items: &mut [T], places: &mut [u64]) {
    let length = items.len().min(places.len());
    for start in 0..length {
        let Some(first) = places.get(start).copied() else {
            continue;
        };
        let Some(saved) = items.get(start).copied() else {
            continue;
        };
        let at_start = usize::try_from(first).ok();
        if first == u64::MAX || at_start == Some(start) {
            if let Some(slot) = places.get_mut(start) {
                *slot = u64::MAX;
            }
            continue;
        }
        let mut current = start;
        loop {
            let source = places.get(current).copied().unwrap_or(u64::MAX);
            if let Some(slot) = places.get_mut(current) {
                *slot = u64::MAX;
            }
            let source_at = usize::try_from(source).ok().filter(|at| *at < length);
            let Some(source_at) = source_at else {
                if let Some(slot) = items.get_mut(current) {
                    *slot = saved;
                }
                break;
            };
            if source_at == start {
                if let Some(slot) = items.get_mut(current) {
                    *slot = saved;
                }
                break;
            }
            let Some(value) = items.get(source_at).copied() else {
                break;
            };
            if let Some(slot) = items.get_mut(current) {
                *slot = value;
            }
            current = source_at;
        }
    }
}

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
    if pairs.len() <= NEAR_FEW && sort_near_small(pairs, &place, &key, least, of_second) {
        return;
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

/// Sorts a few near pairs with the words on the stack, if all of them fit.
fn sort_near_small(
    pairs: &mut [Keyed],
    place: &impl Fn(u64) -> u64,
    key: &impl Fn(u64) -> u64,
    least: u64,
    of_second: u32,
) -> bool {
    let mut near = [0_u64; NEAR_FEW];
    let Some(words) = near.get_mut(..pairs.len()) else {
        return false;
    };
    for (slot, pair) in words.iter_mut().zip(pairs.iter()) {
        *slot = (place(pair.key) - least) << of_second | pair.value;
    }
    if !words.is_sorted() {
        words.sort_unstable();
    }
    let mask = (1_u64 << of_second) - 1;
    for (pair, word) in pairs.iter_mut().zip(words.iter().copied()) {
        *pair = Keyed {
            key: key((word >> of_second) + least),
            value: word & mask,
        };
    }
    true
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
    use super::{permute, sort, sort_near, sort_places, stable};
    use crate::orders::sorting;
    use crate::orders::{Direction, Keyed};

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
                    key: (u64::try_from(at).unwrap_or(0) * 7_919) % 1_000_003,
                    value: u64::try_from(at).unwrap_or(0),
                })
                .collect();
            let mut right = pairs.clone();
            right.sort_unstable_by_key(|pair| pair.key);
            sort_near(&mut pairs, |word| word, |number| number);
            assert_eq!(pairs, right);
        }
    }

    // [TYP-60]
    #[test]
    fn stable_sort_keeps_equal_keys_in_order_in_both_directions() {
        let mut items: Vec<(u64, u64)> =
            (0..300u64).map(|at| ((at * 7919 + 17) % 23, at)).collect();
        let mut down = items.clone();
        stable(&mut items, &|pair: (u64, u64)| pair.0, Direction::Ascending);
        stable(&mut down, &|pair: (u64, u64)| pair.0, Direction::Descending);
        assert!(items.is_sorted_by_key(|pair| (pair.0, pair.1)));
        assert!(down.windows(2).all(|pair| match pair {
            [left, right] => left.0 > right.0 || left.0 == right.0 && left.1 < right.1,
            _ => true,
        }));
        assert_eq!(down.len(), items.len());
    }

    // [TYP-60]
    #[test]
    fn sorting_places_and_values_keeps_equal_keys_and_original_bits() {
        let keys = [5u64, 1, 5, 3, 1, 5];
        let mut places: Vec<u64> = vec![9; 6];
        sort_places(&keys, &mut places, &|word| word, Direction::Ascending);
        assert_eq!(places, [1, 4, 3, 0, 2, 5]);
        sort_places(&keys, &mut places, &|word| word, Direction::Descending);
        assert_eq!(places, [0, 2, 5, 3, 1, 4]);

        let lo = 0.0f64.to_bits();
        let neg = (-0.0f64).to_bits();
        let nan = f64::NAN.to_bits();
        let mut words = [lo, 2.0f64.to_bits(), neg, 1.0f64.to_bits(), nan, lo];
        stable(&mut words, &sorting::double_key, Direction::Ascending);
        assert_eq!(words.first().copied(), Some(lo));
        assert_eq!(words.get(1).copied(), Some(neg));
        assert_eq!(words.get(2).copied(), Some(lo));
        assert_eq!(words.last().copied(), Some(nan));

        let items = [10u64, 20, 30, 40];
        let mut order: Vec<u64> = vec![2, 0, 3, 1];
        let mut moved = items;
        permute(&mut moved, &mut order);
        assert_eq!(moved, [30, 10, 40, 20]);
    }

    // [TYP-60]
    #[test]
    fn many_floats_keep_their_bits_and_the_order_of_equal_ones() {
        for direction in [Direction::Ascending, Direction::Descending] {
            let mut words: Vec<u64> = (0..300i64)
                .map(|at| match at % 9 {
                    0 => 0.0f64.to_bits(),
                    1 => (-0.0f64).to_bits(),
                    2 => f64::NAN.to_bits(),
                    _ => f64::from(i32::try_from(at - 150).unwrap_or(0)).to_bits(),
                })
                .collect();
            let original = words.clone();
            let descending = direction == Direction::Descending;
            let mut places: Vec<usize> = (0..words.len()).collect();
            places.sort_by_key(|at| {
                let key = sorting::double_key(original.get(*at).copied().unwrap_or(0));
                if descending { !key } else { key }
            });
            let wanted: Vec<u64> = places
                .iter()
                .filter_map(|at| original.get(*at).copied())
                .collect();
            stable(&mut words, &sorting::double_key, direction);
            assert_eq!(words, wanted);
        }
    }

    // [TYP-90]
    #[test]
    fn many_places_use_packed_keys_and_keep_ties_in_both_directions() {
        for count in [63usize, 64, 65, 199, 200, 2_047, 2_048, 2_500] {
            for direction in [Direction::Ascending, Direction::Descending] {
                let keys: Vec<u64> = (0..count)
                    .map(|at| u64::try_from((at * 37 + 11) % 101).unwrap_or(0))
                    .collect();
                let mut places: Vec<u64> = (0..u64::try_from(count).unwrap_or(0)).collect();
                sort_places(&keys, &mut places, &|word| word, direction);
                let descending = direction == Direction::Descending;
                let mut right: Vec<usize> = (0..count).collect();
                right.sort_by_key(|at| {
                    let key = keys.get(*at).copied().unwrap_or(0);
                    (if descending { !key } else { key }, *at)
                });
                let wanted: Vec<u64> = right
                    .iter()
                    .map(|at| u64::try_from(*at).unwrap_or(0))
                    .collect();
                assert_eq!(places, wanted);
            }
        }
    }

    // [TYP-90]
    #[test]
    fn places_with_wide_keys_fall_back_without_losing_ties_or_bits() {
        let keys = [
            0u64,
            u64::MAX,
            0,
            u64::MAX,
            1 << 63,
            (1 << 63) - 1,
            1 << 63,
            42,
            42,
        ];
        for direction in [Direction::Ascending, Direction::Descending] {
            let mut places: Vec<u64> = vec![99; keys.len()];
            sort_places(&keys, &mut places, &|word| word ^ (1 << 63), direction);
            let descending = direction == Direction::Descending;
            let mut right: Vec<usize> = (0..keys.len()).collect();
            right.sort_by_key(|at| {
                let key = keys.get(*at).copied().unwrap_or(0) ^ (1 << 63);
                (if descending { !key } else { key }, *at)
            });
            let wanted: Vec<u64> = right
                .iter()
                .map(|at| u64::try_from(*at).unwrap_or(0))
                .collect();
            assert_eq!(places, wanted);
        }
    }
}
