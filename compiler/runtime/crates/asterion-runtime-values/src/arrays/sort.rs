//! Sorting arrays by a function that compares two values (TYP-60).

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;

use crate::arrays::base;
use crate::orders::{self, Compares, Direction, WithOrder};
use crate::values;

/// A copy of an array, ordered by a closure that compares two elements. Equal elements keep their
/// order. Gives back the stop signal of the closure instead, if it panics inside `catch_panic` or a
/// request. `compare` and `how` are as for `with_order`.
#[must_use]
pub fn sort_by(array: u64, compare: u64, how: u64) -> Pair {
    let result = base::slice(array, 0, u64::MAX);
    finish(result, orders::with_order(compare, how, Sorting(result)))
}

/// The positions of the elements of an array in the order that a closure gives for two elements, or
/// the other way round if `descending` is not zero. Equal elements keep their order.
#[must_use]
pub fn places(array: u64, compare: u64, descending: u64, how: u64) -> Pair {
    let length = base::length(array);
    let result = base::allocate(length, length, Kind::Numbers);
    let direction = if descending == 0 {
        Direction::Ascending
    } else {
        Direction::Descending
    };
    let placing = Placing {
        keys: array,
        places: result,
        direction,
    };
    finish(result, orders::with_order(compare, how, placing))
}

/// The array, or the stop signal of the function that compared.
fn finish(array: u64, stopped: Option<Pair>) -> Pair {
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
struct Sorting(u64);

impl WithOrder for Sorting {
    type Result = Option<Pair>;

    fn with(self, order: &mut impl Compares) -> Option<Pair> {
        order.sort(values::field_words_mut(self.0, count(self.0)));
        order.stopped()
    }
}

/// Puts the positions of the keys into another array.
struct Placing {
    keys: u64,
    places: u64,
    direction: Direction,
}

impl WithOrder for Placing {
    type Result = Option<Pair>;

    fn with(self, order: &mut impl Compares) -> Option<Pair> {
        let count = count(self.keys);
        let found = order.places(values::field_words(self.keys, count), self.direction);
        values::field_words_mut(self.places, count).copy_from_slice(&found);
        order.stopped()
    }
}

fn count(array: u64) -> usize {
    usize::try_from(base::length(array)).unwrap_or(0)
}
