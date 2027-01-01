//! Sorting by an order, or with the order that a function of the program gives.

use std::cmp::Ordering;

use crate::orders::compares::{self, Compares};
use crate::orders::{Direction, Keyed, WithOrder, merge};

/// The bit that says that a number is negative.
const SIGN: u64 = 1 << 63;

/// Sorts words with the stable sort of Rust, which does not stop an order that does not fit together.
pub(super) fn sort_default<O: Compares + ?Sized>(
    order: &mut O,
    words: &mut [u64],
    direction: Direction,
) {
    match direction {
        Direction::Ascending => words.sort_by(|left, right| order.order(*left, *right)),
        Direction::Descending => words.sort_by(|left, right| order.order(*right, *left)),
    }
}

/// Fills `places` with 0, 1, ... and sorts them by the keys that `order` gives for their elements.
pub(super) fn places_default<O: Compares + ?Sized>(
    order: &mut O,
    keys: &[u64],
    places: &mut [u64],
    direction: Direction,
) {
    for (at, slot) in places.iter_mut().enumerate() {
        *slot = u64::try_from(at).unwrap_or(0);
    }
    let mut is_greater = |left: u64, right: u64| -> bool {
        let left_key = place_key(keys, left);
        let right_key = place_key(keys, right);
        let (Some(left_key), Some(right_key)) = (left_key, right_key) else {
            return false;
        };
        match direction {
            Direction::Ascending => order.order(left_key, right_key) == Ordering::Greater,
            Direction::Descending => order.order(left_key, right_key) == Ordering::Less,
        }
    };
    merge::sort(places, &mut is_greater);
}

/// The key at a place, if the place is in the array.
fn place_key(keys: &[u64], place: u64) -> Option<u64> {
    usize::try_from(place)
        .ok()
        .and_then(|at| keys.get(at))
        .copied()
}

/// The word of an `f64` that orders it as its number does, with both zeros equal and `NaN` largest.
pub(super) fn double_key(bits: u64) -> u64 {
    if f64::from_bits(bits).is_nan() {
        u64::MAX
    } else if bits & SIGN == 0 {
        bits | SIGN
    } else if bits == SIGN {
        SIGN
    } else {
        !bits
    }
}

/// Sorts words with the order that `order` names, which is a tag or a description.
pub(super) fn sort_with_order(order: u64, words: &mut [u64], direction: Direction) {
    struct Sorting<'words> {
        words: &'words mut [u64],
        direction: Direction,
    }

    impl WithOrder for Sorting<'_> {
        type Result = ();

        fn with(self, order: &mut impl Compares) {
            order.sort(self.words, self.direction);
        }
    }

    compares::with_keys(order, Sorting { words, direction });
}

/// Sorts places by the order that `order` names, which is a tag or a description.
pub(super) fn places_with_order(
    order: u64,
    keys: &[u64],
    places: &mut [u64],
    direction: Direction,
) {
    struct Placing<'places> {
        keys: &'places [u64],
        places: &'places mut [u64],
        direction: Direction,
    }

    impl WithOrder for Placing<'_> {
        type Result = ();

        fn with(self, order: &mut impl Compares) {
            order.places(self.keys, self.places, self.direction);
        }
    }

    compares::with_keys(
        order,
        Placing {
            keys,
            places,
            direction,
        },
    );
}

/// Sorts keys by the order that `order` names, which is a tag or a description.
pub(super) fn sort_keys_with_order(order: u64, keys: &mut [Keyed]) {
    struct Sorting<'keys>(&'keys mut [Keyed]);

    impl WithOrder for Sorting<'_> {
        type Result = ();

        fn with(self, order: &mut impl Compares) {
            order.sort_keys(self.0);
        }
    }

    compares::with_keys(order, Sorting(keys));
}
