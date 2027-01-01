//! Sorting arrays by a function that compares two values (TYP-60).

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};
use asterion_runtime_objects::pair::Pair;

use crate::arrays::base;
use crate::orders::{self, Compares, Direction, WithOrder};

/// A copy of an array, ordered by a closure that compares two elements. Equal elements keep their
/// order. Gives back the stop signal of the closure instead, if it panics inside `catch_panic` or a
/// request. `compare` and `how` are as for `with_order`.
#[must_use]
pub fn sort_by(array: u64, compare: u64, how: u64) -> Pair {
    let mut result = base::copy(array, 0, u64::MAX);
    let stopped = orders::with_order(
        compare,
        how,
        Sorting {
            array: &mut result,
            direction: Direction::Ascending,
        },
    );
    finish(result, stopped)
}

/// The positions of the elements of an array in the order that a closure gives for two elements, or
/// the other way round if `descending` is not zero. Equal elements keep their order.
#[must_use]
pub fn places(array: u64, compare: u64, descending: u64, how: u64) -> Pair {
    let mut result = Own::new(base::length(array), Kind::Numbers);
    let direction = if descending == 0 {
        Direction::Ascending
    } else {
        Direction::Descending
    };
    let placing = Placing {
        keys: array,
        places: &mut result,
        direction,
    };
    let stopped = orders::with_order(compare, how, placing);
    finish(result, stopped)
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
