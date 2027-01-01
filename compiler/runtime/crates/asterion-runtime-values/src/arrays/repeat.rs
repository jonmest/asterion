//! An array with the same element in each of its places (TYP-60).

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

/// An array with `item` in each of `count` places. `objects` is not zero if the elements are
/// objects. It takes no reference to `item`: the new array gets one for each place.
#[must_use]
pub fn repeat(item: u64, count: u64, objects: u64) -> u64 {
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    // This checks the count before any reference to the item is added.
    let mut array = Own::new(count, kind);
    array.words().fill(item);
    if kind == Kind::Objects {
        objects::retain_many(item, count);
    }
    array.done()
}

/// An array of two-word numbers with the same pair in each of `count` places.
///
/// Flat elements are numbers today, so the array has the kind of numbers. A flat layout that holds
/// objects will pass its kind and mask here and retain the words that the mask marks.
#[must_use]
pub fn repeat_wide(first: u64, second: u64, count: u64) -> u64 {
    let mut array = Own::new_words(count, Kind::Numbers, 2);
    let words = array.words_wide();
    if first == second {
        words.fill(first);
    } else {
        for pair in words.chunks_exact_mut(2) {
            if let [one, two] = pair {
                *one = first;
                *two = second;
            }
        }
    }
    array.done()
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, STATIC};
    use asterion_runtime_objects::objects;

    use super::{repeat, repeat_wide};
    use crate::arrays;
    use crate::text;

    // [TYP-60]
    #[test]
    fn numbers_repeat_in_one_array() {
        for count in [0_u64, 1, 3, 100_000] {
            let array = repeat(9, count, 0);
            assert_eq!(arrays::length(array), count);
            for element in arrays::words(array) {
                assert_eq!(*element, 9);
            }
            objects::release(array);
        }
    }

    // [TYP-60]
    #[test]
    fn objects_are_counted_once_for_each_place() {
        let item = text::new("a");
        for count in [0_u64, 1, 3, 1_000] {
            let array = repeat(item, count, 1);
            assert_eq!(arrays::length(array), count);
            assert_eq!(
                objects::count(item),
                1 + i64::try_from(count).unwrap_or(i64::MAX)
            );
            for position in 0..count {
                assert_eq!(arrays::element(array, position), item);
            }
            objects::release(array);
            assert_eq!(objects::count(item), 1);
        }
        objects::release(item);
    }

    // [TYP-60]
    #[test]
    fn a_static_item_keeps_no_count() {
        let item = text::new("a");
        objects::make_static(item);
        let array = repeat(item, 4, 1);
        assert_eq!(objects::count(item), STATIC);
        assert_eq!(arrays::kind(array), Kind::Objects);
        objects::release(array);
        assert_eq!(objects::count(item), STATIC);
    }

    // [TYP-60], [EFF-32]
    #[test]
    fn a_shared_item_has_shared_counts() {
        let item = text::new("a");
        objects::share(item);
        let array = repeat(item, 5, 1);
        assert_eq!(objects::count(item), -6);
        objects::share(array);
        assert_eq!(objects::count(array), -1);
        assert_eq!(objects::count(item), -6);
        objects::release(array);
        assert_eq!(objects::count(item), -1);
        objects::release(item);
    }

    // [TYP-60]
    #[test]
    fn wide_elements_repeat_in_one_array() {
        for count in [0_u64, 1, 3, 1_000] {
            let array = repeat_wide(7, 11, count);
            assert_eq!(arrays::length(array), count);
            for pair in arrays::wide_words(array).chunks_exact(2) {
                assert_eq!(pair, &[7, 11]);
            }
            objects::release(array);
        }
    }

    // [TYP-60]
    #[test]
    fn wide_elements_with_two_equal_words_are_filled_in_one_pass() {
        for count in [0_u64, 1, 5, 1_000] {
            let array = repeat_wide(5, 5, count);
            assert_eq!(arrays::length(array), count);
            assert!(arrays::wide_words(array).iter().all(|word| *word == 5));
            objects::release(array);
        }
    }
}
