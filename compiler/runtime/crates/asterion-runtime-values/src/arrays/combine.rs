//! Bulk ways to combine arrays without a call for each part.

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

use super::base;

/// An array with the elements of each array in `array`, in order. `objects` is not zero if the
/// elements are objects.
#[must_use]
pub fn flatten(array: u64, objects: u64) -> u64 {
    let count = base::length(array);
    let mut total = 0u64;
    for position in 0..count {
        let inner = base::element(array, position);
        total = total.saturating_add(base::length(inner));
    }
    let kind = if objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    let mut result = Own::new(total, kind);
    let mut at = 0u64;
    for position in 0..count {
        let inner = base::element(array, position);
        let length = base::length(inner);
        if kind == Kind::Objects {
            for offset in 0..length {
                objects::retain(base::element(inner, offset));
            }
        }
        result.copy_from(at, inner, 0, length);
        at = at.saturating_add(length);
    }
    result.done()
}

/// The same for arrays whose elements are two-word numbers.
#[must_use]
pub fn flatten_wide(array: u64) -> u64 {
    let count = base::length(array);
    let mut total = 0u64;
    for position in 0..count {
        let inner = base::element(array, position);
        total = total.saturating_add(base::length(inner));
    }
    let mut result = Own::new_words(total, Kind::Numbers, 2);
    let mut at = 0u64;
    for position in 0..count {
        let inner = base::element(array, position);
        let length = base::length(inner);
        result.copy_from_wide(at, inner, 0, length);
        at = at.saturating_add(length);
    }
    result.done()
}

/// The elements of `array` and then those of `others` from `from` up to `to`. Takes the first
/// array over, as `base::concat_owned`.
#[must_use]
pub fn concat_range_owned(array: u64, others: u64, from: u64, to: u64, objects: u64) -> u64 {
    let all = base::length(others);
    let to = to.min(all);
    let from = from.min(to);
    let added = to.saturating_sub(from);
    if added == 0 {
        return array;
    }
    let kind = base::kind_for(
        array,
        objects.max(u64::from(base::kind(others) == Kind::Objects)),
    );
    let Some(own) = Own::of(array) else {
        return concat_range_copy(array, others, from, added, kind);
    };
    let left = base::length(array);
    let total = left.saturating_add(added);
    let mut changed = base::with_room(own, total, kind);
    if kind == Kind::Objects {
        for position in from..to {
            objects::retain(base::element(others, position));
        }
    }
    changed.copy_from(left, others, from, added);
    changed.set_length(total);
    base::share_added(&changed, left, added);
    changed.done()
}

/// `concat_range_owned` for an array that somebody else has too.
fn concat_range_copy(array: u64, others: u64, from: u64, added: u64, kind: Kind) -> u64 {
    let left = base::length(array);
    let total = left.saturating_add(added);
    let mut result = Own::new(total, kind);
    let to = from.saturating_add(added);
    if kind == Kind::Objects {
        for position in 0..left {
            objects::retain(base::element(array, position));
        }
        for position in from..to {
            objects::retain(base::element(others, position));
        }
    }
    result.copy_from(0, array, 0, left);
    result.copy_from(left, others, from, added);
    objects::release(array);
    result.done()
}

#[cfg(test)]
mod tests {
    use asterion_abi::Kind;
    use asterion_runtime_objects::objects;

    use super::{concat_range_owned, flatten, flatten_wide};
    use crate::{arrays, text};

    // [TYP-60]
    #[test]
    fn flatten_puts_all_inner_arrays_together() {
        let one = arrays::new(&[1, 2], Kind::Numbers);
        let empty = arrays::new(&[], Kind::Numbers);
        let other = arrays::new(&[3], Kind::Numbers);
        let outer = arrays::new(&[empty, one, other], Kind::Objects);
        let flat = flatten(outer, 0);
        assert_eq!(arrays::words(flat), [1, 2, 3]);
        objects::release(flat);
        objects::release(outer);
        for inner in [one, empty, other] {
            objects::release(inner);
        }
    }

    // [TYP-60]
    #[test]
    fn flatten_keeps_object_references_once() {
        let item = text::new("a");
        let inner = arrays::new(&[item, item], Kind::Objects);
        let outer = arrays::new(&[inner], Kind::Objects);
        let flat = flatten(outer, 1);
        assert_eq!(objects::count(item), 5);
        objects::release(flat);
        assert_eq!(objects::count(item), 3);
        objects::release(outer);
        objects::release(inner);
        assert_eq!(objects::count(item), 1);
        objects::release(item);
    }

    // [TYP-60]
    #[test]
    fn flatten_wide_puts_pairs_together() {
        let one = arrays::repeat_wide(7, 11, 2);
        let two = arrays::repeat_wide(8, 12, 1);
        let outer = arrays::new(&[one, two], Kind::Objects);
        let flat = flatten_wide(outer);
        assert_eq!(arrays::length(flat), 3);
        assert_eq!(arrays::wide_words(flat), [7, 11, 7, 11, 8, 12]);
        objects::release(flat);
        objects::release(outer);
        objects::release(one);
        objects::release(two);
    }

    // [TYP-60]
    #[test]
    fn concat_range_copies_only_the_range() {
        let left = arrays::new(&[1, 2], Kind::Numbers);
        let right = arrays::new(&[3, 4, 5], Kind::Numbers);
        let joined = concat_range_owned(left, right, 1, 3, 0);
        assert_eq!(arrays::words(joined), [1, 2, 4, 5]);
        objects::release(joined);
        objects::release(right);
    }

    // [TYP-60]
    #[test]
    fn concat_range_retains_only_the_objects_it_copies() {
        let a = text::new("a");
        let b = text::new("b");
        let left = arrays::new(&[a], Kind::Objects);
        let right = arrays::new(&[b, b], Kind::Objects);
        let joined = concat_range_owned(left, right, 0, 1, 1);
        assert_eq!(objects::count(a), 2);
        assert_eq!(objects::count(b), 4);
        objects::release(joined);
        assert_eq!(objects::count(a), 1);
        objects::release(right);
        assert_eq!(objects::count(b), 1);
        objects::release(a);
        objects::release(b);
    }
}
