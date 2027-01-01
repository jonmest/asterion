//! Sorting arrays by a function that compares two values, or by keys that a program makes (TYP-60).

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};
use asterion_runtime_objects::pair::Pair;

use crate::arrays::base;
use crate::orders::{self, Compares, Direction, WithOrder};

/// A copy of an array, ordered by a closure that compares two elements. Equal elements keep their
/// order. Gives back the stop signal of the closure instead, if it panics inside `catch_panic` or a
/// request. `compare` and `how` are as for `with_order`.
#[must_use]
pub fn sort_by(array: u64, compare: u64, descending: u64, how: u64) -> Pair {
    let mut result = base::copy(array, 0, u64::MAX);
    let stopped = orders::with_order(
        compare,
        how,
        Sorting {
            array: &mut result,
            direction: direction_of(descending),
        },
    );
    finish(result, stopped)
}

/// Sorts an array that the caller gives up, in place when nobody else has it. It cannot stop: only
/// orders that run no code of the program use it.
#[must_use]
pub fn sort_by_owned(array: u64, compare: u64, descending: u64, how: u64) -> u64 {
    orders::with_order(
        compare,
        how,
        SortingOwned {
            array,
            direction: direction_of(descending),
        },
    )
}

/// A copy of an array, ordered by the keys at the same positions. Equal keys keep their order.
#[must_use]
pub fn sort_by_keys(array: u64, keys: u64, compare: u64, descending: u64, how: u64) -> Pair {
    let mut result = Own::new(base::length(array), Kind::Numbers);
    let stopped = orders::with_order(
        compare,
        how,
        SortingByKeys {
            array,
            keys,
            result: &mut result,
            direction: direction_of(descending),
        },
    );
    finish(result, stopped)
}

/// Sorts an array that the caller gives up by keys at the same positions, in place when nobody else
/// has it. It cannot stop: only orders that run no code of the program use it.
#[must_use]
pub fn sort_by_keys_owned(array: u64, keys: u64, compare: u64, descending: u64, how: u64) -> u64 {
    orders::with_order(
        compare,
        how,
        SortingByKeysOwned {
            array,
            keys,
            direction: direction_of(descending),
        },
    )
}

/// The positions of the elements of an array in the order that a closure gives for two elements, or
/// the other way round if `descending` is not zero. Equal elements keep their order.
#[must_use]
pub fn places(array: u64, compare: u64, descending: u64, how: u64) -> Pair {
    let mut result = Own::new(base::length(array), Kind::Numbers);
    let placing = Placing {
        keys: array,
        places: &mut result,
        direction: direction_of(descending),
    };
    let stopped = orders::with_order(compare, how, placing);
    finish(result, stopped)
}

/// The direction that the last word of a call asks for.
fn direction_of(descending: u64) -> Direction {
    if descending == 0 {
        Direction::Ascending
    } else {
        Direction::Descending
    }
}

/// The array, or the stop signal of the function that compared.
fn finish(array: Own, stopped: Option<Pair>) -> Pair {
    let array = array.done();
    if let Some(stopped) = stopped {
        objects::release(array);
        return stopped;
    }
    Pair {
        value: array,
        status: 0,
    }
}

/// Sorts the elements of an array that nobody else has.
struct Sorting<'array> {
    array: &'array mut Own,
    direction: Direction,
}

impl WithOrder for Sorting<'_> {
    type Result = Option<Pair>;

    fn with(self, order: &mut impl Compares) -> Option<Pair> {
        order.sort(self.array.words(), self.direction);
        order.stopped()
    }
}

/// Sorts an array that the caller gives up.
struct SortingOwned {
    array: u64,
    direction: Direction,
}

impl WithOrder for SortingOwned {
    type Result = u64;

    fn with(self, order: &mut impl Compares) -> u64 {
        if let Some(mut own) = Own::of(self.array) {
            order.sort(own.words(), self.direction);
            return own.done();
        }
        let mut result = base::copy(self.array, 0, u64::MAX);
        order.sort(result.words(), self.direction);
        let sorted = result.done();
        objects::release(self.array);
        sorted
    }
}

/// Puts the elements of an array into another one, ordered by keys at the same positions.
struct SortingByKeys<'array> {
    array: u64,
    keys: u64,
    result: &'array mut Own,
    direction: Direction,
}

impl WithOrder for SortingByKeys<'_> {
    type Result = Option<Pair>;

    fn with(self, order: &mut impl Compares) -> Option<Pair> {
        order.places(base::words(self.keys), self.result.words(), self.direction);
        if order.stopped().is_some() {
            return order.stopped();
        }
        fill_from_places(self.result, self.array, base::length(self.array));
        None
    }
}

/// Sorts an array that the caller gives up by keys at the same positions.
struct SortingByKeysOwned {
    array: u64,
    keys: u64,
    direction: Direction,
}

/// The most places that are kept on the stack when an array is sorted by keys.
const NEAR: usize = 32;

impl WithOrder for SortingByKeysOwned {
    type Result = u64;

    fn with(self, order: &mut impl Compares) -> u64 {
        let length = base::length(self.array);
        if let Some(mut own) = Own::of(self.array) {
            let count = usize::try_from(length).unwrap_or(0);
            let mut near = [0_u64; NEAR];
            if count <= NEAR
                && let Some(places) = near.get_mut(..count)
            {
                order.places(base::words(self.keys), places, self.direction);
                orders::permute(own.words(), places);
                return own.done();
            }
            let mut places = vec![0u64; count];
            order.places(base::words(self.keys), &mut places, self.direction);
            orders::permute(own.words(), &mut places);
            return own.done();
        }
        let mut result = Own::new(length, Kind::Numbers);
        order.places(base::words(self.keys), result.words(), self.direction);
        fill_from_places(&mut result, self.array, length);
        let sorted = result.done();
        objects::release(self.array);
        sorted
    }
}

/// Puts the elements that the positions in `result` name into `result`, and keeps them if they are
/// objects.
fn fill_from_places(result: &mut Own, array: u64, length: u64) {
    let kind = base::kind(array);
    let source = base::words(array);
    let count = usize::try_from(length).unwrap_or(0);
    let slots = result.words();
    for position in 0..count {
        let place = slots.get(position).copied().unwrap_or(0);
        let at = usize::try_from(place).unwrap_or(usize::MAX);
        let item = source.get(at).copied().unwrap_or(0);
        if kind == Kind::Objects {
            objects::retain(item);
        }
        if let Some(slot) = slots.get_mut(position) {
            *slot = item;
        }
    }
    result.set_kind(kind);
}

/// Puts the positions of the keys into another array.
struct Placing<'array> {
    keys: u64,
    places: &'array mut Own,
    direction: Direction,
}

impl WithOrder for Placing<'_> {
    type Result = Option<Pair>;

    fn with(self, order: &mut impl Compares) -> Option<Pair> {
        order.places(base::words(self.keys), self.places.words(), self.direction);
        order.stopped()
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, ORDER_ITSELF, Order};
    use asterion_runtime_objects::objects;

    use super::{places, sort_by, sort_by_keys, sort_by_keys_owned, sort_by_owned};
    use crate::arrays::base;
    use crate::text;

    fn numbers(elements: &[u64]) -> u64 {
        base::new(elements, Kind::Numbers)
    }

    fn signed() -> (u64, u64) {
        (u64::from(Order::Signed.tag()), ORDER_ITSELF << 16)
    }

    // [TYP-60]
    #[test]
    fn sorting_keeps_the_original_and_equal_orders_in_both_directions() {
        let (order, how) = signed();
        let array = numbers(&[3, 1, 2, 1]);
        let sorted = sort_by(array, order, 0, how);
        assert_eq!(sorted.status, 0);
        assert_eq!(base::words(sorted.value), [1, 1, 2, 3]);
        assert_eq!(base::words(array), [3, 1, 2, 1]);
        let down = sort_by(array, order, 1, how);
        assert_eq!(base::words(down.value), [3, 2, 1, 1]);
        assert_eq!(base::words(array), [3, 1, 2, 1]);
        objects::release(sorted.value);
        objects::release(down.value);
        objects::release(array);
    }

    // [TYP-90]
    #[test]
    fn places_order_equal_keys_by_their_original_places() {
        let (order, how) = signed();
        let array = numbers(&[30, 10, 30, 20, 10]);
        let up = places(array, order, 0, how);
        assert_eq!(base::words(up.value), [1, 4, 3, 0, 2]);
        let down = places(array, order, 1, how);
        assert_eq!(base::words(down.value), [0, 2, 3, 1, 4]);
        objects::release(up.value);
        objects::release(down.value);
        objects::release(array);
    }

    // [TYP-60]
    #[test]
    fn an_owned_array_sorts_itself_when_shared_and_copies_when_not() {
        let (order, how) = signed();
        let array = numbers(&[4, 2, 3, 1]);
        let sorted = sort_by_owned(array, order, 0, how);
        assert_eq!(sorted, array);
        assert_eq!(base::words(sorted), [1, 2, 3, 4]);
        objects::release(sorted);

        let shared = numbers(&[4, 2, 3, 1]);
        objects::retain(shared);
        let sorted = sort_by_owned(shared, order, 0, how);
        assert_ne!(sorted, shared);
        assert_eq!(base::words(sorted), [1, 2, 3, 4]);
        assert_eq!(base::words(shared), [4, 2, 3, 1]);
        assert_eq!(objects::count(shared), 1);
        objects::release(sorted);
        objects::release(shared);
    }

    // [TYP-60]
    #[test]
    fn objects_keep_their_references_when_sorted_in_place_or_copied() {
        let first = text::new("b");
        let second = text::new("a");
        let items = base::new(&[first, second], Kind::Objects);
        let sorted = sort_by_owned(items, u64::from(Order::Text.tag()), 0, ORDER_ITSELF << 16);
        assert_eq!(sorted, items);
        assert_eq!(base::words(sorted), [second, first]);
        objects::release(sorted);

        let items = base::new(&[first, second], Kind::Objects);
        objects::retain(items);
        let sorted = sort_by_owned(items, u64::from(Order::Text.tag()), 0, ORDER_ITSELF << 16);
        assert_ne!(sorted, items);
        assert_eq!(base::words(sorted), [second, first]);
        assert_eq!(base::words(items), [first, second]);
        assert_eq!(objects::count(items), 1);
        assert_eq!(objects::count(first), 3);
        objects::release(sorted);
        assert_eq!(objects::count(first), 2);
        objects::release(items);
        assert_eq!(objects::count(first), 1);
        objects::release(first);
        objects::release(second);
    }

    // [TYP-60]
    #[test]
    fn sorting_by_keys_keeps_objects_and_their_order() {
        let (order, how) = signed();
        let texts = [
            text::new("b"),
            text::new("a"),
            text::new("c"),
            text::new("d"),
        ];
        let items = base::new(&texts, Kind::Objects);
        let keys = numbers(&[2, 1, 2, 1]);
        let sorted = sort_by_keys(items, keys, order, 0, how);
        assert_eq!(sorted.status, 0);
        let words = base::words(sorted.value).to_vec();
        let expected: Vec<u64> = [1, 3, 0, 2]
            .iter()
            .filter_map(|at| texts.get(*at).copied())
            .collect();
        assert_eq!(words, expected);
        assert_eq!(base::words(items).to_vec(), texts.to_vec());
        objects::release(sorted.value);
        objects::release(items);
        for text in texts {
            objects::release(text);
        }
        objects::release(keys);
    }

    // [TYP-60]
    #[test]
    fn sorting_by_keys_in_place_keeps_the_elements_and_copies_when_shared() {
        let (order, how) = signed();
        let items = numbers(&[10, 20, 30, 40]);
        let keys = numbers(&[3, 1, 4, 2]);
        let sorted = sort_by_keys_owned(items, keys, order, 1, how);
        assert_eq!(sorted, items);
        assert_eq!(base::words(sorted), [30, 10, 40, 20]);
        objects::release(sorted);

        let items = numbers(&[10, 20, 30, 40]);
        objects::retain(items);
        let sorted = sort_by_keys_owned(items, keys, order, 0, how);
        assert_ne!(sorted, items);
        assert_eq!(base::words(sorted), [20, 40, 10, 30]);
        assert_eq!(base::words(items), [10, 20, 30, 40]);
        assert_eq!(objects::count(items), 1);
        objects::release(sorted);
        objects::release(items);
        objects::release(keys);
    }
}
